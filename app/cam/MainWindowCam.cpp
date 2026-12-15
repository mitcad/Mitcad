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
// the names and numbers UI tests read. A refusal about a place (an open
// outline's lead or extension into the part, a turning undercut too deep:
// the error's placed tail) paints that place in the view while the pointer
// is over Generate's or Simulate's message (mitcad#3273, showPlacedStatus).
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

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QDate>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QFontDatabase>
#include <QFormLayout>
#include <QFrame>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QLocale>
#include <QPalette>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QStringList>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>
#include <QtMath>

#include "../browser/BrowserController.hpp"
#include "../commands/CommandSupport.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FitToScreen.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/NoticePlaces.hpp"
#include "../framework/UserText.hpp"
#include "../print/PrintItemsHost.hpp"
#include "CamMachinesDialog.hpp"
#include "CamLibrariesDialog.hpp"
#include "CamLibraryPick.hpp"
#include "CamToolLibraryDialog.hpp"
#include "CamHoles.hpp"
#include "CamManualCode.hpp"
#include "CamProgramUnits.hpp"
#include "CamPlayerDock.hpp"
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
    // Rest Machining's sources (mitcad#2821).
    QT_TRANSLATE_NOOP("Choice", "Previous Operations"),
    QT_TRANSLATE_NOOP("Choice", "Chosen Operation"),
    QT_TRANSLATE_NOOP("Choice", "Bigger Tool"),
    QT_TRANSLATE_NOOP("Choice", "None chosen"),
    QT_TRANSLATE_NOOP("Choice", "Climb"),
    QT_TRANSLATE_NOOP("Choice", "Conventional"),
    QT_TRANSLATE_NOOP("Choice", "Both Ways"),
    QT_TRANSLATE_NOOP("Choice", "Clockwise"),
    QT_TRANSLATE_NOOP("Choice", "Counterclockwise"),
    QT_TRANSLATE_NOOP("Choice", "Off"),
    QT_TRANSLATE_NOOP("Choice", "Flood"),
    QT_TRANSLATE_NOOP("Choice", "Mist"),
    QT_TRANSLATE_NOOP("Choice", "Air Blast"),
    QT_TRANSLATE_NOOP("Choice", "Plunge"),
    QT_TRANSLATE_NOOP("Choice", "Ramp"),
    QT_TRANSLATE_NOOP("Choice", "Helix"),
    // A mill setup's work axes (mitcad#3012).
    QT_TRANSLATE_NOOP("Choice", "Z axis and X axis"),
    QT_TRANSLATE_NOOP("Choice", "Z axis and Y axis"),
    QT_TRANSLATE_NOOP("Choice", "X axis and Y axis"),
    // A Pocket's Stock Contours: its Extension Method (GitHub #1109).
    QT_TRANSLATE_NOOP("Choice", "Tangent"),
    QT_TRANSLATE_NOOP("Choice", "Closest boundary"),
    QT_TRANSLATE_NOOP("Choice", "Parallel"),
    // Adaptive Clearing's Transition Type (GitHub #1110).
    QT_TRANSLATE_NOOP("Choice", "Smooth"),
    QT_TRANSLATE_NOOP("Choice", "Straight line"),
    QT_TRANSLATE_NOOP("Choice", "Zig-Zag"),
    // The speeds and feeds calculator's stock materials (mitcad#4008).
    QT_TRANSLATE_NOOP("Choice", "Not given"),
    QT_TRANSLATE_NOOP("Choice", "Mild steel 1040"),
    QT_TRANSLATE_NOOP("Choice", "Alloy steel 4140"),
    QT_TRANSLATE_NOOP("Choice", "Stainless 304"),
    QT_TRANSLATE_NOOP("Choice", "Stainless 316"),
    QT_TRANSLATE_NOOP("Choice", "Aluminum 6061"),
    QT_TRANSLATE_NOOP("Choice", "Aluminum 7075"),
    QT_TRANSLATE_NOOP("Choice", "Brass C360"),
    QT_TRANSLATE_NOOP("Choice", "Copper C110"),
    QT_TRANSLATE_NOOP("Choice", "Plastic (POM, nylon, PE)"),
    QT_TRANSLATE_NOOP("Choice", "Softwood"),
    QT_TRANSLATE_NOOP("Choice", "Hardwood"),
    QT_TRANSLATE_NOOP("Choice", "MDF"),
    QT_TRANSLATE_NOOP("Choice", "Plywood"),
    // Drill's Selection Mode and Cycle Type.
    QT_TRANSLATE_NOOP("Choice", "Selected Holes"),
    QT_TRANSLATE_NOOP("Choice", "Same Diameter"),
    QT_TRANSLATE_NOOP("Choice", "Diameter Range"),
    QT_TRANSLATE_NOOP("Choice", "Auto"),
    QT_TRANSLATE_NOOP("Choice", "Drilling - Rapid Out"),
    QT_TRANSLATE_NOOP("Choice", "Spot Drilling"),
    QT_TRANSLATE_NOOP("Choice", "Counterboring - Dwell and Rapid Out"),
    QT_TRANSLATE_NOOP("Choice", "Chip Breaking - Partial Retract"),
    QT_TRANSLATE_NOOP("Choice", "Deep Drilling - Full Retract"),
};

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// A choice that stands for no machine, and for the machine's controller.
const QString kNoMachine = QStringLiteral("__none");
const QString kMachineDialect = QStringLiteral("__machine");
// The Machine and Tool lists' last entries (ML3): a library machine or a
// standard library's tool picked, then chosen; never kept as a choice.
const QString kFromMachineLibrary = QStringLiteral("__from_machine_library");
const QString kFromToolLibrary = QStringLiteral("__from_tool_library");
const QString kWorkZeroMachinePosition = QStringLiteral("work_zero_machine_position");
const QString kMachineX = QStringLiteral("machine_x");
const QString kMachineY = QStringLiteral("machine_y");
const QString kMachineZ = QStringLiteral("machine_z");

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
    {"chamfer_2d", "cnc-chamfer-2d"},
    // 3-axis machining of the bodies' surfaces (mitcad#1013, phase 3).
    {"roughing_3d", "cnc-roughing-3d"}, {"raster_finish", "cnc-raster"}, {"waterline_finish", "cnc-waterline"},
};

QString operationName(const QString& type) {
  if (type == QStringLiteral("facing")) return MainWindow::tr("Facing");
  if (type == QStringLiteral("contour")) return MainWindow::tr("Contour");
  if (type == QStringLiteral("chamfer_2d")) return MainWindow::tr("2D Chamfer");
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
  if (type == QStringLiteral("chamfer_2d"))
    return MainWindow::tr("Adds a chamfer along the top edges of walls with a chamfer mill");
  if (type == QStringLiteral("pocket")) return MainWindow::tr("Adds offset loops that clear an area with its islands");
  if (type == QStringLiteral("adaptive")) return MainWindow::tr("Adds clearing that keeps the tool's engagement even");
  if (type == QStringLiteral("rest")) return MainWindow::tr("Adds clearing of what earlier cutting left in an area");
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

// The operations whose entry is the Ramp section (GitHub #1254): Ramp
// Type (Plunge, Zig-Zag, Helix), Ramping Angle and Helical Ramp Diameter.
// The Contour and Rest Machining keep Entry, Ramp Angle, Helix Radius and
// Helix Angle.
bool rampSection(const QString& type) {
  return type == QStringLiteral("pocket") || type == QStringLiteral("adaptive") ||
         type == QStringLiteral("roughing_3d");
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

// The operations a rest machining may follow (mitcad#2821): those of the
// panel's setup before the operation edited, all of them for a new one
// (it is added last).
Choices restOperationChoices(const CommandState& state) {
  const int setupId = state.choice(QStringLiteral("setup")).toInt();
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  const int editedId = edited.value(QStringLiteral("setup_id")).toInt() == setupId ? idOf(edited) : 0;
  Choices choices;
  for (const QJsonValue& value : setupOf(camData(state), setupId).value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = value.toObject();
    if (editedId != 0 && idOf(op) == editedId) {
      break;
    }
    choices.append(qMakePair(QString::number(idOf(op)), str(op, "name")));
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
  // A setup on a machine: a tool of the standard libraries added to it.
  if (!str(setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()), "machine").isEmpty()) {
    choices.append(qMakePair(choiceSeparatorPrefix() + QStringLiteral("library"), QString()));
    choices.append(qMakePair(kFromToolLibrary, QCoreApplication::translate("Choice", "From Tool Library…")));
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
    case cam::Cutters::VBit:
      return MainWindow::tr("The setup's machine has no chamfer mill or engraving cutter for a 2D Chamfer: add one "
                            "with Machines and Tools….");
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
  case cam::Cutters::VBit:
    return MainWindow::tr("A 2D Chamfer cuts with a chamfer mill or an engraving cutter: choose one as the Tool.");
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

// The number of the tool chosen in `input` (a tool number), -1 when none.
int chosenNumber(const CommandState& state, const QString& input) {
  const QString chosen = state.choice(input);
  bool ok = false;
  const int number = chosen.toInt(&ok);
  return ok ? number : -1;
}

// Rest Machining's Bigger Tool (mitcad#2822, GitHub mitcad/Mitcad#881;
// cam/CamToolFit.hpp): whether the one chosen is a tool of the setup's
// machine larger than the chosen Tool, as Generate's rest engine needs.
bool biggerToolFits(const CommandState& state) {
  const QJsonArray tools = toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  return cam::cutsBefore(cam::toolOf(tools, chosenNumber(state, QStringLiteral("from_tool"))),
                         cam::toolOf(tools, chosenNumber(state, QStringLiteral("tool"))));
}

// The Bigger Tool choices: the setup's tools larger than the chosen Tool,
// the saved one too when it is not (flagged to be replaced), and "None
// chosen" first while none of the machine's tools is chosen. There is no
// default: the operation needs it chosen.
Choices biggerToolChoices(const CommandState& state) {
  const QString chosen = state.choice(QStringLiteral("from_tool"));
  const int current = chosenNumber(state, QStringLiteral("from_tool"));
  const QJsonArray tools = toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  Choices choices;
  if (cam::toolOf(tools, current).isEmpty()) {
    // The state's value, so that the field shows this row.
    choices.append(qMakePair(chosen, QCoreApplication::translate("Choice", "None chosen")));
  }
  for (const QJsonValue& value : cam::biggerTools(tools, chosenNumber(state, QStringLiteral("tool")), current)) {
    choices.append(qMakePair(QString::number(value.toObject().value(QStringLiteral("number")).toInt()),
                             toolLabel(value.toObject())));
  }
  return choices;
}

// Why Rest Machining's Bigger Tool cannot be used: none chosen, the machine
// has no tool larger than the Tool, or the one chosen is not larger; empty
// when it fits. Asked once the Tool fits.
QString biggerToolProblem(const CommandState& state) {
  if (biggerToolFits(state)) {
    return QString();
  }
  const QJsonArray tools = toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  const QJsonObject cutter = cam::toolOf(tools, chosenNumber(state, QStringLiteral("tool")));
  const bool anyBigger = std::any_of(tools.begin(), tools.end(), [&cutter](const QJsonValue& value) {
    return cam::cutsBefore(value.toObject(), cutter);
  });
  if (!anyBigger) {
    return MainWindow::tr("The setup's machine has no tool larger than the Tool: add the bigger tool that cleared "
                          "the area with Machines and Tools….");
  }
  if (cam::toolOf(tools, chosenNumber(state, QStringLiteral("from_tool"))).isEmpty()) {
    return MainWindow::tr("Choose the Bigger Tool: the larger tool that cleared the area before this one.");
  }
  return MainWindow::tr("The Bigger Tool must be larger than the Tool: choose a larger one.");
}

// Another setup or another Tool: a Bigger Tool that no longer fits is
// cleared, to be chosen again.
void recheckBiggerTool(CommandState& state) {
  if (!state.choice(QStringLiteral("from_tool")).isEmpty() && !biggerToolFits(state)) {
    state.setChoice(QStringLiteral("from_tool"), QString());
  }
}

Choices machineChoices(const QJsonObject& data) {
  // The words of the list in the interface language, the machines under
  // their names (mitcad#3938).
  Choices choices{{kNoMachine, QCoreApplication::translate("Choice", "None")}};
  for (const QJsonValue& value : data.value(QStringLiteral("machines")).toArray()) {
    const QJsonObject machine = value.toObject();
    const QJsonObject body = machine.value(QStringLiteral("machine")).toObject();
    choices.append(qMakePair(str(machine, "id"), QStringLiteral("%1 (%2)").arg(str(body, "name"), str(body, "controller"))));
  }
  choices.append(qMakePair(choiceSeparatorPrefix() + QStringLiteral("library"), QString()));
  choices.append(qMakePair(kFromMachineLibrary, QCoreApplication::translate("Choice", "From Machine Library…")));
  return choices;
}

Choices dialectChoices(const QJsonObject& data) {
  Choices choices{{kMachineDialect, QCoreApplication::translate("Choice", "The machine's controller")}};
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

// Whether the setup panel's program is written by a post that probes the
// work zero (`cam_dialects`' `probes_work_zero`: MillenniumOS, and a post
// of your own copied from it, mitcad#2880).
bool probesWorkZero(const CommandState& state) {
  const QString dialect = effectiveDialect(state);
  for (const QJsonValue& value : camData(state).value(QStringLiteral("dialects")).toArray()) {
    if (str(value.toObject(), "id") == dialect) {
      return value.toObject().value(QStringLiteral("probes_work_zero")).toBool();
    }
  }
  return dialect == QStringLiteral("millenniumos");
}

// Whether a setup panel's machine is a lathe (mitcad#1869).
bool onLatheMachine(const CommandState& state) {
  return machineOf(camData(state), state.choice(QStringLiteral("machine")))
      .value(QStringLiteral("machine"))
      .toObject()
      .contains(QStringLiteral("lathe"));
}

bool onMillingMachine(const CommandState& state) {
  const QJsonObject machine =
      machineOf(camData(state), state.choice(QStringLiteral("machine"))).value(QStringLiteral("machine")).toObject();
  return !machine.isEmpty() && !machine.contains(QStringLiteral("lathe"));
}

// The work axis that follows from the two a setup gives (mitcad#3012): on
// a mill the one its Orientation leaves out, on a lathe Y (its Z and X).
QString followingAxis(const CommandState& state) {
  if (onLatheMachine(state)) {
    return QStringLiteral("y");
  }
  const QString orientation = state.choice(QStringLiteral("orientation"));
  if (orientation == QStringLiteral("z_and_y")) {
    return QStringLiteral("x");
  }
  if (orientation == QStringLiteral("x_and_y")) {
    return QStringLiteral("z");
  }
  return QStringLiteral("y");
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

// Whether an operation panel's setup's machine is a lathe (H1b: Hole
// Selection is a mill's).
bool setupOnLathe(const CommandState& state) {
  const QJsonObject data = camData(state);
  return machineOf(data, str(setupOf(data, state.choice(QStringLiteral("setup")).toInt()), "machine"))
      .value(QStringLiteral("machine"))
      .toObject()
      .contains(QStringLiteral("lathe"));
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

// Manual G-code in a setup (mitcad#2506; a mill setup's too, PT4;
// cam/CamManualCode.hpp):
// whether the setup panel shows its blocks' note, and the places a block
// may follow, from the whole panel's state (a row's choice is asked in its
// row's): the program's start, then the edited setup's operations in their
// order (none for a new setup).
bool hasManual(const CommandState& state) {
  return state.rows(cam::manualList()) > 0;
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

// A length of the model's JSON in a value input doubled (`doubled`: a
// helix's saved radius shown as its Helical Ramp Diameter, GitHub #1254)
// or halved (a saved diameter shown as a Helix Radius): a number in the
// design's unit; a plain value with its unit ("1.5 mm", "0.0625 in")
// scaled in that unit at full precision; any other expression kept, times
// two or over two ("(hr) * 2"), so that it still follows its parameters.
void loadScaledLength(CommandState& state, const QString& id, const QJsonValue& value, bool doubled,
                      const CommandContext& context) {
  const double factor = doubled ? 2.0 : 0.5;
  if (value.isDouble()) {
    state.setText(id, cmd::lengthText(factor * value.toDouble(), context));
  } else if (value.isString()) {
    const QString text = value.toString();
    static const QRegularExpression plain(QStringLiteral(R"(^\s*(\d*\.?\d+)\s*([A-Za-z]+|")?\s*$)"));
    const QRegularExpressionMatch number = plain.match(text);
    if (number.hasMatch()) {
      const QString scaled = QString::number(factor * number.captured(1).toDouble(), 'g', 15);
      const QString unit = number.captured(2);
      state.setText(id, unit.isEmpty() ? scaled : scaled + QStringLiteral(" ") + unit);
    } else {
      state.setText(id, (doubled ? QStringLiteral("(%1) * 2") : QStringLiteral("(%1) / 2")).arg(text));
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
  // The stock's material: written when chosen, cleared on an edit.
  const QString stockMaterial = onLatheMachine(state) ? QString() : state.choice(QStringLiteral("stock_material"));
  if (!stockMaterial.isEmpty()) {
    setup.insert(QStringLiteral("stock_material"), stockMaterial);
  } else if (edit) {
    setup.insert(QStringLiteral("stock_material"), QJsonValue(QJsonValue::Null));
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
  // The axes' picks with their occurrences (`z_occurrence`, ...): on a
  // mill the two its Orientation gives, with their flips (mitcad#3012;
  // the default Z and X written as before, nothing new); on a lathe Z
  // and X.
  const QString orientation = state.choice(QStringLiteral("orientation"));
  if (!lathe && !orientation.isEmpty() && orientation != QStringLiteral("z_and_x")) {
    wcs.insert(QStringLiteral("orientation"), orientation);
  }
  const QString follows = followingAxis(state);
  for (const char* key : {"z", "x", "y"}) {
    const QString axis = QString::fromLatin1(key);
    if (axis == follows) {
      continue;
    }
    if (!state.items(axis).isEmpty()) {
      const SelectionItem& item = state.items(axis).first();
      wcs.insert(axis, item.reference());
      const QByteArray occurrenceKey = QByteArray(key) + "_occurrence";
      wcs = withOccurrence(wcs, item.occurrence, occurrenceKey.constData());
    }
    if (!lathe && state.checked(QStringLiteral("flip_") + axis)) {
      wcs.insert(QStringLiteral("flip_") + axis, true);
    }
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
  if (onMillingMachine(state)) {
    if (state.checked(kWorkZeroMachinePosition)) {
      QJsonArray position;
      for (const QString& axis : {kMachineX, kMachineY, kMachineZ}) {
        const double coordinate = state.value(axis);
        if (state.text(axis).trimmed().isEmpty() || !std::isfinite(coordinate)) {
          if (why->isEmpty()) {
            *why = MainWindow::tr("Enter a valid X, Y, and Z position in machine coordinates.");
            *input = axis;
          }
          return {};
        }
        position.append(coordinate);
      }
      setup.insert(QStringLiteral("placement"), position);
    } else if (edit) {
      setup.insert(QStringLiteral("placement"), QJsonValue(QJsonValue::Null));
    }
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
               probesWorkZero(state) && state.checked(QStringLiteral("probe")));
  // A lathe's own values (mitcad#1869): the stock's bore and the program
  // number, kept with the other values of an edited setup's lathe.
  if (onLatheMachine(state)) {
    QJsonObject latheValues = state.object(QStringLiteral("edited")).value(QStringLiteral("lathe")).toObject();
    latheValues.remove(QStringLiteral("stock_bore"));
    latheValues.remove(QStringLiteral("program_number"));
    latheValues.remove(QStringLiteral("origin_z"));
    // Origin Z (mitcad#2761), written only when it is not a plain zero ("0",
    // "0 mm"): an expression, even one that is 0 now, is kept.
    static const QRegularExpression plainZero(QStringLiteral(R"(^\s*[+-]?(0+(\.0*)?|\.0+)\s*([A-Za-z]+|")?\s*$)"));
    const QJsonValue originZ = value("origin_z", ValueKind::Length, MainWindow::tr("Origin Z"));
    if (!originZ.isNull() && !plainZero.match(originZ.toString()).hasMatch()) {
      latheValues.insert(QStringLiteral("origin_z"), originZ);
    }
    const QJsonValue bore = value("stock_bore", ValueKind::Length, MainWindow::tr("Stock Bore"));
    if (!bore.isNull()) {
      latheValues.insert(QStringLiteral("stock_bore"), bore);
    }
    // The bar's size (mitcad#2550), with the stock around the bodies only:
    // a stock body keeps its own size.
    const std::pair<const char*, QString> bar[] = {{"stock_diameter", MainWindow::tr("Bar Diameter")},
                                                   {"stock_length", MainWindow::tr("Bar Length")}};
    for (const auto& [key, label] : bar) {
      latheValues.remove(QLatin1String(key));
      if (state.choice(QStringLiteral("stock")) != QStringLiteral("body")) {
        const QJsonValue size = value(key, ValueKind::Length, label);
        if (!size.isNull()) {
          latheValues.insert(QLatin1String(key), size);
        }
      }
    }
    const QJsonValue number = value("program_number", ValueKind::Unitless, MainWindow::tr("Program Number"));
    if (!number.isNull()) {
      latheValues.insert(QStringLiteral("program_number"), static_cast<int>(std::lround(number.toDouble())));
    }
    // The spun target (mitcad#2629): written only when on.
    if (state.checked(QStringLiteral("spun_target"))) {
      latheValues.insert(QStringLiteral("spun_target"), true);
    } else {
      latheValues.remove(QStringLiteral("spun_target"));
    }
    // Reverse Z (mitcad#2763): written only when on.
    if (state.checked(QStringLiteral("reverse_z"))) {
      latheValues.insert(QStringLiteral("reverse_z"), true);
    } else {
      latheValues.remove(QStringLiteral("reverse_z"));
    }
    // The hand-over to the sub-spindle (mitcad#2319), its values kept.
    if (machineHasSub(state) && state.checked(QStringLiteral("hand_over"))) {
      latheValues.insert(QStringLiteral("hand_over"), latheValues.value(QStringLiteral("hand_over")).toObject());
    } else {
      latheValues.remove(QStringLiteral("hand_over"));
    }
    // Manual G-code (mitcad#2506): every block of the panel's list in its
    // order, each with its name, its place and its lines.
    const QJsonArray manual = cam::manualCodeOf(state, why, input);
    if (manual.isEmpty()) {
      latheValues.remove(QStringLiteral("manual_code"));
    } else {
      latheValues.insert(QStringLiteral("manual_code"), manual);
    }
    setup.insert(QStringLiteral("lathe"), latheValues);
  } else {
    if (edit) {
      setup.insert(QStringLiteral("lathe"), QJsonValue(QJsonValue::Null));
    }
    // A mill setup's manual G-code (PT4): the setup's own list, all of
    // it ([] on an edit clears it).
    const QJsonArray manual = cam::manualCodeOf(state, why, input);
    if (edit || !manual.isEmpty()) {
      setup.insert(QStringLiteral("manual_code"), manual);
    }
  }
  if (!why->isEmpty()) {
    return {};
  }
  return setup;
}

// A Contour's Flipped Outlines as typed ("1, 3", mitcad#3018): their
// numbers from 1, ascending, each once.
QJsonArray flippedOutlineNumbers(const CommandState& state) {
  QList<int> numbers;
  for (const QString& part : state.text(QStringLiteral("flipped_outlines")).split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    bool ok = false;
    const int number = part.trimmed().toInt(&ok);
    if (ok && number > 0 && !numbers.contains(number)) {
      numbers.append(number);
    }
  }
  std::sort(numbers.begin(), numbers.end());
  QJsonArray out;
  for (const int number : numbers) {
    out.append(number);
  }
  return out;
}

// The fields of cam_operation_add's `operation` (and cam_operation_edit's
// changes) of `type` from its panel; empty with `why` when not complete.
// `forAuto`: those the panel has so far, for its Auto values
// (cam_operation_auto, mitcad#2813): no picks yet and a value that is not
// one yet are left out, not refused.
QJsonObject operationFields(const CommandState& state, const QString& type, QString* why, QString* input,
                            bool forAuto = false) {
  const bool edit = editing(state);
  const bool drill = type == QStringLiteral("drill");
  const bool contour = type == QStringLiteral("contour");
  const bool chamfer = type == QStringLiteral("chamfer_2d");
  const bool surface = machinesSurfaces(type);
  const bool raster = type == QStringLiteral("raster_finish");
  const bool roughing = type == QStringLiteral("roughing_3d");
  QJsonObject op;
  const QString name = state.text(QStringLiteral("name")).trimmed();
  if (!name.isEmpty()) {
    op.insert(QStringLiteral("name"), name);
  }
  QJsonObject kind{{QStringLiteral("type"), type}};
  if (contour || chamfer) {
    kind.insert(QStringLiteral("side"), state.choice(QStringLiteral("side")));
  } else if (drill) {
    // Cycle Type (H2a); the old peck / chip_break written to match, so the
    // design still drills the same way where `cycle` isn't read.
    const QString cycle = state.choice(QStringLiteral("drill_cycle"));
    kind.insert(QStringLiteral("cycle"), cycle);
    kind.insert(QStringLiteral("peck"), cycle == QStringLiteral("peck") || cycle == QStringLiteral("chip_break"));
    kind.insert(QStringLiteral("chip_break"), cycle == QStringLiteral("chip_break"));
    kind.insert(QStringLiteral("canned_cycle"), state.checked(QStringLiteral("canned")));
  } else if (type == QStringLiteral("rest")) {
    // What it works from (mitcad#2821): the bigger tool, or the stock as
    // the earlier operations of the setup or a chosen one cut it.
    const QString source = state.choice(QStringLiteral("rest_source"));
    if (source == QStringLiteral("previous_operations")) {
      kind.insert(QStringLiteral("source"), QJsonObject{{QStringLiteral("kind"), source}});
    } else if (source == QStringLiteral("operation")) {
      const QString followed = state.choice(QStringLiteral("rest_operation"));
      if (followed.isEmpty()) {
        *why = MainWindow::tr("Choose the operation the rest machining follows.");
        *input = QStringLiteral("rest_operation");
        return {};
      }
      kind.insert(QStringLiteral("source"),
                  QJsonObject{{QStringLiteral("kind"), source}, {QStringLiteral("operation"), followed.toInt()}});
    } else {
      const QString from = state.choice(QStringLiteral("from_tool"));
      if (!from.isEmpty()) {
        kind.insert(QStringLiteral("from_tool"), from.toInt());
      }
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
  // Rest Machining after a bigger tool follows a tool larger than its own
  // (mitcad#2822); from earlier operations it needs none (mitcad#2821).
  if (type == QStringLiteral("rest") && state.choice(QStringLiteral("rest_source")) == QStringLiteral("bigger_tool")) {
    const QString biggerWhy = biggerToolProblem(state);
    if (!biggerWhy.isEmpty()) {
      *why = biggerWhy;
      *input = QStringLiteral("from_tool");
      return {};
    }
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
  // A rest machining that follows a chosen operation cuts that
  // operation's areas when it has none (mitcad#2821): sent without any,
  // so that its Auto values and its toolpath take them (mitcad#2915).
  const bool followsChosen =
      type == QStringLiteral("rest") && state.choice(QStringLiteral("rest_source")) == QStringLiteral("operation");
  // A Diameter Range finds its holes without picks (H1b).
  const bool holesByRule = drill && !setupOnLathe(state);
  const bool holesByRange =
      holesByRule && state.choice(QStringLiteral("hole_mode")) == QStringLiteral("diameter_range");
  if (inputs.isEmpty() && !surface && !followsChosen && !holesByRange) {
    if (type != QStringLiteral("facing") && !forAuto) {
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
  // The drilling cycle's values (H2a), each only for the cycles that use
  // it.
  if (drill) {
    QJsonObject drillKind = op.value(QStringLiteral("kind")).toObject();
    const QString cycle = state.choice(QStringLiteral("drill_cycle"));
    const bool dwells = cycle == QStringLiteral("spot") || cycle == QStringLiteral("dwell");
    const bool pecks = cycle == QStringLiteral("peck") || cycle == QStringLiteral("chip_break") ||
                       cycle == QStringLiteral("auto");
    for (const auto& [id, key, valueKind, label, shown] :
         {std::tuple{"drill_dwell", "dwell", ValueKind::Unitless, MainWindow::tr("Dwelling Period"), dwells},
          std::tuple{"peck_reduction", "peck_reduction", ValueKind::Length, MainWindow::tr("Pecking Depth Reduction"),
                     pecks},
          std::tuple{"min_peck", "min_peck", ValueKind::Length, MainWindow::tr("Minimum Pecking Depth"), pecks}}) {
      const QJsonValue v = shown ? value(id, valueKind, label) : QJsonValue();
      if (!v.isNull()) {
        drillKind.insert(QLatin1String(key), v);
      }
    }
    if (state.checked(QStringLiteral("tip_through"))) {
      drillKind.insert(QStringLiteral("tip_through"), true);
      const QJsonValue v = value("break_through", ValueKind::Length, MainWindow::tr("Break-Through Depth"));
      if (!v.isNull()) {
        drillKind.insert(QStringLiteral("break_through"), v);
      }
    }
    // Hole Selection (H1b); Selected Holes: none, as before.
    const QString holeMode = state.choice(QStringLiteral("hole_mode"));
    if (holesByRule && (holeMode == QStringLiteral("same_diameter") || holeMode == QStringLiteral("diameter_range"))) {
      QJsonObject holes{{QStringLiteral("mode"), holeMode}};
      if (holesByRange) {
        for (const auto& [id, key, label] :
             {std::tuple{"hole_min", "min", MainWindow::tr("Minimum Diameter")},
              std::tuple{"hole_max", "max", MainWindow::tr("Maximum Diameter")}}) {
          const QJsonValue v = value(id, ValueKind::Length, label);
          if (!v.isNull()) {
            holes.insert(QLatin1String(key), v);
          }
        }
      }
      for (const auto& [id, key] : {std::pair{"hole_same_depth", "same_depth"}, std::pair{"hole_same_top", "same_top"},
                                    std::pair{"hole_partial", "partial"}}) {
        if (state.checked(QLatin1String(id))) {
          holes.insert(QLatin1String(key), true);
        }
      }
      drillKind.insert(QStringLiteral("holes"), holes);
    }
    op.insert(QStringLiteral("kind"), drillKind);
  }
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
  // A 2D Chamfer goes as deep as its width asks, at each edge's height.
  if (!chamfer) {
    group("depths", {{"top", {ValueKind::Length, MainWindow::tr("Top")}},
                     {"bottom", {ValueKind::Length, MainWindow::tr("Bottom")}},
                     {"step_down", {ValueKind::Length, MainWindow::tr("Step Down")}}});
  }
  // A 2D Chamfer's Chamfer Width, Chamfer Tip Offset and Chamfer
  // Clearance, each written only when set.
  if (chamfer) {
    QJsonObject values = op.value(QStringLiteral("kind")).toObject();
    for (const auto& [id, key, label] :
         {std::tuple{"chamfer_width", "width", MainWindow::tr("Chamfer Width")},
          std::tuple{"chamfer_tip_offset", "tip_offset", MainWindow::tr("Chamfer Tip Offset")},
          std::tuple{"chamfer_clearance", "clearance", MainWindow::tr("Chamfer Clearance")}}) {
      const QJsonValue v = value(id, ValueKind::Length, label);
      if (!v.isNull()) {
        values.insert(QLatin1String(key), v);
      }
    }
    op.insert(QStringLiteral("kind"), values);
  }
  if ((contour || drill) && editingLegacyAutoBottom(state) &&
      state.checked(QStringLiteral("auto_bottom_from_selection"))) {
    op.insert(QStringLiteral("auto_bottom_from_selection"), true);
  }
  group("heights", {{"clearance", {ValueKind::Length, MainWindow::tr("Clearance Height")}},
                    {"retract", {ValueKind::Length, MainWindow::tr("Retract Height")}}});
  // Feed Height (LK4a; not Drill's): sent as heights.feed when given.
  if (!drill) {
    const QJsonValue feedHeight = value("feed_height", ValueKind::Length, MainWindow::tr("Feed Height"));
    if (!feedHeight.isNull()) {
      QJsonObject heights = op.value(QStringLiteral("heights")).toObject();
      heights.insert(QStringLiteral("feed"), feedHeight);
      op.insert(QStringLiteral("heights"), heights);
    }
  }
  group("cutting", {{"spindle_rpm", {ValueKind::Unitless, MainWindow::tr("Spindle Speed (rpm)")}},
                    {"feed", {ValueKind::Length, MainWindow::tr("Feed per Minute")}},
                    {"plunge_feed", {ValueKind::Length, MainWindow::tr("Plunge Feed per Minute")}}});
  const auto optional = [&](const char* id, bool used, const QString& label) {
    const QJsonValue v = used ? value(id, ValueKind::Length, label) : QJsonValue(QJsonValue::Null);
    if (!v.isNull() || edit) {
      op.insert(QLatin1String(id), v);
    }
  };
  // Adaptive Clearing and Rest Machining have no stepover (mitcad#2824): an
  // edit clears one an older design saved with them.
  optional("stepover",
           type == QStringLiteral("facing") || type == QStringLiteral("pocket") || roughing || raster,
           MainWindow::tr("Stepover"));
  // Adaptive Clearing's maximum engagement (mitcad#2824); empty: 45°.
  if (type == QStringLiteral("adaptive")) {
    const QJsonValue engagement = value("max_engagement", ValueKind::Angle, MainWindow::tr("Maximum Engagement"));
    if (!engagement.isNull()) {
      const double degrees = qRadiansToDegrees(state.value(QStringLiteral("max_engagement")));
      if (!(degrees > 0.0 && degrees < 180.0) && why->isEmpty()) {
        *why = MainWindow::tr("Maximum Engagement must be more than 0° and less than 180°.");
        *input = QStringLiteral("max_engagement");
      }
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QStringLiteral("max_engagement"), engagement);
      op.insert(QStringLiteral("kind"), adaptive);
    }
    // Optimal Load: the width of cut the engagement is kept to
    // (the model checks it against the tool and Maximum Engagement).
    const QJsonValue load = value("optimal_load", ValueKind::Length, MainWindow::tr("Optimal Load"));
    if (!load.isNull()) {
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QStringLiteral("optimal_load"), load);
      op.insert(QStringLiteral("kind"), adaptive);
    }
    // Minimum Cutting Radius: written only when set (left out,
    // the tool goes fully into the corners as older designs cut).
    const QJsonValue minRadius =
        value("min_cutting_radius", ValueKind::Length, MainWindow::tr("Minimum Cutting Radius"));
    if (!minRadius.isNull()) {
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QStringLiteral("min_cutting_radius"), minRadius);
      op.insert(QStringLiteral("kind"), adaptive);
    }
    // No-Engagement Feedrate: written only when set.
    const QJsonValue quietFeed =
        value("no_engagement_feed", ValueKind::Length, MainWindow::tr("No-Engagement Feedrate"));
    if (!quietFeed.isNull()) {
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QStringLiteral("no_engagement_feed"), quietFeed);
      op.insert(QStringLiteral("kind"), adaptive);
    }
    // Lift Height: written only when set.
    const QJsonValue lift = value("lift_height", ValueKind::Length, MainWindow::tr("Lift Height"));
    if (!lift.isNull()) {
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QStringLiteral("lift_height"), lift);
      op.insert(QStringLiteral("kind"), adaptive);
    }
    // The Ramp section's settings of Adaptive Clearing (GitHub #1254),
    // each written only when set and with the entry it applies to: Minimum
    // Ramp Diameter and Maximum Ramp Stepdown with a helix, Ramp Clearance
    // Height with a helix or a zig-zag. A value out of range is refused at
    // its field, as the model refuses it.
    const QString entryKind = state.choice(QStringLiteral("entry"));
    const auto rampSetting = [&](const char* id, const QString& label, bool zeroAllowed) {
      const QJsonValue v = value(id, ValueKind::Length, label);
      if (v.isNull()) {
        return;
      }
      const double mm = state.value(QString::fromLatin1(id));
      if (!(zeroAllowed ? mm >= 0.0 : mm > 0.0) && why->isEmpty()) {
        *why = zeroAllowed ? MainWindow::tr("%1 must be zero or more.").arg(label)
                           : MainWindow::tr("%1 must be more than 0.").arg(label);
        *input = QString::fromLatin1(id);
      }
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QLatin1String(id), v);
      op.insert(QStringLiteral("kind"), adaptive);
    };
    if (entryKind == QStringLiteral("helix")) {
      rampSetting("min_ramp_diameter", MainWindow::tr("Minimum Ramp Diameter"), false);
      rampSetting("max_ramp_stepdown", MainWindow::tr("Maximum Ramp Stepdown"), false);
    }
    if (entryKind == QStringLiteral("helix") || entryKind == QStringLiteral("ramp")) {
      rampSetting("ramp_clearance", MainWindow::tr("Ramp Clearance Height"), true);
    }
    // Transition Type: written only when Smooth (left out, the
    // straight line older designs cut).
    if (state.choice(QStringLiteral("transition_type")) == QStringLiteral("smooth")) {
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QStringLiteral("transition_type"), QStringLiteral("smooth"));
      op.insert(QStringLiteral("kind"), adaptive);
    }
    // Direction "Both Ways": climb, with the fronts allowed back
    // the other way; written only when chosen.
    if (state.choice(QStringLiteral("direction")) == QStringLiteral("both_ways")) {
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QStringLiteral("both_ways"), true);
      op.insert(QStringLiteral("kind"), adaptive);
    }
  }
  // Radial (wall) and Axial (floor) Stock to Leave on the 2D
  // operations; the 3-axis ones keep one Stock to Leave all round.
  optional("stock_to_leave", contour || clears(type) || surface,
           surface ? MainWindow::tr("Stock to Leave") : MainWindow::tr("Radial (wall) Stock to Leave"));
  optional("axial_stock_to_leave", contour || clears(type), MainWindow::tr("Axial (floor) Stock to Leave"));
  if (type == QStringLiteral("pocket") || type == QStringLiteral("adaptive")) {
    const bool stockContours = state.checked(QStringLiteral("stock_contours"));
    op.insert(QStringLiteral("stock_contours"), stockContours);
    // Tangent, the default, is left out of the file.
    const QString method = state.choice(QStringLiteral("extension_method"));
    if (stockContours && !method.isEmpty() && method != QStringLiteral("tangent")) {
      op.insert(QStringLiteral("extension_method"), method);
    } else if (edit) {
      op.insert(QStringLiteral("extension_method"), QJsonValue(QJsonValue::Null));
    }
    // Stock Offset, with Stock Contours: empty, none.
    const QJsonValue offset = stockContours
                                  ? value("stock_offset", ValueKind::Length, MainWindow::tr("Stock Offset"))
                                  : QJsonValue(QJsonValue::Null);
    if (!offset.isNull() || edit) {
      op.insert(QStringLiteral("stock_offset"), offset);
    }
  }
  if (!drill && !raster) {
    const QString direction = state.choice(QStringLiteral("direction"));
    op.insert(QStringLiteral("direction"),
              direction == QStringLiteral("both_ways") ? QStringLiteral("climb") : direction);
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
    // The Ramp section (Pocket, Adaptive Clearing, 3D Roughing, GitHub
    // #1254) writes the helix's diameter; the Contour and Rest Machining
    // their Helix Radius.
    const bool ramps = rampSection(type);
    const QString entry = state.choice(QStringLiteral("entry"));
    QJsonObject out{{QStringLiteral("kind"), entry.isEmpty() ? QStringLiteral("plunge") : entry}};
    if (entry == QStringLiteral("ramp")) {
      const QString label = ramps ? MainWindow::tr("Ramping Angle") : MainWindow::tr("Ramp Angle");
      out.insert(QStringLiteral("angle"), value("ramp_angle", ValueKind::Angle, label));
    } else if (entry == QStringLiteral("helix")) {
      const QString angleLabel = ramps ? MainWindow::tr("Ramping Angle") : MainWindow::tr("Helix Angle");
      out.insert(QStringLiteral("angle"), value("helix_angle", ValueKind::Angle, angleLabel));
      if (ramps) {
        const QString label = MainWindow::tr("Helical Ramp Diameter");
        const QJsonValue diameter = value("helix_diameter", ValueKind::Length, label);
        if (!diameter.isNull()) {
          if (!(state.value(QStringLiteral("helix_diameter")) > 0.0) && why->isEmpty()) {
            *why = MainWindow::tr("%1 must be more than 0.").arg(label);
            *input = QStringLiteral("helix_diameter");
          }
          out.insert(QStringLiteral("diameter"), diameter);
        }
      } else {
        const QJsonValue radius = value("helix_radius", ValueKind::Length, MainWindow::tr("Helix Radius"));
        if (!radius.isNull()) {
          out.insert(QStringLiteral("radius"), radius);
        }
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
  if ((contour || chamfer) && state.checked(QStringLiteral("lead"))) {
    // A lead (LK5a): its radius, its linear distance when given, its kind
    // when not an arc.
    const auto lead = [&](const char* kind, const char* radius, const char* linear, const QString& radiusLabel,
                          const QString& linearLabel) {
      QJsonObject out{{QStringLiteral("radius"), value(radius, ValueKind::Length, radiusLabel)}};
      const QJsonValue distance = value(linear, ValueKind::Length, linearLabel);
      if (!distance.isNull()) {
        out.insert(QStringLiteral("linear"), distance);
      }
      const QString chosen = state.choice(QLatin1String(kind));
      if (!chosen.isEmpty() && chosen != QStringLiteral("arc")) {
        out.insert(QStringLiteral("kind"), chosen);
      }
      return out;
    };
    op.insert(QStringLiteral("lead"), lead("lead_kind", "lead_radius", "lead_linear", MainWindow::tr("Lead Radius"),
                                           MainWindow::tr("Linear Lead-In Distance")));
    if (!state.checked(QStringLiteral("lead_out_same"))) {
      op.insert(QStringLiteral("lead_out"),
                lead("lead_out_kind", "lead_out_radius", "lead_out_linear", MainWindow::tr("Lead-Out Radius"),
                     MainWindow::tr("Linear Lead-Out Distance")));
    } else if (edit) {
      op.insert(QStringLiteral("lead_out"), QJsonValue(QJsonValue::Null));
    }
  } else if (edit) {
    op.insert(QStringLiteral("lead"), QJsonValue(QJsonValue::Null));
    op.insert(QStringLiteral("lead_out"), QJsonValue(QJsonValue::Null));
  }
  // Entry Positions (LK5a): each pick a point.
  if (contour || chamfer) {
    const QJsonArray points = camInputs(state.items(QStringLiteral("entry_positions")), true);
    if (!points.isEmpty() || edit) {
      op.insert(QStringLiteral("entry_positions"), points);
    }
  }
  // The run on past the ends of an open outline cut beside it (the
  // tangential extension); empty: none.
  if (contour || chamfer) {
    const QJsonValue extension =
        value("tangential_extension", ValueKind::Length, MainWindow::tr("Tangential Extension"));
    if (!extension.isNull()) {
      op.insert(QStringLiteral("tangential_extension"), extension);
    } else if (edit) {
      op.insert(QStringLiteral("tangential_extension"), QJsonValue(QJsonValue::Null));
    }
  }
  // A Contour's or a Pocket's finishing (the Passes heading).
  const bool finishes = contour || type == QStringLiteral("pocket");
  if (finishes && state.checked(QStringLiteral("finishing"))) {
    const QJsonValue count = value("finishing_count", ValueKind::Unitless, MainWindow::tr("Number of Finishing Passes"));
    op.insert(QStringLiteral("finishing_passes"),
              QJsonObject{{QStringLiteral("count"), std::max(1, static_cast<int>(std::lround(count.toDouble(contour ? 2 : 1))))},
                          {QStringLiteral("stepover"),
                           value("finishing_stepover", ValueKind::Length, MainWindow::tr("Stepover"))}});
  } else if (edit) {
    op.insert(QStringLiteral("finishing_passes"), QJsonValue(QJsonValue::Null));
  }
  if (finishes) {
    const QJsonValue feed = value("finish_feedrate", ValueKind::Length, MainWindow::tr("Finish Feedrate"));
    const QJsonValue overlap = value("finishing_overlap", ValueKind::Length, MainWindow::tr("Finishing Overlap"));
    if (!feed.isNull() || edit) {
      op.insert(QStringLiteral("finish_feedrate"), feed);
    }
    if (!overlap.isNull() || edit) {
      op.insert(QStringLiteral("finishing_overlap"), overlap);
    }
    op.insert(QStringLiteral("repeat_finishing_pass"), state.checked(QStringLiteral("repeat_finishing_pass")));
  }
  if (finishes) {
    // Its depths (Finishing Stepdowns): none when 0 or empty.
    const QJsonValue stepdowns = value("finishing_stepdowns", ValueKind::Unitless, MainWindow::tr("Finishing Stepdowns"));
    const int stepdownCount = static_cast<int>(std::lround(stepdowns.toDouble(0)));
    if (stepdownCount > 0) {
      op.insert(QStringLiteral("finishing_stepdowns"),
                QJsonObject{{QStringLiteral("count"), stepdownCount},
                            {QStringLiteral("stepdown"),
                             value("finishing_stepdown", ValueKind::Length, MainWindow::tr("Finishing Stepdown"))}});
    } else if (edit) {
      op.insert(QStringLiteral("finishing_stepdowns"), QJsonValue(QJsonValue::Null));
    }
    const bool finishing = state.checked(QStringLiteral("finishing"));
    // A Contour's Order by Depth orders its finishing passes; a Pocket's
    // its pockets, with or without them.
    op.insert(QStringLiteral("order_by_depth"), (finishing || !contour) && state.checked(QStringLiteral("order_by_depth")));
    if (contour) {
      op.insert(QStringLiteral("finish_only_at_final_depth"),
                finishing && state.checked(QStringLiteral("finish_only_at_final_depth")));
    } else {
      op.insert(QStringLiteral("order_by_step"), finishing && state.checked(QStringLiteral("order_by_step")));
    }
  }
  // A Contour's ramp down the contour (mitcad#3017), in place of the
  // passes at set depths and of the entry (whose values stay as they
  // are): its angle, the most a lap and the feed of the laps going down,
  // the empty ones the step down and the cutting feed.
  if (contour && state.checked(QStringLiteral("contour_ramp"))) {
    QJsonObject ramp{
        {QStringLiteral("angle"), value("contour_ramp_angle", ValueKind::Angle, MainWindow::tr("Ramping Angle"))}};
    const double degrees = qRadiansToDegrees(state.value(QStringLiteral("contour_ramp_angle")));
    if (!(degrees > 0.0 && degrees < 90.0) && why->isEmpty()) {
      *why = MainWindow::tr("Ramping Angle must be more than 0° and less than 90°.");
      *input = QStringLiteral("contour_ramp_angle");
    }
    const QJsonValue stepdown =
        value("contour_ramp_stepdown", ValueKind::Length, MainWindow::tr("Maximum Ramp Stepdown"));
    if (!stepdown.isNull()) {
      ramp.insert(QStringLiteral("max_stepdown"), stepdown);
    }
    const QJsonValue rampFeed = value("contour_ramp_feed", ValueKind::Length, MainWindow::tr("Ramp Feedrate"));
    if (!rampFeed.isNull()) {
      ramp.insert(QStringLiteral("feed"), rampFeed);
    }
    op.insert(QStringLiteral("contour_ramp"), ramp);
  } else if (edit) {
    op.insert(QStringLiteral("contour_ramp"), QJsonValue(QJsonValue::Null));
  }
  // The outlines cut on the other side of their line (mitcad#3018), by
  // number; none on the line.
  if (contour || chamfer) {
    const QJsonArray flipped = state.choice(QStringLiteral("side")) == QStringLiteral("on")
                                   ? QJsonArray()
                                   : flippedOutlineNumbers(state);
    if (!flipped.isEmpty() || edit) {
      op.insert(QStringLiteral("flipped_outlines"), flipped);
    }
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
  if (!why->isEmpty() && !forAuto) {
    return {};
  }
  return op;
}

// The speeds and feeds calculator's work materials (`cutting_data.rs`).
QList<std::pair<QString, QString>> camStockMaterials() {
  return {{QStringLiteral("steel_1040"), MainWindow::tr("Mild steel 1040")},
          {QStringLiteral("steel_4140"), MainWindow::tr("Alloy steel 4140")},
          {QStringLiteral("stainless_304"), MainWindow::tr("Stainless 304")},
          {QStringLiteral("stainless_316"), MainWindow::tr("Stainless 316")},
          {QStringLiteral("aluminium_6061"), MainWindow::tr("Aluminum 6061")},
          {QStringLiteral("aluminium_7075"), MainWindow::tr("Aluminum 7075")},
          {QStringLiteral("brass_c360"), MainWindow::tr("Brass C360")},
          {QStringLiteral("copper_c110"), MainWindow::tr("Copper C110")},
          {QStringLiteral("plastic"), MainWindow::tr("Plastic (POM, nylon, PE)")},
          {QStringLiteral("softwood"), MainWindow::tr("Softwood")},
          {QStringLiteral("hardwood"), MainWindow::tr("Hardwood")},
          {QStringLiteral("mdf"), MainWindow::tr("MDF")},
          {QStringLiteral("plywood"), MainWindow::tr("Plywood")}};
}

QString camStockMaterialLabel(const QString& word) {
  for (const auto& [w, label] : camStockMaterials()) {
    if (w == word) {
      return label;
    }
  }
  return word;
}

// Calculate… in a milling operation panel (`cam_cutting_calculate`): the
// operation's speeds and, where it has them, its stepover and step down
// filled in from the calculator for the stock material chosen (the
// setup's when none), with what it worked out and why in the note under
// it. Nothing is saved until OK.
void calculateOperationSpeeds(CommandState& state, const CommandContext& context, const QString& type) {
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  QString why;
  QString input;
  const QJsonObject fields = operationFields(state, type, &why, &input, true);
  const auto say = [&state](const QString& text, bool warning) {
    state.setObject(QStringLiteral("calculated"),
                    QJsonObject{{QStringLiteral("text"), text}, {QStringLiteral("warning"), warning}});
  };
  if (fields.isEmpty()) {
    say(why.isEmpty() ? MainWindow::tr("Choose the operation's tool first.") : why, true);
    return;
  }
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_cutting_calculate")},
                    {QStringLiteral("setup"), setup},
                    {QStringLiteral("changes"), fields}};
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    asked.insert(QStringLiteral("operation"), idOf(edited));
  }
  const QString material = state.choice(QStringLiteral("calc_material"));
  if (!material.isEmpty()) {
    asked.insert(QStringLiteral("material"), material);
  }
  QJsonObject answer;
  try {
    answer = context.query(asked).toObject();
  } catch (const std::exception& e) {
    const QString reason = modelMessage(userText(QString::fromUtf8(e.what())));
    say(reason, true);
    qInfo().noquote() << QStringLiteral("CAM operation calculator refused: %1").arg(reason);
    return;
  }
  const QJsonObject changes = answer.value(QStringLiteral("changes")).toObject();
  const QJsonObject cutting = changes.value(QStringLiteral("cutting")).toObject();
  state.setText(QStringLiteral("spindle_rpm"), cam::shortNumber(cutting.value(QStringLiteral("spindle_rpm")).toDouble()));
  state.setText(QStringLiteral("feed"), cmd::lengthText(cutting.value(QStringLiteral("feed")).toDouble(), context));
  state.setText(QStringLiteral("plunge_feed"),
                cmd::lengthText(cutting.value(QStringLiteral("plunge_feed")).toDouble(), context));
  if (changes.value(QStringLiteral("stepover")).isDouble()) {
    state.setText(QStringLiteral("stepover"), cmd::lengthText(changes.value(QStringLiteral("stepover")).toDouble(), context));
  }
  const QJsonValue stepDown = changes.value(QStringLiteral("depths")).toObject().value(QStringLiteral("step_down"));
  if (stepDown.isDouble()) {
    state.setText(QStringLiteral("step_down"), cmd::lengthText(stepDown.toDouble(), context));
  }
  QString text = MainWindow::tr("Worked out for %1: cutting speed %2 m/min, chip load %3 mm")
                     .arg(camStockMaterialLabel(answer.value(QStringLiteral("material")).toString()),
                          QLocale::system().toString(answer.value(QStringLiteral("vc")).toDouble(), 'f', 1),
                          QString::number(answer.value(QStringLiteral("chip_load")).toDouble(), 'g', 3));
  if (answer.value(QStringLiteral("power_kw")).isDouble()) {
    text += MainWindow::tr(", power %1 kW").arg(
        QLocale::system().toString(answer.value(QStringLiteral("power_kw")).toDouble(), 'f', 1));
  }
  text += QLatin1Char('.');
  for (const QJsonValue& note : answer.value(QStringLiteral("notes")).toArray()) {
    text += QLatin1Char('\n') + note.toString();
  }
  say(text, false);
  qInfo().noquote() << QStringLiteral("CAM operation calculator: %1 %2: %3 rpm, %4 mm/min, plunge %5, stepover %6, step down %7")
                           .arg(type, answer.value(QStringLiteral("material")).toString())
                           .arg(cutting.value(QStringLiteral("spindle_rpm")).toDouble())
                           .arg(cutting.value(QStringLiteral("feed")).toDouble())
                           .arg(cutting.value(QStringLiteral("plunge_feed")).toDouble())
                           .arg(changes.value(QStringLiteral("stepover")).toDouble())
                           .arg(stepDown.toDouble());
}

// The values a milling operation panel's empty fields work out to
// (cam_operation_auto, mitcad#2813), asked once for each state of its
// fields: every Auto field of one refresh reads the same answer. Emptied
// when the model changes (a tool's values edited).
struct CamAutoValues {
  QByteArray asked;
  QJsonObject values;
};

QJsonObject camAutoValues(CamAutoValues& cache, const CommandState& state, const CommandContext& context,
                          const QString& type) {
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  if (setupOf(camData(state), setup).isEmpty()) {
    return {};
  }
  QString why;
  QString input;
  const QJsonObject fields = operationFields(state, type, &why, &input, true);
  if (fields.isEmpty()) {
    return {};
  }
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_operation_auto")},
                    {QStringLiteral("setup"), setup},
                    {QStringLiteral("changes"), fields}};
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    asked.insert(QStringLiteral("operation"), idOf(edited));
  }
  const QByteArray key = compactJson(asked);
  if (key == cache.asked) {
    return cache.values;
  }
  cache.asked = key;
  cache.values = QJsonObject();
  try {
    cache.values = context.query(asked).toObject().value(QStringLiteral("values")).toObject();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM operation Auto values not read: %1").arg(QString::fromUtf8(e.what()));
  }
  qDebug().noquote() << QStringLiteral("CAM operation panel %1 Auto values: %2")
                            .arg(type, QString::fromUtf8(compactJson(cache.values)));
  return cache.values;
}

// The line under a Drill panel's Selection Mode (H1b): the holes the
// drilling drills as cam_holes tells them, asked once for each state of
// its fields; none with Selected Holes.
struct CamHoleCount {
  QByteArray asked;
  QString text;
};

QString camHoleCount(CamHoleCount& cache, const CommandState& state, const CommandContext& context,
                     const QString& type) {
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  if (state.choice(QStringLiteral("hole_mode")) == QStringLiteral("picked") || setupOf(camData(state), setup).isEmpty()) {
    return {};
  }
  QString why;
  QString input;
  const QJsonObject fields = operationFields(state, type, &why, &input, true);
  if (fields.isEmpty()) {
    return why;
  }
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_holes")},
                    {QStringLiteral("setup"), setup},
                    {QStringLiteral("changes"), fields}};
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    asked.insert(QStringLiteral("operation"), idOf(edited));
  }
  const QByteArray key = compactJson(asked);
  if (key == cache.asked) {
    return cache.text;
  }
  cache.asked = key;
  cache.text.clear();
  try {
    const QJsonObject answer = context.query(asked).toObject();
    cache.text = cam::holeSelectionWords(answer, [&context](double mm) { return cmd::lengthText(mm, context); });
  } catch (const std::exception& e) {
    cache.text = QString::fromUtf8(e.what());
  }
  qDebug().noquote() << QStringLiteral("CAM Drill panel holes: %1").arg(cache.text);
  return cache.text;
}

// A Contour panel's outlines with their arrows (cam_contour_outlines,
// mitcad#3018), asked once for each state of its fields.
struct CamContourArrows {
  QByteArray asked;
  QJsonArray outlines;
};

QJsonArray camContourArrows(CamContourArrows& cache, const CommandState& state, const CommandContext& context,
                            const QString& type) {
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  if (setupOf(camData(state), setup).isEmpty() || state.choice(QStringLiteral("side")) == QStringLiteral("on") ||
      state.items(QStringLiteral("geometry")).isEmpty()) {
    return {};
  }
  QString why;
  QString input;
  const QJsonObject fields = operationFields(state, type, &why, &input, true);
  if (fields.isEmpty()) {
    return {};
  }
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_contour_outlines")},
                    {QStringLiteral("setup"), setup},
                    {QStringLiteral("changes"), fields}};
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    asked.insert(QStringLiteral("operation"), idOf(edited));
  }
  const QByteArray key = compactJson(asked);
  if (key == cache.asked) {
    return cache.outlines;
  }
  cache.asked = key;
  cache.outlines = QJsonArray();
  try {
    const QJsonObject answer = context.query(asked).toObject();
    cache.outlines = answer.value(QStringLiteral("outlines")).toArray();
    if (answer.contains(QStringLiteral("error"))) {
      qDebug().noquote() << QStringLiteral("CAM contour arrows: %1").arg(answer.value(QStringLiteral("error")).toString());
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM contour arrows not read: %1").arg(QString::fromUtf8(e.what()));
  }
  qDebug().noquote() << QStringLiteral("CAM contour arrows: %1 outline(s)").arg(cache.outlines.size());
  return cache.outlines;
}

// The picks a Contour panel's Flipped Outlines are numbered for
// (mitcad#3018).
void rememberFlippedFor(CommandState& state) {
  state.setObject(QStringLiteral("flipped_for"),
                  QJsonObject{{QStringLiteral("inputs"), camInputs(state.items(QStringLiteral("geometry")), false)}});
}

// A Contour's Flipped Outlines kept on their outlines when its picks
// change (mitcad#3018): the numbers typed for the picks before, carried by
// the model onto the new picks' outlines, so that a reordered, added or
// removed pick flips no other outline.
void carryFlippedOutlines(CommandState& state, const CommandContext& context, const QString& type) {
  const QJsonArray before = state.object(QStringLiteral("flipped_for")).value(QStringLiteral("inputs")).toArray();
  const QJsonArray picks = camInputs(state.items(QStringLiteral("geometry")), false);
  rememberFlippedFor(state);
  const QJsonArray flipped = flippedOutlineNumbers(state);
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  if (flipped.isEmpty() || before.isEmpty() || before == picks || setupOf(camData(state), setup).isEmpty()) {
    return;
  }
  QString why;
  QString input;
  QJsonObject fields = operationFields(state, type, &why, &input, true);
  if (fields.isEmpty()) {
    return;
  }
  // As typed, also while the Side is On the Line.
  fields.insert(QStringLiteral("flipped_outlines"), flipped);
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_contour_outlines")},
                    {QStringLiteral("setup"), setup},
                    {QStringLiteral("changes"), fields},
                    {QStringLiteral("flipped_for"), before}};
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    asked.insert(QStringLiteral("operation"), idOf(edited));
  }
  try {
    const QJsonObject answer = context.query(asked).toObject();
    if (answer.contains(QStringLiteral("error"))) {
      qDebug().noquote() << QStringLiteral("CAM contour flipped outlines: %1")
                                .arg(answer.value(QStringLiteral("error")).toString());
    }
    QStringList texts;
    for (const QJsonValue& number : answer.value(QStringLiteral("flipped_outlines")).toArray()) {
      texts << QString::number(number.toInt());
    }
    state.setText(QStringLiteral("flipped_outlines"), texts.join(QStringLiteral(", ")));
    qDebug().noquote() << QStringLiteral("CAM contour flipped outlines carried to the new picks: %1")
                              .arg(state.text(QStringLiteral("flipped_outlines")));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM contour flipped outlines not carried: %1").arg(QString::fromUtf8(e.what()));
  }
}

// An Auto value as its field shows it, in the design's unit (rpm as a
// number); a clearing's regions cut to floors at different depths give
// their range, no one depth. Empty when it is not worked out.
QString camAutoText(const QJsonObject& entry, ValueKind kind, const CommandContext& context) {
  const auto shown = [kind, &context](double value) {
    return kind == ValueKind::Unitless ? cam::shortNumber(value) : cmd::lengthText(value, context);
  };
  const QJsonValue value = entry.value(QStringLiteral("value"));
  if (value.isDouble()) {
    return shown(value.toDouble());
  }
  const QJsonValue low = entry.value(QStringLiteral("min"));
  const QJsonValue high = entry.value(QStringLiteral("max"));
  if (low.isDouble() && high.isDouble()) {
    return MainWindow::tr("%1 to %2 by region").arg(shown(low.toDouble()), shown(high.toDouble()));
  }
  return {};
}

// Where an Auto value comes from, for its field's tooltip; empty for a
// value set or one without a source of its own.
QString camAutoSource(const QJsonObject& entry, const CommandContext& context) {
  const QString source = str(entry, "source");
  if (source == QStringLiteral("tool")) {
    const QString of = str(entry, "of");
    const double share = entry.value(QStringLiteral("share")).toDouble(1.0);
    const bool whole = std::abs(share - 1.0) < 1e-9;
    const QString percent = cam::shortNumber(share * 100.0);
    if (of == QStringLiteral("cutting_data")) {
      return MainWindow::tr("Auto: the tool's speeds for %1").arg(camStockMaterialLabel(str(entry, "material")));
    }
    if (of == QStringLiteral("cutting") && !str(entry, "missing_material").isEmpty()) {
      return MainWindow::tr("Auto: the tool's cutting values; it has none for %1 (Calculate…, or Edit Tool's "
                            "Cutting Data)")
          .arg(camStockMaterialLabel(str(entry, "missing_material")));
    }
    if (of == QStringLiteral("cutting")) {
      return MainWindow::tr("Auto: the tool's cutting values");
    }
    if (of == QStringLiteral("flutes")) {
      return MainWindow::tr("Auto: the tool's flute length");
    }
    if (of == QStringLiteral("flat")) {
      return whole ? MainWindow::tr("Auto: the width the tool's end cuts flat")
                   : MainWindow::tr("Auto: %1 % of the width the tool's end cuts flat").arg(percent);
    }
    return whole ? MainWindow::tr("Auto: the tool's diameter")
                 : MainWindow::tr("Auto: %1 % of the tool's diameter").arg(percent);
  }
  if (source == QStringLiteral("stock_top")) {
    return MainWindow::tr("Auto: the stock's top");
  }
  if (source == QStringLiteral("safe_height")) {
    return MainWindow::tr("Auto: the setup's safe height");
  }
  if (source == QStringLiteral("above_top")) {
    return MainWindow::tr("Auto: %1 above the top")
        .arg(cmd::lengthText(entry.value(QStringLiteral("above")).toDouble(), context));
  }
  if (source == QStringLiteral("clearance")) {
    return MainWindow::tr("Auto: the clearance height");
  }
  if (source == QStringLiteral("retract")) {
    return MainWindow::tr("Auto: the retract height");
  }
  if (source == QStringLiteral("picks")) {
    return MainWindow::tr("Auto: the depth of the picks");
  }
  if (source == QStringLiteral("picks_by_region")) {
    return MainWindow::tr("Auto: each region to its own floor");
  }
  // A rest machining without areas of its own cuts the chosen
  // operation's (mitcad#2915).
  if (source == QStringLiteral("followed_picks")) {
    return MainWindow::tr("Auto: the depth of the chosen operation's areas");
  }
  if (source == QStringLiteral("followed_picks_by_region")) {
    return MainWindow::tr("Auto: each of the chosen operation's areas to its own floor");
  }
  if (source == QStringLiteral("picked_floor")) {
    return MainWindow::tr("Auto: the picked floor");
  }
  if (source == QStringLiteral("blind_hole")) {
    return MainWindow::tr("Auto: the bottom of the blind holes");
  }
  if (source == QStringLiteral("stock_cutout")) {
    return MainWindow::tr("Auto: the stock's bottom, to cut the outline out");
  }
  if (source == QStringLiteral("legacy_stock_bottom")) {
    return MainWindow::tr("Auto: the stock's bottom, as this saved operation keeps it");
  }
  if (source == QStringLiteral("bodies_top")) {
    return MainWindow::tr("Auto: the top of the bodies");
  }
  // A 2D Chamfer's values.
  if (source == QStringLiteral("default")) {
    return MainWindow::tr("Auto: the default");
  }
  if (source == QStringLiteral("sharp_tip")) {
    return MainWindow::tr("Auto: below the chamfer, so that the sharp tip does not cut it");
  }
  if (source == QStringLiteral("flat_tip")) {
    return MainWindow::tr("Auto: none, the tip is flat");
  }
  if (source == QStringLiteral("stock_bottom")) {
    return MainWindow::tr("Auto: the stock's bottom");
  }
  return {};
}

// ---------------------------------------------------------------------------
// Posts of your own (mitcad#2838, docs/cam.md "Posts of your own"): Save as
// My Post's editor, and the comparison Post Process shows before a repeat
// post that writes the same program differently.

// The controller lists' label of a dialect or a post of your own.
QString dialectLabel(const QJsonObject& dialect) {
  const QString label = str(dialect, "label");
  if (!dialect.value(QStringLiteral("my_post")).toBool()) {
    return label;
  }
  if (dialect.contains(QStringLiteral("problem"))) {
    return MainWindow::tr("%1 (My Post, cannot be read)").arg(label);
  }
  return MainWindow::tr("%1 (My Post)").arg(label);
}

// A post's lines as the editor shows them: one a row.
QString linesText(const QJsonValue& lines) {
  QStringList rows;
  for (const QJsonValue& line : lines.toArray()) {
    rows << line.toString();
  }
  return rows.join(QLatin1Char('\n'));
}

// The editor's rows as the post's lines, empty rows left out.
QJsonArray linesOf(const QString& text) {
  QJsonArray lines;
  for (const QString& row : text.split(QLatin1Char('\n'))) {
    if (!row.trimmed().isEmpty()) {
      lines.append(row.trimmed());
    }
  }
  return lines;
}

QPlainTextEdit* linesEdit(const QString& name, const QJsonValue& lines, const QString& tooltip) {
  auto* edit = new QPlainTextEdit(linesText(lines));
  edit->setObjectName(name);
  edit->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
  edit->setTabChangesFocus(true);
  edit->setLineWrapMode(QPlainTextEdit::NoWrap);
  edit->setFixedHeight(edit->fontMetrics().lineSpacing() * 4 + 12);
  edit->setToolTip(tooltip);
  return edit;
}

QLineEdit* lineEdit(const QString& name, const QString& text, const QString& tooltip) {
  auto* edit = new QLineEdit(text);
  edit->setObjectName(name);
  edit->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
  edit->setToolTip(tooltip);
  return edit;
}

// On, off or as the setup says: a post's comments and line numbers.
QComboBox* settingChoice(const QString& name, const QJsonValue& value, const QString& tooltip) {
  auto* combo = new QComboBox;
  combo->setObjectName(name);
  combo->addItem(MainWindow::tr("As the setup says"), QStringLiteral("setup"));
  combo->addItem(MainWindow::tr("On"), QStringLiteral("on"));
  combo->addItem(MainWindow::tr("Off"), QStringLiteral("off"));
  const QString current =
      value.isBool() ? (value.toBool() ? QStringLiteral("on") : QStringLiteral("off")) : QStringLiteral("setup");
  combo->setCurrentIndex(std::max(0, combo->findData(current)));
  combo->setToolTip(tooltip);
  return combo;
}

QJsonValue settingOf(const QComboBox* combo) {
  const QString choice = combo->currentData().toString();
  if (choice == QStringLiteral("on")) {
    return true;
  }
  if (choice == QStringLiteral("off")) {
    return false;
  }
  return QJsonValue(QJsonValue::Null);
}

QSpinBox* digitsBox(const QString& name, int value, const QString& tooltip) {
  auto* box = new QSpinBox;
  box->setObjectName(name);
  box->setRange(0, 6);
  box->setValue(value);
  box->setToolTip(tooltip);
  return box;
}

// A code a post may not have (mitcad#2880): empty when it has none.
QJsonValue optionalCode(const QLineEdit* edit) {
  const QString code = edit->text().trimmed();
  return code.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(code);
}

// The highest tool number a milling post takes when it names none: any.
constexpr qint64 kAnyToolNumber = 4294967295LL;

// Save as My Post's editor: the post's name, its lines and its options.
// `save` keeps the post and answers what is wrong with it in words (empty
// when it is kept); the dialog stays open until it is kept or cancelled.
bool editMyPost(QWidget* parent, const QJsonObject& post, const std::function<QString(const QJsonObject&)>& save) {
  const bool lathe = post.contains(QStringLiteral("turning"));
  const QString part = lathe ? QStringLiteral("turning") : QStringLiteral("milling");
  const QJsonObject body = post.value(part).toObject();
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camMyPostDialog"));
  dialog.setWindowTitle(MainWindow::tr("Save as My Post"));
  auto* form = new QFormLayout;
  auto* name = new QLineEdit(str(post, "name"));
  name->setObjectName(QStringLiteral("camMyPostName"));
  name->setToolTip(MainWindow::tr("The post's name in the controller lists"));
  form->addRow(MainWindow::tr("Name"), name);
  const QJsonObject numbers = body.value(QStringLiteral("numbers")).toObject();
  auto* comments = settingChoice(QStringLiteral("camMyPostComments"), body.value(QStringLiteral("comments")),
                                 MainWindow::tr("Comments in the program, whatever the setup says"));
  auto* lineNumbers =
      settingChoice(QStringLiteral("camMyPostLineNumbers"), body.value(QStringLiteral("line_numbers")),
                    MainWindow::tr("Line numbers in the program, whatever the setup says"));
  auto* digitsMm = digitsBox(QStringLiteral("camMyPostDecimalsMm"),
                             numbers.value(QStringLiteral("length_mm")).toInt(3),
                             MainWindow::tr("The decimals of lengths in a program in millimeters"));
  auto* digitsInch = digitsBox(QStringLiteral("camMyPostDecimalsInch"),
                               numbers.value(QStringLiteral("length_inch")).toInt(4),
                               MainWindow::tr("The decimals of lengths in a program in inches"));
  auto* change = new QComboBox;
  change->setObjectName(QStringLiteral("camMyPostChangePosition"));
  change->setToolTip(MainWindow::tr("Where the tool goes before a tool change"));
  // The milling post's own rows, and the turning post's.
  QPlainTextEdit* start = nullptr;
  QPlainTextEdit* modes = nullptr;
  QPlainTextEdit* toolChangeLines = nullptr;
  QPlainTextEdit* manualChange = nullptr;
  QLineEdit* toolChangeLine = nullptr;
  QPlainTextEdit* preload = nullptr;
  QPlainTextEdit* firstRetract = nullptr;
  // No first move up, and the length offset's height (mitcad#4319).
  QCheckBox* firstRetractDisabled = nullptr;
  QPlainTextEdit* lengthOffset = nullptr;
  QLineEdit* offsetHeight = nullptr;
  QLineEdit* changeAt = nullptr;
  QLineEdit* changeG30 = nullptr;
  QSpinBox* lineStart = nullptr;
  QSpinBox* lineStep = nullptr;
  QCheckBox* point = nullptr;
  if (lathe) {
    start = linesEdit(QStringLiteral("camMyPostStart"), body.value(QStringLiteral("start")),
                      MainWindow::tr("The tape mark and the program's number, {number} and {name}"));
    form->addRow(MainWindow::tr("Start"), start);
    modes = linesEdit(QStringLiteral("camMyPostModes"), body.value(QStringLiteral("modes")),
                      MainWindow::tr("The modes, written again after manual G-code"));
    form->addRow(MainWindow::tr("Modes"), modes);
  }
  auto* header = linesEdit(QStringLiteral("camMyPostHeader"), body.value(QStringLiteral("header")),
                           MainWindow::tr("The lines of the program's header"));
  form->addRow(MainWindow::tr("Header"), header);
  if (lathe) {
    toolChangeLine = lineEdit(QStringLiteral("camMyPostToolChange"), str(body, "tool_change"),
                              MainWindow::tr("The turret's index: {station}, {offset}, {station2}, {offset2}"));
    form->addRow(MainWindow::tr("Tool change"), toolChangeLine);
    change->addItem(MainWindow::tr("As the lathe says"), QStringLiteral("machine"));
    change->addItem(MainWindow::tr("By G30"), QStringLiteral("g30"));
    change->addItem(MainWindow::tr("A rapid to the setup's change position"), QStringLiteral("rapid"));
    change->setCurrentIndex(std::max(0, change->findData(str(body, "change_position"))));
    form->addRow(MainWindow::tr("Change position"), change);
    changeG30 = lineEdit(QStringLiteral("camMyPostChangeG30"), str(body, "change_g30"),
                         MainWindow::tr("The block that goes to the tool change position by G30"));
    form->addRow(MainWindow::tr("G30 block"), changeG30);
  } else {
    firstRetract = linesEdit(QStringLiteral("camMyPostFirstRetract"), body.value(QStringLiteral("first_retract")),
                             MainWindow::tr("Before the first tool change, like G53 G0 Z0; empty: the safe height"));
    // Disabled: no move at all before the first change, stored apart from
    // the empty lines (mitcad#4319).
    firstRetractDisabled = new QCheckBox(MainWindow::tr("Disabled"));
    firstRetractDisabled->setObjectName(QStringLiteral("camMyPostFirstRetractDisabled"));
    firstRetractDisabled->setChecked(body.value(QStringLiteral("first_retract_disabled")).toBool());
    firstRetractDisabled->setToolTip(MainWindow::tr("No move before the first tool change, not even to the safe height"));
    auto* firstRow = new QWidget;
    auto* firstLayout = new QHBoxLayout(firstRow);
    firstLayout->setContentsMargins(0, 0, 0, 0);
    firstLayout->addWidget(firstRetract, 1);
    firstLayout->addWidget(firstRetractDisabled, 0, Qt::AlignTop);
    form->addRow(MainWindow::tr("First move up"), firstRow);
    const auto enableFirst = [firstRetract, firstRetractDisabled] {
      firstRetract->setEnabled(!firstRetractDisabled->isChecked());
    };
    enableFirst();
    QObject::connect(firstRetractDisabled, &QCheckBox::toggled, &dialog, enableFirst);
    toolChangeLines =
        linesEdit(QStringLiteral("camMyPostToolChange"), body.value(QStringLiteral("tool_change")),
                  MainWindow::tr("The lines of a change by the controller's changer: {tool}, {name}"));
    form->addRow(MainWindow::tr("Tool change"), toolChangeLines);
    manualChange = linesEdit(QStringLiteral("camMyPostManualChange"), body.value(QStringLiteral("manual_change")),
                             MainWindow::tr("The lines of a change by hand: {tool}, {name}"));
    form->addRow(MainWindow::tr("Manual tool change"), manualChange);
    // The next tool selected ahead of its change (mitcad#3014).
    preload = linesEdit(QStringLiteral("camMyPostPreload"), body.value(QStringLiteral("preload")),
                        MainWindow::tr("The next tool selected after a change by the changer: {tool}; empty: none"));
    form->addRow(MainWindow::tr("Next tool"), preload);
    // The length offset and the height it goes to (mitcad#4319).
    lengthOffset = linesEdit(QStringLiteral("camMyPostLengthOffset"), body.value(QStringLiteral("length_offset")),
                             MainWindow::tr("The tool length offset after a change: {tool}, {length}, {clearance}"));
    form->addRow(MainWindow::tr("Tool length offset"), lengthOffset);
    const QJsonValue height = body.value(QStringLiteral("offset_clearance"));
    offsetHeight = lineEdit(QStringLiteral("camMyPostOffsetHeight"),
                            height.isDouble() ? QString::number(height.toDouble()) : QString(),
                            MainWindow::tr("{clearance} in millimeters; the first tool goes across at it. Empty: none"));
    form->addRow(MainWindow::tr("Length offset height"), offsetHeight);
    const QJsonObject position = body.value(QStringLiteral("change_position")).toObject();
    change->addItem(MainWindow::tr("None"), QStringLiteral("none"));
    change->addItem(MainWindow::tr("G28"), QStringLiteral("g28"));
    change->addItem(MainWindow::tr("G30"), QStringLiteral("g30"));
    change->addItem(MainWindow::tr("A rapid to a machine position"), QStringLiteral("machine"));
    change->setCurrentIndex(std::max(0, change->findData(str(position, "kind"))));
    form->addRow(MainWindow::tr("Change position"), change);
    QStringList at;
    for (const QJsonValue& v : position.value(QStringLiteral("at")).toArray()) {
      at << QString::number(v.toDouble());
    }
    changeAt = lineEdit(QStringLiteral("camMyPostChangeAt"), at.join(QLatin1Char(' ')),
                        MainWindow::tr("The machine position X Y Z in millimeters"));
    form->addRow(MainWindow::tr("Machine position"), changeAt);
    const auto enableAt = [change, changeAt] {
      changeAt->setEnabled(change->currentData().toString() == QStringLiteral("machine"));
    };
    enableAt();
    QObject::connect(change, &QComboBox::currentIndexChanged, &dialog, enableAt);
  }
  // The spindle and coolant codes, and a mill's dwell, tool numbers, tool
  // table, probing, one work zero and notices (mitcad#2880).
  auto* spindleCw = lineEdit(QStringLiteral("camMyPostSpindleCw"), str(body, "spindle_cw"),
                             lathe ? MainWindow::tr("The spindle's clockwise start code")
                                   : MainWindow::tr("The spindle on clockwise: {rpm}; empty: the post has no such command"));
  form->addRow(MainWindow::tr("Spindle clockwise"), spindleCw);
  auto* spindleCcw =
      lineEdit(QStringLiteral("camMyPostSpindleCcw"), str(body, "spindle_ccw"),
               lathe ? MainWindow::tr("The spindle's counter-clockwise start code")
                     : MainWindow::tr("The spindle on counter-clockwise: {rpm}; empty: the post has no such command"));
  form->addRow(MainWindow::tr("Spindle counter-clockwise"), spindleCcw);
  QPlainTextEdit* spindleOffLines = nullptr;
  QLineEdit* spindleOff = nullptr;
  QCheckBox* spindleWaits = nullptr;
  QLineEdit* rpm = nullptr;
  QLineEdit* css = nullptr;
  QLineEdit* spindleLimit = nullptr;
  if (lathe) {
    spindleOff = lineEdit(QStringLiteral("camMyPostSpindleOff"), str(body, "spindle_off"),
                          MainWindow::tr("The code that stops the spindle"));
    form->addRow(MainWindow::tr("Spindle stop"), spindleOff);
    rpm = lineEdit(QStringLiteral("camMyPostRpm"), str(body, "rpm"),
                   MainWindow::tr("A constant spindle speed: {rpm}, {m} (the start code)"));
    form->addRow(MainWindow::tr("Constant speed"), rpm);
    css = lineEdit(QStringLiteral("camMyPostCss"), str(body, "css"),
                   MainWindow::tr("A constant surface speed: {speed}, {limit}, {m} (the start code)"));
    form->addRow(MainWindow::tr("Constant surface speed"), css);
    spindleLimit = lineEdit(QStringLiteral("camMyPostSpindleLimit"), str(body, "spindle_limit"),
                            MainWindow::tr("The spindle's limit before a surface speed: {rpm}; empty: in its block"));
    form->addRow(MainWindow::tr("Spindle limit"), spindleLimit);
  } else {
    spindleOffLines = linesEdit(QStringLiteral("camMyPostSpindleOff"), body.value(QStringLiteral("spindle_off")),
                                MainWindow::tr("The lines that stop the spindle"));
    form->addRow(MainWindow::tr("Spindle stop"), spindleOffLines);
    spindleWaits = new QCheckBox(MainWindow::tr("The spindle command waits for the speed"));
    spindleWaits->setObjectName(QStringLiteral("camMyPostSpindleWaits"));
    spindleWaits->setChecked(body.value(QStringLiteral("spindle_waits")).toBool());
    spindleWaits->setToolTip(MainWindow::tr("No dwell for the spindle's spin-up after it starts"));
    form->addRow(QString(), spindleWaits);
  }
  auto* coolantOff = lineEdit(QStringLiteral("camMyPostCoolantOff"), str(body, "coolant_off"),
                              MainWindow::tr("The code that turns the coolant off"));
  form->addRow(MainWindow::tr("Coolant off"), coolantOff);
  auto* flood = lineEdit(QStringLiteral("camMyPostFlood"), str(body, "flood"),
                         MainWindow::tr("Flood coolant on; empty: the post has no such command"));
  form->addRow(MainWindow::tr("Flood coolant"), flood);
  auto* mist = lineEdit(QStringLiteral("camMyPostMist"), str(body, "mist"),
                        MainWindow::tr("Mist coolant on; empty: the post has no such command"));
  form->addRow(MainWindow::tr("Mist coolant"), mist);
  auto* air = lineEdit(QStringLiteral("camMyPostAir"), str(body, "air"),
                       MainWindow::tr("Air blast on; empty: the post has no such command"));
  form->addRow(MainWindow::tr("Air blast"), air);
  QLineEdit* dwell = nullptr;
  QSpinBox* toolFrom = nullptr;
  QSpinBox* toolTo = nullptr;
  QPlainTextEdit* toolTable = nullptr;
  QPlainTextEdit* probe = nullptr;
  QPlainTextEdit* noticesMm = nullptr;
  QPlainTextEdit* noticesInch = nullptr;
  QCheckBox* oneWorkZero = nullptr;
  if (!lathe) {
    dwell = lineEdit(QStringLiteral("camMyPostDwell"), str(body, "dwell"),
                     MainWindow::tr("A pause of {seconds} for the spindle's spin-up; empty: no dwell"));
    form->addRow(MainWindow::tr("Dwell"), dwell);
    // The tool numbers the tool change takes: from, to (No limit: any).
    const QJsonArray range = body.value(QStringLiteral("tool_numbers")).toArray();
    toolFrom = new QSpinBox;
    toolFrom->setObjectName(QStringLiteral("camMyPostToolFrom"));
    toolFrom->setRange(0, 999999);
    toolFrom->setValue(range.size() == 2 ? static_cast<int>(range.at(0).toDouble()) : 0);
    toolFrom->setToolTip(MainWindow::tr("The lowest tool number the tool change takes"));
    toolTo = new QSpinBox;
    toolTo->setObjectName(QStringLiteral("camMyPostToolTo"));
    toolTo->setRange(0, 999999);
    toolTo->setSpecialValueText(MainWindow::tr("No limit"));
    const qint64 highest = range.size() == 2 ? static_cast<qint64>(range.at(1).toDouble()) : kAnyToolNumber;
    toolTo->setValue(highest > toolTo->maximum() ? 0 : static_cast<int>(highest));
    toolTo->setToolTip(MainWindow::tr("The highest tool number the tool change takes"));
    auto* numbersRow = new QWidget;
    auto* numbersLayout = new QHBoxLayout(numbersRow);
    numbersLayout->setContentsMargins(0, 0, 0, 0);
    numbersLayout->addWidget(toolFrom, 1);
    numbersLayout->addWidget(new QLabel(MainWindow::tr("to")));
    numbersLayout->addWidget(toolTo, 1);
    form->addRow(MainWindow::tr("Tool numbers"), numbersRow);
    toolTable = linesEdit(QStringLiteral("camMyPostToolTable"), body.value(QStringLiteral("tool_table")),
                          MainWindow::tr("Per tool where a header line is {tool_table}: {tool}, {name}, {radius}"));
    form->addRow(MainWindow::tr("Tool table"), toolTable);
    probe = linesEdit(QStringLiteral("camMyPostProbe"), body.value(QStringLiteral("probe")),
                      MainWindow::tr("Where a header line is {probe}: {work_offset}, {work_offset_number}"));
    form->addRow(MainWindow::tr("Probe the work zero"), probe);
    noticesMm = linesEdit(QStringLiteral("camMyPostNoticesMm"), body.value(QStringLiteral("notices_mm")),
                          MainWindow::tr("Comments before the header of a program in millimeters, always written"));
    form->addRow(MainWindow::tr("Notices in mm"), noticesMm);
    noticesInch = linesEdit(QStringLiteral("camMyPostNoticesInch"), body.value(QStringLiteral("notices_inch")),
                            MainWindow::tr("Comments before the header of a program in inches, always written"));
    form->addRow(MainWindow::tr("Notices in inches"), noticesInch);
    oneWorkZero = new QCheckBox(MainWindow::tr("One work zero, set in the controller"));
    oneWorkZero->setObjectName(QStringLiteral("camMyPostOneWorkZero"));
    oneWorkZero->setChecked(body.value(QStringLiteral("one_work_zero")).toBool());
    oneWorkZero->setToolTip(MainWindow::tr("Refuses a setup whose work offset is not G54"));
    form->addRow(QString(), oneWorkZero);
  }
  auto* programEnd = linesEdit(QStringLiteral("camMyPostProgramEnd"), body.value(QStringLiteral("program_end")),
                               MainWindow::tr("The lines that end the program"));
  form->addRow(MainWindow::tr("Program end"), programEnd);
  auto* footer = linesEdit(QStringLiteral("camMyPostFooter"), body.value(QStringLiteral("footer")),
                           MainWindow::tr("The lines after the program's end"));
  form->addRow(MainWindow::tr("Footer"), footer);
  form->addRow(MainWindow::tr("Comments"), comments);
  form->addRow(MainWindow::tr("Line numbers"), lineNumbers);
  if (!lathe) {
    lineStart = new QSpinBox;
    lineStart->setObjectName(QStringLiteral("camMyPostLineStart"));
    lineStart->setRange(0, 99990);
    lineStart->setValue(body.value(QStringLiteral("line_number_start")).toInt(10));
    lineStart->setToolTip(MainWindow::tr("The first line number"));
    form->addRow(MainWindow::tr("First line number"), lineStart);
    lineStep = new QSpinBox;
    lineStep->setObjectName(QStringLiteral("camMyPostLineStep"));
    lineStep->setRange(1, 1000);
    lineStep->setValue(body.value(QStringLiteral("line_number_step")).toInt(10));
    lineStep->setToolTip(MainWindow::tr("The step between two line numbers"));
    form->addRow(MainWindow::tr("Line number step"), lineStep);
  }
  form->addRow(MainWindow::tr("Decimals in mm"), digitsMm);
  form->addRow(MainWindow::tr("Decimals in inches"), digitsInch);
  if (!lathe) {
    point = new QCheckBox(MainWindow::tr("A decimal point in every number"));
    point->setObjectName(QStringLiteral("camMyPostPoint"));
    point->setChecked(numbers.value(QStringLiteral("point")).toBool());
    point->setToolTip(MainWindow::tr("Writes 10. for ten, as some controls read whole numbers"));
    form->addRow(QString(), point);
  }
  auto* help = new QLabel(MainWindow::tr(
      "The post is a copy: MitCad's updates do not change what it writes. Values in braces are filled in "
      "as the program is written; a line in parentheses is a comment."));
  help->setWordWrap(true);
  auto* error = new QLabel;
  error->setObjectName(QStringLiteral("camMyPostError"));
  error->setWordWrap(true);
  error->hide();
  auto* contents = new QWidget;
  contents->setLayout(form);
  auto* scroll = new FittingScrollArea;
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setWidget(contents);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Save | QDialogButtonBox::Cancel);
  buttons->button(QDialogButtonBox::Save)->setObjectName(QStringLiteral("camMyPostSave"));
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, [&] {
    QJsonObject edited = post;
    edited.insert(QStringLiteral("name"), name->text().trimmed());
    QJsonObject b = body;
    b.insert(QStringLiteral("header"), linesOf(header->toPlainText()));
    b.insert(QStringLiteral("program_end"), linesOf(programEnd->toPlainText()));
    b.insert(QStringLiteral("footer"), linesOf(footer->toPlainText()));
    b.insert(QStringLiteral("comments"), settingOf(comments));
    b.insert(QStringLiteral("line_numbers"), settingOf(lineNumbers));
    QJsonObject digits = numbers;
    digits.insert(QStringLiteral("length_mm"), digitsMm->value());
    digits.insert(QStringLiteral("length_inch"), digitsInch->value());
    // The spindle and coolant codes (mitcad#2880).
    b.insert(QStringLiteral("flood"), optionalCode(flood));
    b.insert(QStringLiteral("mist"), optionalCode(mist));
    b.insert(QStringLiteral("air"), optionalCode(air));
    b.insert(QStringLiteral("coolant_off"), coolantOff->text().trimmed());
    if (lathe) {
      b.insert(QStringLiteral("spindle_cw"), spindleCw->text().trimmed());
      b.insert(QStringLiteral("spindle_ccw"), spindleCcw->text().trimmed());
      b.insert(QStringLiteral("spindle_off"), spindleOff->text().trimmed());
      b.insert(QStringLiteral("rpm"), rpm->text().trimmed());
      b.insert(QStringLiteral("css"), css->text().trimmed());
      b.insert(QStringLiteral("spindle_limit"), optionalCode(spindleLimit));
    } else {
      b.insert(QStringLiteral("spindle_cw"), optionalCode(spindleCw));
      b.insert(QStringLiteral("spindle_ccw"), optionalCode(spindleCcw));
      b.insert(QStringLiteral("spindle_off"), linesOf(spindleOffLines->toPlainText()));
      b.insert(QStringLiteral("spindle_waits"), spindleWaits->isChecked());
      b.insert(QStringLiteral("dwell"), optionalCode(dwell));
      if (toolFrom->value() == 0 && toolTo->value() == 0) {
        b.insert(QStringLiteral("tool_numbers"), QJsonValue(QJsonValue::Null));
      } else {
        b.insert(QStringLiteral("tool_numbers"),
                 QJsonArray{QJsonValue(static_cast<qint64>(toolFrom->value())),
                            QJsonValue(toolTo->value() == 0 ? kAnyToolNumber
                                                            : static_cast<qint64>(toolTo->value()))});
      }
      // Written only when used, so that a post without them stays as an
      // earlier MitCad reads it.
      const auto setLines = [&b](const char* key, const QPlainTextEdit* edit) {
        const QJsonArray lines = linesOf(edit->toPlainText());
        if (lines.isEmpty()) {
          b.remove(QString::fromLatin1(key));
        } else {
          b.insert(QString::fromLatin1(key), lines);
        }
      };
      setLines("tool_table", toolTable);
      setLines("probe", probe);
      setLines("notices_mm", noticesMm);
      setLines("notices_inch", noticesInch);
      setLines("preload", preload);
      // Disabled keeps no lines of its own (mitcad#4319).
      if (firstRetractDisabled->isChecked()) {
        b.remove(QStringLiteral("first_retract"));
        b.insert(QStringLiteral("first_retract_disabled"), true);
      } else {
        setLines("first_retract", firstRetract);
        b.remove(QStringLiteral("first_retract_disabled"));
      }
      b.insert(QStringLiteral("length_offset"), linesOf(lengthOffset->toPlainText()));
      const QString heightText = offsetHeight->text().trimmed();
      if (heightText.isEmpty()) {
        b.remove(QStringLiteral("offset_clearance"));
      } else {
        bool ok = false;
        const double mm = heightText.toDouble(&ok);
        if (!ok || !std::isfinite(mm)) {
          error->setText(MainWindow::tr("Type the length offset height as a number in millimeters."));
          error->show();
          return;
        }
        b.insert(QStringLiteral("offset_clearance"), mm);
      }
      if (oneWorkZero->isChecked()) {
        b.insert(QStringLiteral("one_work_zero"), true);
      } else {
        b.remove(QStringLiteral("one_work_zero"));
      }
    }
    if (lathe) {
      b.insert(QStringLiteral("start"), linesOf(start->toPlainText()));
      b.insert(QStringLiteral("modes"), linesOf(modes->toPlainText()));
      b.insert(QStringLiteral("tool_change"), toolChangeLine->text().trimmed());
      b.insert(QStringLiteral("change_position"), change->currentData().toString());
      b.insert(QStringLiteral("change_g30"), changeG30->text().trimmed());
    } else {
      b.insert(QStringLiteral("tool_change"), linesOf(toolChangeLines->toPlainText()));
      b.insert(QStringLiteral("manual_change"), linesOf(manualChange->toPlainText()));
      QJsonObject position{{QStringLiteral("kind"), change->currentData().toString()}};
      if (change->currentData().toString() == QStringLiteral("machine")) {
        const QStringList words =
            changeAt->text().split(QRegularExpression(QStringLiteral("[\\s,;]+")), Qt::SkipEmptyParts);
        QJsonArray at;
        for (const QString& word : words) {
          bool ok = false;
          const double v = word.toDouble(&ok);
          if (ok) {
            at.append(v);
          }
        }
        if (at.size() != 3 || words.size() != 3) {
          error->setText(MainWindow::tr("Type the machine position as three numbers in millimeters: X Y Z."));
          error->show();
          return;
        }
        position.insert(QStringLiteral("at"), at);
      }
      b.insert(QStringLiteral("change_position"), position);
      b.insert(QStringLiteral("line_number_start"), lineStart->value());
      b.insert(QStringLiteral("line_number_step"), lineStep->value());
      digits.insert(QStringLiteral("point"), point->isChecked());
    }
    b.insert(QStringLiteral("numbers"), digits);
    edited.insert(part, b);
    const QString problem = save(edited);
    if (!problem.isEmpty()) {
      error->setText(problem);
      error->show();
      qInfo().noquote() << QStringLiteral("CAM my post refused: %1").arg(problem);
      return;
    }
    dialog.accept();
  });
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(help);
  layout->addWidget(scroll, 1);
  layout->addWidget(error);
  layout->addWidget(buttons);
  qInfo().noquote() << QStringLiteral("CAM my post dialog: %1, %2").arg(str(post, "name"), part);
  prepareModal(&dialog);
  fitWindowToContents(&dialog);
  return execDialog(&dialog) == QDialog::Accepted;
}

// The changed lines of a repeat post as the comparison shows them: per run
// its place in the new program, the earlier lines after "-" and the new
// ones after "+".
QString changesText(const QJsonObject& compare) {
  QStringList rows;
  for (const QJsonValue& value : compare.value(QStringLiteral("changes")).toArray()) {
    const QJsonObject change = value.toObject();
    rows << MainWindow::tr("Line %1:").arg(change.value(QStringLiteral("new_line")).toInt());
    for (const QJsonValue& line : change.value(QStringLiteral("old")).toArray()) {
      rows << QStringLiteral("- ") + line.toString();
    }
    for (const QJsonValue& line : change.value(QStringLiteral("new")).toArray()) {
      rows << QStringLiteral("+ ") + line.toString();
    }
    rows << QString();
  }
  if (!compare.value(QStringLiteral("complete")).toBool(true)) {
    rows << MainWindow::tr("More lines changed than are shown here.");
  }
  return rows.join(QLatin1Char('\n'));
}

// The comparison before a repeat post writes a program that the post
// writes differently from the one last posted, from the same toolpaths and
// choices: the changed lines, then Write Anyway or Cancel. True to write.
bool confirmChangedProgram(QWidget* parent, const QString& setupName, const QJsonObject& compare) {
  const int changed = compare.value(QStringLiteral("changed")).toInt();
  const QString posted = str(compare, "posted");
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camPostCompare"));
  dialog.setWindowTitle(MainWindow::tr("Post Process"));
  QString message =
      posted.isEmpty()
          ? MainWindow::tr("This MitCad writes the program of %1 differently from the one you posted before, "
                           "from the same toolpaths and choices: %n line(s) changed.",
                           nullptr, changed)
                .arg(setupName)
          : MainWindow::tr("This MitCad writes the program of %1 differently from the one you posted on %2, "
                           "from the same toolpaths and choices: %n line(s) changed.",
                           nullptr, changed)
                .arg(setupName, QLocale().toString(QDate::fromString(posted, Qt::ISODate), QLocale::ShortFormat));
  if (compare.value(QStringLiteral("changes")).toArray().isEmpty()) {
    message = posted.isEmpty()
                  ? MainWindow::tr("This MitCad writes the program of %1 differently from the one you posted "
                                   "before, from the same toolpaths and choices. The program is too long to "
                                   "show its changed lines.")
                        .arg(setupName)
                  : MainWindow::tr("This MitCad writes the program of %1 differently from the one you posted on "
                                   "%2, from the same toolpaths and choices. The program is too long to show "
                                   "its changed lines.")
                        .arg(setupName,
                             QLocale().toString(QDate::fromString(posted, Qt::ISODate), QLocale::ShortFormat));
  }
  auto* notice = new QLabel(noticeLevelText(NoticeLevel::Warning, message));
  notice->setObjectName(QStringLiteral("camPostCompareNotice"));
  notice->setWordWrap(true);
  notice->setMargin(8);
  notice->setAutoFillBackground(true);
  QPalette palette = notice->palette();
  palette.setColor(QPalette::Window, noticeFill(NoticeLevel::Warning, palette));
  notice->setPalette(palette);
  auto* lines = new QPlainTextEdit(changesText(compare));
  lines->setObjectName(QStringLiteral("camPostCompareLines"));
  lines->setReadOnly(true);
  lines->setLineWrapMode(QPlainTextEdit::NoWrap);
  lines->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
  lines->setMinimumSize(520, 240);
  lines->setVisible(!compare.value(QStringLiteral("changes")).toArray().isEmpty());
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  buttons->button(QDialogButtonBox::Ok)->setText(MainWindow::tr("Write Anyway…"));
  buttons->button(QDialogButtonBox::Ok)->setObjectName(QStringLiteral("camPostCompareWrite"));
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(notice);
  layout->addWidget(lines, 1);
  layout->addWidget(buttons);
  qInfo().noquote() << QStringLiteral("CAM post compare: %1, %2 line(s) changed since %3")
                           .arg(setupName)
                           .arg(changed)
                           .arg(posted.isEmpty() ? QStringLiteral("before") : posted);
  // The lines the dialog lists, the first 200 rows (mitcad#2880: its UI
  // test reads them).
  QStringList shown = lines->toPlainText().split(QLatin1Char('\n'), Qt::SkipEmptyParts);
  if (shown.size() > 200) {
    shown = shown.mid(0, 200) << QStringLiteral("…");
  }
  qInfo().noquote() << QStringLiteral("CAM post compare lines: %1").arg(shown.join(QStringLiteral(" | ")));
  prepareModal(&dialog);
  const bool write = execDialog(&dialog) == QDialog::Accepted;
  qInfo().noquote() << QStringLiteral("CAM post compare: %1").arg(write ? QStringLiteral("written anyway")
                                                                         : QStringLiteral("cancelled"));
  return write;
}

} // namespace

// Save as My Post (mitcad#2838; from Edit Machine's Controller too,
// mitcad#2880): declared in CamMachinesDialog.hpp.
QString saveAsMyPost(QWidget* parent, const CamMachinesDialog::Host& host, const QString& from,
                     const QString& fromLabel) {
  QJsonObject answer;
  try {
    answer = host.query({{QStringLiteral("query"), QStringLiteral("cam_my_post_template")},
                         {QStringLiteral("dialect"), from}})
                 .toObject();
  } catch (const std::exception& e) {
    const QString error = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM my post not copied: %1: %2").arg(from, error);
    sheetWarning(parent, MainWindow::tr("Save as My Post"),
                 MainWindow::tr("Could not copy the post of %1:\n%2").arg(fromLabel, modelMessage(userText(error))));
    return {};
  }
  const QString id = str(answer, "id");
  const QString controller = str(answer, "controller");
  const bool kept = editMyPost(parent, answer.value(QStringLiteral("post")).toObject(),
                               [&host, &id](const QJsonObject& post) -> QString {
                                 QJsonObject result;
                                 if (host.run({{QStringLiteral("cmd"), QStringLiteral("cam_my_post_put")},
                                               {QStringLiteral("id"), id},
                                               {QStringLiteral("post"), post}},
                                              &result)) {
                                   qInfo().noquote() << QStringLiteral("CAM my post saved: %1, version %2")
                                                            .arg(str(result, "controller"))
                                                            .arg(result.value(QStringLiteral("version")).toInt());
                                   return QString();
                                 }
                                 return modelMessage(userText(host.lastError()));
                               });
  if (!kept) {
    return {};
  }
  // In a library too, for other designs: the window's library, else the
  // user's when there is one.
  QString library = host.library;
  if (library.isEmpty()) {
    QJsonObject libraries;
    try {
      QJsonObject asking{{QStringLiteral("query"), QStringLiteral("cam_library")}};
      if (!host.projectFolder.isEmpty()) {
        asking.insert(QStringLiteral("project"), host.projectFolder);
      }
      libraries = host.query(asking).toObject();
    } catch (const std::exception&) {
    }
    if (libraries.value(QStringLiteral("folders")).toObject().contains(QStringLiteral("user"))) {
      library = QStringLiteral("user");
    }
  }
  if (!library.isEmpty()) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_my_post_to_library")},
                        {QStringLiteral("id"), id},
                        {QStringLiteral("library"), library}};
    if (!host.projectFolder.isEmpty()) {
      command.insert(QStringLiteral("project"), host.projectFolder);
    }
    QJsonObject saved;
    if (host.run(command, &saved)) {
      qInfo().noquote() << QStringLiteral("CAM my post in the library: %1").arg(str(saved, "path"));
    }
  }
  return controller;
}

// ---------------------------------------------------------------------------
// Save as Holder (TL6b): a body modelled as a holder sits in the spindle
// (its axis on Z, the gauge line on the XY plane, the holder down along
// -Z) saved into the user's CAM library as a holder of the user's own.

void MainWindow::saveBodyAsHolder(const QString& body) {
  QJsonObject seen;
  try {
    seen = query({{QStringLiteral("query"), QStringLiteral("cam_holder_from_body")}, {QStringLiteral("body"), body}})
               .toObject();
  } catch (const std::exception& e) {
    const QString why = modelMessage(userText(QString::fromUtf8(e.what())));
    qInfo().noquote() << QStringLiteral("Save as Holder refused: %1").arg(why);
    sheetWarning(this, tr("Save as Holder"), why);
    return;
  }
  const QLocale locale;
  const auto mm = [&locale](double v) { return locale.toString(v, 'f', 2); };
  const QString label =
      tr("Gauge length %1 mm, largest diameter %2 mm; its picture is the body (%3 triangles). Saved in your CAM "
         "library: a tool whose holder has this name uses it.\n\nName:")
          .arg(mm(seen.value(QStringLiteral("gauge_length")).toDouble()),
               mm(seen.value(QStringLiteral("diameter")).toDouble()),
               locale.toString(seen.value(QStringLiteral("triangles")).toInt()));
  bool accepted = false;
  const QString name = dialogText(this, tr("Save as Holder"), label, str(seen, "name"), &accepted).simplified();
  if (!accepted || name.isEmpty()) {
    return;
  }
  bool replace = false;
  try {
    const QJsonObject holders = query({{QStringLiteral("query"), QStringLiteral("cam_holders")}}).toObject();
    for (const QJsonValue& entry : holders.value(QStringLiteral("own")).toArray()) {
      const QJsonObject h = entry.toObject();
      if (str(h, "library") == QStringLiteral("user") &&
          str(h, "name").simplified().compare(name, Qt::CaseInsensitive) == 0) {
        if (sheetQuestion(this, tr("Save as Holder"),
                          tr("Your library has a holder named %1. Replace it?").arg(str(h, "name")),
                          QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
          return;
        }
        replace = true;
      }
    }
  } catch (const std::exception&) {
  }
  QJsonObject saved;
  if (!runCommand({{QStringLiteral("cmd"), QStringLiteral("cam_holder_save")},
                   {QStringLiteral("body"), body},
                   {QStringLiteral("name"), name},
                   {QStringLiteral("replace"), replace}},
                  &saved)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM holder saved: %1, gauge length %2, %3")
                           .arg(str(saved, "name"), mm(saved.value(QStringLiteral("gauge_length")).toDouble()),
                                str(saved, "path"));
  showStatus(tr("Holder %1 saved in your CAM library.").arg(str(saved, "name")), NoticeLevel::Success);
}

// ---------------------------------------------------------------------------
// Select Chain (mitcad#3013)

bool MainWindow::camChainOffered(const SelectionItem& item) const {
  // Only Contour's Outlines take edges as outlines: not the setup's axes,
  // not Drill's round edges (points), not another command's edges.
  return m_session && item.kind == SelectKind::Edge && !item.owner.isEmpty() && !item.name.isEmpty() &&
         (m_session->def().id == QStringLiteral("make.cam_contour") ||
          m_session->def().id == QStringLiteral("make.cam_chamfer_2d")) &&
         m_session->activeAccepts(item);
}

void MainWindow::selectCamEdgeChain(const SelectionItem& item) {
  if (!camChainOffered(item)) {
    return;
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("cam_edge_chain")},
                      {QStringLiteral("setup"), m_session->state().choice(QStringLiteral("setup")).toInt()},
                      {QStringLiteral("body"), item.owner},
                      {QStringLiteral("edge"), item.name}};
  if (!item.occurrence.isEmpty()) {
    request.insert(QStringLiteral("occurrence"), item.occurrence);
  }
  QJsonObject answer;
  try {
    answer = query(request).toObject();
  } catch (const std::exception& e) {
    // Refused (a vertical edge, a boundary that does not say which loop):
    // the reason in the status bar, the picks as they were.
    const QString why = QString::fromUtf8(e.what());
    qDebug().noquote() << QStringLiteral("Select Chain refused: %1").arg(why);
    showHint(modelMessage(userText(why)));
    return;
  }
  Selection chain;
  QStringList names;
  for (const QJsonValue& edge : answer.value(QStringLiteral("edges")).toArray()) {
    chain.append(SelectionItem{SelectKind::Edge, item.owner, edge.toString(), QString(), item.occurrence});
    names << edge.toString();
  }
  qDebug().noquote() << QStringLiteral("Select Chain: %1 edges round %2: %3")
                            .arg(chain.size())
                            .arg(answer.value(QStringLiteral("face")).toString(), names.join(QStringLiteral(", ")));
  // As a window adds: the edges not picked yet, none taken out, the other
  // picks kept.
  m_session->picked(chain, Qt::NoModifier, true);
}

// ---------------------------------------------------------------------------
// Registration

void MainWindow::registerCamCommands() {
  m_registry->add(camSetupCommand());
  for (const OperationKind& kind : kOperationKinds) {
    m_registry->add(camOperationCommand(QString::fromLatin1(kind.type)));
  }
  // Turning on a lathe (mitcad#1869, cam/MainWindowCamTurning.cpp).
  registerCamTurningCommands();
  // Router Edge milling (mitcad#2604, step 7, cam/MainWindowCamRouter.cpp).
  m_registry->add(camRouterEdgeCommand());
  // Toolpath patterns (PT2, cam/MainWindowCamPattern.cpp).
  m_registry->add(camPatternCommand());
  // Nest Parts… and Export Nest PDF… (mitcad#3362, cam/MainWindowCamNest.cpp).
  registerCamNestCommands();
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
  // Your machine library edited in place, from Tools › Libraries, also with
  // no design open (mitcad#2839).
  CommandDef library = action("tools.cam_machine_library", tr("Machine Library…"), "cnc-machines",
                              tr("Your own CNC machines and their tools: create, edit, import and delete them"),
                              [this] { openCamMachineLibrary(); });
  library.mode = CommandDef::Mode::Any;
  library.keywords = {QStringLiteral("cam"),     QStringLiteral("cnc"),        QStringLiteral("machine"),
                      QStringLiteral("tool"),    QStringLiteral("my library"), QStringLiteral("library"),
                      QStringLiteral("end mill"), QStringLiteral("tool library")};
  m_registry->add(library);
  // Standard tool libraries and tool cribs (docs/cam.md), from CNC ›
  // Libraries and Tools › Libraries, also with no design open.
  CommandDef toolLibrary = action("tools.cam_tool_library", tr("Tool Library…"), "cnc-tool-library",
                                  tr("The Libraries window: tool libraries and cribs, machines and holders"),
                                  [this] { openCamToolLibrary(); });
  toolLibrary.mode = CommandDef::Mode::Any;
  toolLibrary.keywords = {QStringLiteral("cam"),          QStringLiteral("cnc"),       QStringLiteral("tool"),
                          QStringLiteral("tool library"), QStringLiteral("tool crib"), QStringLiteral("crib"),
                          QStringLiteral("end mill"),     QStringLiteral("library"),   QStringLiteral("cutter")};
  m_registry->add(toolLibrary);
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
      // Its name for the setup panel's manual G-code place (mitcad#2506);
      // its inputs for the areas a rest machining following it starts
      // with (mitcad#2821).
      operations.append(QJsonObject{{QStringLiteral("id"), idOf(op)},
                                    {QStringLiteral("name"), str(op, "name")},
                                    {QStringLiteral("sub_spindle"), op.value(QStringLiteral("sub_spindle")).toBool()},
                                    {QStringLiteral("suppressed"), op.value(QStringLiteral("suppressed")).toBool()},
                                    {QStringLiteral("inputs"), op.value(QStringLiteral("inputs"))}});
    }
    setups.append(QJsonObject{{QStringLiteral("id"), idOf(setup)},
                              {QStringLiteral("name"), str(setup, "name")},
                              {QStringLiteral("machine"), str(setup, "machine")},
                              {QStringLiteral("lathe"), setup.value(QStringLiteral("lathe"))},
                              {QStringLiteral("stock_material"), str(setup, "stock_material")},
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
  // Its whole name under its button, translated where a language's is long
  // (mitcad#2791).
  def.shortLabel = QCoreApplication::translate("RibbonLabel", "New Setup");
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
  const auto givesMachinePosition = [](const CommandState& state) {
    return onMillingMachine(state) && state.checked(kWorkZeroMachinePosition);
  };
  const auto onLathe = [](const CommandState& state) { return onLatheMachine(state); };
  const auto onMill = [](const CommandState& state) { return !onLatheMachine(state); };
  // A mill's work axes (mitcad#3012): which two its Orientation gives,
  // each picked or the design's own; the third follows from them.
  const Choices orientations = {
      {QStringLiteral("z_and_x"), QStringLiteral("Z axis and X axis")},
      {QStringLiteral("z_and_y"), QStringLiteral("Z axis and Y axis")},
      {QStringLiteral("x_and_y"), QStringLiteral("X axis and Y axis")},
  };
  const auto givesAxis = [](const char* axis) {
    return [axis](const CommandState& state) { return followingAxis(state) != QLatin1String(axis); };
  };
  const auto flipsAxis = [](const char* axis) {
    return [axis](const CommandState& state) {
      return !onLatheMachine(state) && followingAxis(state) != QLatin1String(axis);
    };
  };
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
  // The speeds and feeds calculator's work materials (`cutting_data.rs`).
  const Choices stockMaterials = {
      qMakePair(QString(), QStringLiteral("Not given")),
      qMakePair(QStringLiteral("steel_1040"), QStringLiteral("Mild steel 1040")),
      qMakePair(QStringLiteral("steel_4140"), QStringLiteral("Alloy steel 4140")),
      qMakePair(QStringLiteral("stainless_304"), QStringLiteral("Stainless 304")),
      qMakePair(QStringLiteral("stainless_316"), QStringLiteral("Stainless 316")),
      qMakePair(QStringLiteral("aluminium_6061"), QStringLiteral("Aluminum 6061")),
      qMakePair(QStringLiteral("aluminium_7075"), QStringLiteral("Aluminum 7075")),
      qMakePair(QStringLiteral("brass_c360"), QStringLiteral("Brass C360")),
      qMakePair(QStringLiteral("copper_c110"), QStringLiteral("Copper C110")),
      qMakePair(QStringLiteral("plastic"), QStringLiteral("Plastic (POM, nylon, PE)")),
      qMakePair(QStringLiteral("softwood"), QStringLiteral("Softwood")),
      qMakePair(QStringLiteral("hardwood"), QStringLiteral("Hardwood")),
      qMakePair(QStringLiteral("mdf"), QStringLiteral("MDF")),
      qMakePair(QStringLiteral("plywood"), QStringLiteral("Plywood"))};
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
      choiceInput(QStringLiteral("stock_material"), tr("Stock Material"), stockMaterials, QString())
          .withTooltip(tr("What the stock is made of: the operations take their tool's speeds for it"))
          .withVisible(onMill),
      // A lathe's stock bore (mitcad#1869), a tube or a drilled hole in
      // either kind of stock.
      valueInput(QStringLiteral("stock_bore"), tr("Stock Bore"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Solid bar"); })
          .withTooltip(tr("The diameter of the stock's hole: a tube or a drilled hole"))
          .withVisible(onLathe),
      choiceInput(QStringLiteral("origin"), tr("Work Zero"), origins, QStringLiteral("top_front_left"))
          .withHeading(tr("Work zero"))
          .withTooltip(tr("Where the program's coordinates are zero in the design"))
          .withVisible(onMill),
      choiceInput(QStringLiteral("lathe_origin"), tr("Work Zero"), latheOrigins, QStringLiteral("part_front"))
          .withHeading(tr("Work zero"))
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
      choiceInput(QStringLiteral("orientation"), tr("Orientation"), orientations, QStringLiteral("z_and_x"))
          .withHeading(tr("Work Axes"))
          .withTooltip(tr("Which two axes you give, picked or the design's own; the third follows from them"))
          .withVisible(onMill),
      selectionInput(QStringLiteral("z"), tr("Z Axis"),
                     SelectKind::Face | SelectKind::Plane | SelectKind::Axis | SelectKind::Edge, 0, 1)
          .withAccepts([](const SelectionItem& item) {
            return item.kind != SelectKind::Face || item.geometry == QStringLiteral("plane") ||
                   item.geometry == QStringLiteral("cylinder");
          })
          .withTooltip(tr("A planar face, a plane or an axis the tool points along; none: the design's Z"))
          .withVisible(givesAxis("z")),
      checkInput(QStringLiteral("flip_z"), tr("Flip Z"))
          .withTooltip(tr("Z the other way; the axis that follows turns with it"))
          .withVisible(flipsAxis("z")),
      // A lathe's Z the other way along the spindle axis (mitcad#2763): a
      // second operation from the part's other end.
      checkInput(QStringLiteral("reverse_z"), tr("Reverse Z"))
          .withTooltip(tr("Turns the part from its other end, as after turning it round in the chuck"))
          .withVisible(onLathe),
      selectionInput(QStringLiteral("x"), tr("X Axis"), SelectKind::Edge | SelectKind::Axis, 0, 1)
          .withTooltip(tr("A straight edge or an axis along X; none: the plane's own"))
          .withVisible(givesAxis("x")),
      checkInput(QStringLiteral("flip_x"), tr("Flip X"))
          .withTooltip(tr("X the other way; the axis that follows turns with it"))
          .withVisible(flipsAxis("x")),
      selectionInput(QStringLiteral("y"), tr("Y Axis"), SelectKind::Edge | SelectKind::Axis, 0, 1)
          .withTooltip(tr("A straight edge or an axis along Y; none: the design's own"))
          .withVisible(givesAxis("y")),
      checkInput(QStringLiteral("flip_y"), tr("Flip Y"))
          .withTooltip(tr("Y the other way; the axis that follows turns with it"))
          .withVisible(flipsAxis("y")),
      choiceInput(QStringLiteral("work_offset"), tr("Work Offset"), offsets, QStringLiteral("1"))
          .withTooltip(tr("The controller's work coordinate system the program uses")),
      valueInput(QStringLiteral("safe_height"), tr("Safe Height"), ValueKind::Length, QStringLiteral("15 mm"))
          .withTooltip(tr("How far above the stock the tool travels and changes")),
      choiceInput(QStringLiteral("machine"), tr("Machine"), {}, kNoMachine)
          .withChoices([](const CommandState& state) { return machineChoices(camData(state)); })
          .withHeading(tr("Machine"))
          .withTooltip(tr("The machine with the tools; From Machine Library… copies one of your library into the "
                          "design"))
          // From Machine Library… (ML3): picked, copied into the design and
          // chosen; cancelled, the machine before stays.
          .withOnChange([this](CommandState& state, const CommandContext&) {
            const QString chosen = state.choice(QStringLiteral("machine"));
            if (chosen != kFromMachineLibrary) {
              state.setText(QStringLiteral("machine_kept"), chosen);
              return;
            }
            const QString kept = state.text(QStringLiteral("machine_kept"));
            state.setChoice(QStringLiteral("machine"), kept.isEmpty() ? kNoMachine : kept);
            const QString added = pickCamLibraryMachine();
            state.setObject(QStringLiteral("cam"), camPanelData());
            if (!added.isEmpty()) {
              state.setChoice(QStringLiteral("machine"), added);
              state.setText(QStringLiteral("machine_kept"), added);
              qInfo().noquote() << QStringLiteral("CAM setup panel: machine %1").arg(added);
            }
          })
          // The design's machine in the Libraries window (ML3).
          .withButtonEdit(tr("Edit Machine…"), tr("Opens the machine of this design in Libraries › Machines"),
                          [this](CommandState& state, const CommandContext&) {
                            const QString machine = state.choice(QStringLiteral("machine"));
                            editCamDesignMachine(machine == kNoMachine ? QString() : machine);
                            state.setObject(QStringLiteral("cam"), camPanelData());
                          }),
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
      checkInput(kWorkZeroMachinePosition, tr("Set the Work Zero's Machine Position"))
          .withTooltip(tr("Uses the work zero's machine coordinates to check travel and keep-out zones"))
          .withVisible(onMillingMachine),
      valueInput(kMachineX, tr("Machine X"), ValueKind::Length, QString())
          .withTooltip(tr("The work zero's X coordinate on the machine"))
          .withVisible(givesMachinePosition),
      valueInput(kMachineY, tr("Machine Y"), ValueKind::Length, QString())
          .withTooltip(tr("The work zero's Y coordinate on the machine"))
          .withVisible(givesMachinePosition),
      valueInput(kMachineZ, tr("Machine Z"), ValueKind::Length, QString())
          .withTooltip(tr("The work zero's Z coordinate on the machine"))
          .withVisible(givesMachinePosition),
      choiceInput(QStringLiteral("dialect"), tr("Controller"), {}, kMachineDialect)
          .withChoices([](const CommandState& state) { return dialectChoices(camData(state)); })
          .withTooltip(tr("The G-code the program is written in")),
      choiceInput(QStringLiteral("units"), tr("Program Units"),
                  {{QStringLiteral("millimetres"), QStringLiteral("Millimeters")}, {QStringLiteral("inches"), QStringLiteral("Inches")}},
                  QStringLiteral("millimetres"))
          .withTooltip(tr("The units of the written program")),
      checkInput(QStringLiteral("probe"), tr("Probe the Work Zero First"))
          .withTooltip(tr("The program starts by probing the work zero on the stock"))
          .withVisible(probesWorkZero),
      // A lathe's own values (mitcad#1869).
      valueInput(QStringLiteral("program_number"), tr("Program Number"), ValueKind::Unitless, QString())
          .withHeading(tr("Lathe"))
          .withAuto([](const CommandState&, const CommandContext&) { return QStringLiteral("1000"); })
          .withTooltip(tr("The number the lathe's control keeps the program under"))
          .withVisible(onLathe),
      // The bodies spun about the spindle axis as the turned profile
      // (mitcad#2629): the material live tools mill afterwards is left.
      checkInput(QStringLiteral("spun_target"), tr("Spun Target"))
          .withTooltip(tr("Turns to the bodies spun about the axis, leaving features at any angle for milling"))
          .withVisible(onLathe),
      // The sub-spindle taking the part over (mitcad#2319).
      checkInput(QStringLiteral("hand_over"), tr("Hand Over to the Sub-Spindle"))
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
          .withTooltip(tr("G-code of your own between operations: a stop to move a clamp, a bar pull on a lathe")),
      noteInput(
          QStringLiteral("manual_note"),
          [](const CommandState&) {
            InputNote note;
            note.text = MainWindow::tr(
                "Manual code: not simulated, not read back. Before it the program stops the coolant and the "
                "spindle and takes the tool clear (to its change position on a lathe, to the safe height on a "
                "mill); after it the program sets the modes, the work offset, the next tool and its spindle "
                "again.");
            return note;
          },
          [](int, const CommandState&, const CommandContext&) {})
          .withVisible([](const CommandState& state) { return hasManual(state); }),
  };
  def.init = [this, defaultMachineNotice](CommandState& state, const CommandContext& context) {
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
    state.setText(QStringLiteral("machine_kept"), state.choice(QStringLiteral("machine")));
    // Program Units from the design's length unit (mitcad#3314), not the
    // machine's: Inches in an inch or foot design, Millimeters otherwise;
    // still the user's per setup, and an edit's load sets the setup's own.
    const QString unit = context.lengthUnit();
    state.setChoice(QStringLiteral("units"), cam::programUnitsFor(unit));
    qInfo().noquote() << QStringLiteral("CAM setup panel: program units %1 (the design in %2)")
                             .arg(state.choice(QStringLiteral("units")), unit);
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
    state.setChoice(QStringLiteral("stock_material"), str(setup, "stock_material"));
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
    // A mill's Orientation and flips (mitcad#3012): Z and X, none, when
    // the setup keeps none.
    const QString orientation = str(wcs, "orientation");
    state.setChoice(QStringLiteral("orientation"), orientation.isEmpty() ? QStringLiteral("z_and_x") : orientation);
    for (const char* axis : {"z", "x", "y"}) {
      const QString flip = QStringLiteral("flip_") + QString::fromLatin1(axis);
      state.setChecked(flip, wcs.value(flip).toBool());
    }
    for (const char* axis : {"z", "x", "y"}) {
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
    state.setText(QStringLiteral("machine_kept"), state.choice(QStringLiteral("machine")));
    // The setup's own machine, never the default for new setups (mitcad#2805).
    qInfo().noquote() << QStringLiteral("CAM setup panel: editing on machine %1")
                             .arg(state.choice(QStringLiteral("machine")));
    const QJsonArray position = setup.value(QStringLiteral("placement")).toArray();
    state.setChecked(kWorkZeroMachinePosition, position.size() == 3);
    if (position.size() == 3) {
      qsizetype index = 0;
      for (const QString& axis : {kMachineX, kMachineY, kMachineZ}) {
        // Keep the exact stored position when the setup is edited.
        const double coordinate = position.at(index++).toDouble();
        state.setText(axis, QString::number(coordinate, 'g', QLocale::FloatingPointShortest) + QStringLiteral(" mm"));
      }
    }
    const QString dialect = str(setup, "dialect");
    state.setChoice(QStringLiteral("dialect"), dialect.isEmpty() ? kMachineDialect : dialect);
    state.setChoice(QStringLiteral("units"),
                    str(setup.value(QStringLiteral("post")).toObject(), "units") == QStringLiteral("inches")
                        ? QStringLiteral("inches")
                        : QStringLiteral("millimetres"));
    qInfo().noquote() << QStringLiteral("CAM setup panel: program units %1 (the setup's)")
                             .arg(state.choice(QStringLiteral("units")));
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
    // A mill setup's own (PT4).
    cam::loadManualCode(state, cam::manualHolder(setup).value(QStringLiteral("manual_code")).toArray());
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
  // `cam_setup_work`'s refusal: OK says why) or give no work (its error:
  // the panel's warning, below).
  def.acceptPreview = [this](const QJsonObject& fields) {
    previewCamSetupWorkZero(fields);
    return QString();
  };
  // Why the setup as typed cannot be machined (a bar shorter or thinner
  // than the part, no spindle axis, mitcad#2837): the words its red
  // Browser row's tooltip gives after OK, said while it can still be
  // fixed. OK stays enabled: a setup may be kept and fixed later.
  def.acceptWarning = [this] {
    return m_camPanelSetupProblem.isEmpty()
               ? QString()
               : tr("This setup cannot be machined yet: %1").arg(modelMessage(userText(m_camPanelSetupProblem)));
  };
  // Closed (OK, Cancel): the edited setup's own work zero again, as the
  // design now has it.
  def.ended = [this](bool) {
    m_camPanelOpen = false;
    m_camPanelSetup = 0;
    m_camPanelWorkZero.reset();
    m_camPanelSetupProblem.clear();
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
  // A setup kept that cannot be machined says why in the band, where
  // Generate's failures show, and not only in its red Browser row's
  // tooltip (mitcad#2837); after the panel's "Done.".
  const QString problem = str(m_snapshot.camSetup(id).value(QStringLiteral("work")).toObject(), "error");
  if (!problem.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM setup problem: %1: %2").arg(name, problem);
    m_commandEndWarning = tr("%1 cannot be machined yet: %2").arg(name, modelMessage(userText(problem)));
  }
  return true;
}

// ---------------------------------------------------------------------------
// The operations' panels

CommandDef MainWindow::camOperationCommand(const QString& type) {
  const bool drill = type == QStringLiteral("drill");
  const bool contour = type == QStringLiteral("contour");
  const bool chamfer = type == QStringLiteral("chamfer_2d");
  const bool pocket = type == QStringLiteral("pocket");
  const bool facing = type == QStringLiteral("facing");
  const bool clearing = clears(type);
  const bool surface = machinesSurfaces(type);
  const bool roughing = type == QStringLiteral("roughing_3d");
  const bool raster = type == QStringLiteral("raster_finish");
  CommandDef def;
  def.id = commandOf(type);
  def.name = operationName(type);
  // 3D Milling's button (mitcad#4842): whole in English, the name's short
  // form where it is longer than the room under an icon.
  if (roughing) {
    def.shortLabel = QCoreApplication::translate("RibbonLabel", "3D Roughing");
  }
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
  } else if (chamfer) {
    def.keywords << QStringLiteral("chamfer") << QStringLiteral("bevel") << QStringLiteral("deburr")
                 << QStringLiteral("edge") << QStringLiteral("v-bit");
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
  } else if (chamfer) {
    picks = picks | SelectKind::Edge | SelectKind::SketchCurve;
    pickLabel = tr("Edges");
    pickTip = tr("Top edges of walls, or faces and sketch profiles whose outlines are chamfered");
  } else if (type == QStringLiteral("pocket") || type == QStringLiteral("adaptive")) {
    // Pocket Selection: also chains of edges or sketch curves; an
    // open chain is an open pocket (with Stock Contours).
    picks = picks | SelectKind::Edge | SelectKind::SketchCurve;
    pickTip = tr("Planar faces, sketch profiles, or chains of edges or sketch curves round the areas cleared");
  } else if (drill) {
    picks = SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point | SelectKind::Face | SelectKind::Edge;
    pickLabel = tr("Holes");
    pickTip = tr("Points, vertices, round edges or holes' faces");
    // None with a Diameter Range (H1b): the panel says what to pick
    // otherwise.
    least = 0;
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
  // Rest Machining's Bigger Tool is checked again after it (mitcad#2822).
  const auto recheckTool = [type](CommandState& state, const CommandContext&) {
    if (!chosenToolFits(state, type)) {
      state.setChoice(QStringLiteral("tool"), defaultTool(camData(state), state.choice(QStringLiteral("setup")).toInt(),
                                                          type, state.choice(QStringLiteral("side"))));
    }
    if (type == QStringLiteral("rest")) {
      recheckBiggerTool(state);
    }
  };
  // The ramp down the contour (mitcad#3017) hides the entry's values.
  const auto entryIs = [](const char* kind) {
    return [kind](const CommandState& state) {
      return !state.checked(QStringLiteral("contour_ramp")) && state.choice(QStringLiteral("entry")) == QLatin1String(kind);
    };
  };
  // The empty fields show what the toolpath takes for them, with where it
  // comes from as their tooltip (cam_operation_auto, mitcad#2813); plain
  // Auto while it cannot be worked out.
  const auto autoCache = std::make_shared<CamAutoValues>();
  // A Contour's arrows (mitcad#3018), asked again when the model changes.
  const auto arrowCache = std::make_shared<CamContourArrows>();
  const auto worked = [autoCache, type](const char* key, ValueKind kind = ValueKind::Length) {
    return [autoCache, type, key, kind](const CommandState& state, const CommandContext& context) {
      const QJsonObject values = camAutoValues(*autoCache, state, context, type);
      return camAutoText(values.value(QLatin1String(key)).toObject(), kind, context);
    };
  };
  const auto source = [autoCache, type](const char* key) {
    return [autoCache, type, key](const CommandState& state, const CommandContext& context) {
      if (!state.text(QLatin1String(key)).trimmed().isEmpty()) {
        return QString();
      }
      const QJsonObject values = camAutoValues(*autoCache, state, context, type);
      return camAutoSource(values.value(QLatin1String(key)).toObject(), context);
    };
  };

  def.inputs = {
      choiceInput(QStringLiteral("setup"), tr("Setup"), {}, QString()).withoutMakeDefault()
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
                            // The labels in the interface language: the
                            // panel shows a list made here as it is
                            // (mitcad#3938).
                            Choices choices{
                                {QStringLiteral("face"), QCoreApplication::translate("Choice", "On the Face")},
                                {QStringLiteral("diameter"), QCoreApplication::translate("Choice", "On the Diameter")}};
                            if (setupHasY(state)) {
                              choices.append(qMakePair(QStringLiteral("plane"),
                                                       QCoreApplication::translate("Choice", "On a Plane")));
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
    def.inputs.append(checkInput(QStringLiteral("sub_spindle"), tr("On the Sub-Spindle"))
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
  if (contour || chamfer) {
    // A click on a sketch text in Outlines: what to pick instead
    // (mitcad#2588), on the face, the diameter or a plane alike.
    geometry.withRefusedHint([](const SelectionItem& item, const CommandState&) {
      return isSketchText(item) ? sketchTextRefusal() : QString();
    });
    // Flipped Outlines stay on their outlines when the picks change
    // (mitcad#3018).
    geometry.withOnChange([type](CommandState& state, const CommandContext& context) {
      carryFlippedOutlines(state, context, type);
    });
  }
  def.inputs.append(geometry);
  if (drill) {
    // Hole Selection (H1b): more holes of the setup's bodies by a rule,
    // with a line under it saying what it finds (cam_holes).
    const auto holeCount = std::make_shared<CamHoleCount>();
    // A mill's setup only: a lathe drills the points picked.
    const auto byRule = [](const CommandState& state) {
      return !setupOnLathe(state) && state.choice(QStringLiteral("hole_mode")) != QStringLiteral("picked");
    };
    InputDef holeMode =
        choiceInput(QStringLiteral("hole_mode"), tr("Selection Mode"),
                    {{QStringLiteral("picked"), QStringLiteral("Selected Holes")},
                     {QStringLiteral("same_diameter"), QStringLiteral("Same Diameter")},
                     {QStringLiteral("diameter_range"), QStringLiteral("Diameter Range")}},
                    QStringLiteral("picked"))
            .withVisible([](const CommandState& state) { return !setupOnLathe(state); })
            .withTooltip(tr("Selected Holes: the picks; Same Diameter: as wide as a picked hole; Diameter Range: "
                            "Min to Max"))
            .withRowNote([holeCount, type](const CommandState& state, const CommandContext& context) {
              return camHoleCount(*holeCount, state, context, type);
            });
    // Read from the model while it is idle, as the Auto values are.
    holeMode.autoFromModel = true;
    def.inputs.append(holeMode);
    const auto inRange = [](const CommandState& state) {
      return !setupOnLathe(state) && state.choice(QStringLiteral("hole_mode")) == QStringLiteral("diameter_range");
    };
    def.inputs.append(valueInput(QStringLiteral("hole_min"), tr("Minimum Diameter"), ValueKind::Length, QString())
                          .withVisible(inRange)
                          .withTooltip(tr("The smallest hole taken (its narrowest step); empty: no smallest")));
    def.inputs.append(valueInput(QStringLiteral("hole_max"), tr("Maximum Diameter"), ValueKind::Length, QString())
                          .withVisible(inRange)
                          .withTooltip(tr("The largest hole taken (its narrowest step); empty: no largest")));
    def.inputs.append(checkInput(QStringLiteral("hole_same_depth"), tr("Only Same Hole Depth"))
                          .withVisible(byRule)
                          .withTooltip(tr("Only holes as deep as a picked one")));
    def.inputs.append(checkInput(QStringLiteral("hole_same_top"), tr("Only Same Z Top Height"))
                          .withVisible(byRule)
                          .withTooltip(tr("Only holes whose top is level with a picked one's")));
    def.inputs.append(checkInput(QStringLiteral("hole_partial"), tr("Include Partial Holes"))
                          .withVisible(byRule)
                          .withTooltip(tr("Also holes cut open at an edge (not a whole circle)")));
  }
  if (type == QStringLiteral("pocket") || type == QStringLiteral("adaptive")) {
    // Stock Contours: the picked area's outer outline open, the
    // ground round its islands cleared out to the stock from outside it.
    def.inputs.append(checkInput(QStringLiteral("stock_contours"), tr("Stock Contours"))
                          .withTooltip(tr("Clears the area out to the stock round bosses and into open pockets, from "
                                          "outside the stock")));
    def.inputs.append(choiceInput(QStringLiteral("extension_method"), tr("Extension Method"),
                                  {{QStringLiteral("tangent"), QStringLiteral("Tangent")},
                                   {QStringLiteral("closest_boundary"), QStringLiteral("Closest boundary")},
                                   {QStringLiteral("parallel"), QStringLiteral("Parallel")}},
                                  QStringLiteral("tangent"))
                          .withTooltip(tr("How an open side runs out past the stock: along the walls, to the nearest side, "
                                          "or square to it"))
                          .withVisible([](const CommandState& state) {
                            return state.checked(QStringLiteral("stock_contours"));
                          }));
    def.inputs.append(valueInput(QStringLiteral("stock_offset"), tr("Stock Offset"), ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("How much farther outside the stock the tool comes down and the cuts start"))
                          .withVisible([](const CommandState& state) {
                            return state.checked(QStringLiteral("stock_contours"));
                          }));
  }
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
  if (contour || chamfer) {
    // A 2D Chamfer is cut outside or inside its edges, never on them.
    QList<QPair<QString, QString>> sides{{QStringLiteral("outside"), QStringLiteral("Outside")},
                                         {QStringLiteral("inside"), QStringLiteral("Inside")}};
    if (contour) {
      sides.append({QStringLiteral("on"), QStringLiteral("On the Line")});
    }
    def.inputs.append(choiceInput(QStringLiteral("side"), tr("Side"), sides, QStringLiteral("outside"))
                          .withOnChange(recheckTool)
                          .withTooltip(tr("Which side of the outline the tool runs on")));
    // An arrow halfway along each closed outline in the view, pointing to
    // the side the tool runs on; a click turns it over, so that one Contour
    // cuts some outlines on one side and some on the other (mitcad#3018).
    InputDef flipped =
        textInput(QStringLiteral("flipped_outlines"), tr("Flipped Outlines"), QString())
            .withTooltip(tr("The outlines cut on the other side, by number: click their arrows in the view"))
            .withVisible([](const CommandState& state) {
              return state.choice(QStringLiteral("side")) != QStringLiteral("on");
            })
            .withToggles([arrowCache, type](const CommandState& state, const CommandContext& context,
                                            const QJsonObject&) {
              std::vector<Manipulator> arrows;
              for (const QJsonValue& value : camContourArrows(*arrowCache, state, context, type)) {
                const QJsonObject outline = value.toObject();
                const QJsonArray at = outline.value(QStringLiteral("at")).toArray();
                const QJsonArray toward = outline.value(QStringLiteral("toward")).toArray();
                if (at.size() != 3 || toward.size() != 3) {
                  continue; // no arrow: an open outline whose part side cannot be told
                }
                const double x = toward[0].toDouble();
                const double y = toward[1].toDouble();
                const double z = toward[2].toDouble();
                if (std::sqrt(x * x + y * y + z * z) < 1e-9) {
                  continue;
                }
                Manipulator arrow;
                arrow.kind = Manipulator::Kind::Toggle;
                arrow.pointing = true;
                arrow.origin = gp_Pnt(at[0].toDouble(), at[1].toDouble(), at[2].toDouble());
                arrow.direction = gp_Dir(x, y, z);
                arrow.element = outline.value(QStringLiteral("number")).toInt();
                arrow.on = outline.value(QStringLiteral("flipped")).toBool();
                arrows.push_back(arrow);
              }
              return arrows;
            });
    flipped.togglesUnpreviewed = true; // the panel shows no feature preview
    def.inputs.append(flipped);
  }
  // The tools the operation's generator takes (mitcad#2590); Drill any.
  InputDef toolInput = choiceInput(QStringLiteral("tool"), tr("Tool"), {}, QString()).withoutMakeDefault()
                           .withChoices([type](const CommandState& state) { return operationToolChoices(state, type); })
                           .withTooltip(drill ? tr("A tool of the setup's machine")
                                              : tr("A tool of the setup's machine that this operation cuts with"));
  // From Tool Library… (ML3): a standard library's tool picked, added to
  // the setup's machine (and its crib) and chosen; cancelled, the tool
  // before stays. Rest: another Tool, the Bigger Tool checked again
  // (mitcad#2822).
  toolInput.withOnChange([this, type](CommandState& state, const CommandContext&) {
    const QString chosen = state.choice(QStringLiteral("tool"));
    if (chosen == kFromToolLibrary) {
      state.setChoice(QStringLiteral("tool"), state.text(QStringLiteral("tool_kept")));
      const QString machine = str(setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()), "machine");
      const int added = machine.isEmpty() ? 0 : pickCamLibraryTool(machine, type, state.choice(QStringLiteral("side")));
      state.setObject(QStringLiteral("cam"), camPanelData());
      if (added > 0) {
        state.setChoice(QStringLiteral("tool"), QString::number(added));
      }
    }
    state.setText(QStringLiteral("tool_kept"), state.choice(QStringLiteral("tool")));
    if (type == QStringLiteral("rest")) {
      recheckBiggerTool(state);
    }
  });
  def.inputs.append(toolInput);
  // The setup's tools larger than the Tool, none chosen at first: the
  // panel asks for one and OK waits (mitcad#2822, GitHub mitcad/Mitcad#881).
  if (type == QStringLiteral("rest")) {
    // What the rest machining works from (mitcad#2821): the material the
    // earlier operations of the setup left (a new one's default), or one
    // chosen operation's, as the stock simulation cuts it; or a bigger
    // tool assumed to have cleared all it could reach (saved ones without
    // a source).
    const auto sourceIs = [](const char* source) {
      return [source](const CommandState& state) {
        return state.choice(QStringLiteral("rest_source")) == QLatin1String(source);
      };
    };
    // A chosen operation's areas are the rest's to start with, when it
    // has none picked yet.
    const auto takeAreas = [](CommandState& state, const CommandContext& context) {
      if (state.choice(QStringLiteral("rest_source")) != QStringLiteral("operation")) {
        return;
      }
      if (state.choice(QStringLiteral("rest_operation")).isEmpty()) {
        const Choices earlier = restOperationChoices(state);
        if (!earlier.isEmpty()) {
          state.setChoice(QStringLiteral("rest_operation"), earlier.last().first);
        }
      }
      if (!state.items(QStringLiteral("geometry")).isEmpty()) {
        return;
      }
      const int followed = state.choice(QStringLiteral("rest_operation")).toInt();
      const QJsonObject setup = setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
      for (const QJsonValue& value : setup.value(QStringLiteral("operations")).toArray()) {
        if (idOf(value.toObject()) == followed) {
          state.setItems(QStringLiteral("geometry"),
                         camItems(value.toObject().value(QStringLiteral("inputs")).toArray(), context));
        }
      }
    };
    def.inputs.append(choiceInput(QStringLiteral("rest_source"), tr("Rest From"),
                                  {{QStringLiteral("previous_operations"), QStringLiteral("Previous Operations")},
                                   {QStringLiteral("operation"), QStringLiteral("Chosen Operation")},
                                   {QStringLiteral("bigger_tool"), QStringLiteral("Bigger Tool")}},
                                  QStringLiteral("previous_operations"))
                          .withOnChange(takeAreas)
                          .withTooltip(tr("What left the material to clean up")));
    def.inputs.append(choiceInput(QStringLiteral("rest_operation"), tr("Operation"), {}, QString())
                          .withChoices([](const CommandState& state) { return restOperationChoices(state); })
                          .withOnChange(takeAreas)
                          .withVisible(sourceIs("operation"))
                          .withTooltip(tr("The earlier operation of the setup whose cut is cleaned up")));
    def.inputs.append(choiceInput(QStringLiteral("from_tool"), tr("Bigger Tool"), {}, QString())
                          .withChoices([](const CommandState& state) { return biggerToolChoices(state); })
                          .withVisible(sourceIs("bigger_tool"))
                          .withTooltip(tr("The larger tool that cleared the area before this one")));
  }
  if (roughing) {
    def.inputs.append(checkInput(QStringLiteral("adaptive"), tr("Adaptive Clearing"))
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
  // A 2D Chamfer's size (in place of the depths: it goes as deep as its
  // width asks, at each edge's own height).
  if (chamfer) {
    def.inputs.append(valueInput(QStringLiteral("chamfer_width"), tr("Chamfer Width"), ValueKind::Length, QString())
                          .withHeading(tr("Chamfer"))
                          .withAutoFromModel(worked("chamfer_width"))
                          .withAutoSource(source("chamfer_width"))
                          .withTooltip(tr("How wide the chamfer is across, from the edge")));
    def.inputs.append(valueInput(QStringLiteral("chamfer_tip_offset"), tr("Chamfer Tip Offset"), ValueKind::Length,
                                 QString())
                          .withAutoFromModel(worked("chamfer_tip_offset"))
                          .withAutoSource(source("chamfer_tip_offset"))
                          .withTooltip(tr("How far the tool's tip goes below the chamfer")));
    def.inputs.append(valueInput(QStringLiteral("chamfer_clearance"), tr("Chamfer Clearance"), ValueKind::Length,
                                 QString())
                          .withAutoFromModel(worked("chamfer_clearance"))
                          .withAutoSource(source("chamfer_clearance"))
                          .withTooltip(tr("How far the tool keeps from the part beside the chamfer")));
  }
  if (!chamfer) {
  def.inputs.append(valueInput(QStringLiteral("top"), tr("Top"), ValueKind::Length, QString())
                        .withHeading(tr("Depths"))
                        .withAutoFromModel(worked("top"))
                        .withAutoSource(source("top"))
                        .withTooltip(tr("Where the cut starts, in the work's Z (a diameter on the diameter); empty: the stock's top")));
  QString bottomTip = tr("Cut depth in work Z or on the live-tool diameter, with Auto from the picks");
  if (contour) {
    bottomTip = tr("On a mill, Auto uses the picked floor or the stock bottom for an outside cutout");
  } else if (drill) {
    bottomTip = tr("On a mill, Auto needs a blind hole with a clear depth");
  }
  def.inputs.append(valueInput(QStringLiteral("bottom"), tr("Bottom"), ValueKind::Length, QString())
                        // A saved Contour or Drill that keeps the stock's
                        // bottom shows it, as Generate cuts it; its picks'
                        // once Use Picks to Resolve Bottom is on.
                        .withAutoFromModel(worked("bottom"))
                        .withAutoSource(source("bottom"))
                        .withTooltip(bottomTip));
  if (contour || drill) {
    def.inputs.append(checkInput(QStringLiteral("auto_bottom_from_selection"), tr("Use Picks to Resolve Bottom"))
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
                          .withAutoFromModel(worked("step_down"))
                          .withAutoSource(source("step_down"))
                          .withTooltip(stepTip));
  }
  } // !chamfer
  // A Contour's or a Pocket's bottom depths cut finer (Finishing
  // Stepdowns), beside the Step Down.
  if (contour || pocket) {
    def.inputs.append(valueInput(QStringLiteral("finishing_stepdowns"), tr("Finishing Stepdowns"), ValueKind::Unitless, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext&) { return QStringLiteral("0"); })
                          .withTooltip(tr("How many depths at the bottom are cut at the Finishing Stepdown; empty: none")));
    def.inputs.append(valueInput(QStringLiteral("finishing_stepdown"), tr("Finishing Stepdown"), ValueKind::Length, QStringLiteral("0.5 mm"))
                          .withTooltip(tr("How deep each of the bottom finishing depths is"))
                          .withVisible([](const CommandState& state) {
                            return state.text(QStringLiteral("finishing_stepdowns")).trimmed().toDouble() > 0;
                          }));
  }
  def.inputs.append(valueInput(QStringLiteral("clearance"), tr("Clearance Height"), ValueKind::Length, QString())
                        .withHeading(tr("Heights"))
                        .withAutoFromModel(worked("clearance"))
                        .withAutoSource(source("clearance"))
                        .withTooltip(tr("Where the tool travels between cuts; empty: the setup's safe height")));
  def.inputs.append(valueInput(QStringLiteral("retract"), tr("Retract Height"), ValueKind::Length, QString())
                        .withAutoFromModel(worked("retract"))
                        .withAutoSource(source("retract"))
                        .withTooltip(tr("Where the tool lifts between cuts (rapids end here without a Feed Height); "
                                        "empty: just above the top")));
  // Feed Height (LK4a): rapid down to here, then feed; Drill keeps its
  // own (its retract is the cycle's R plane).
  if (!drill) {
    def.inputs.append(valueInput(QStringLiteral("feed_height"), tr("Feed Height"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("feed_height"))
                          .withAutoSource(source("feed_height"))
                          .withTooltip(tr("Rapids end here, then the tool feeds; between the top and the Retract Height; "
                                          "empty: Retract Height")));
  }
  // The speeds and feeds calculator: the stock material it works out for
  // (the setup's when none is chosen) and Calculate…, which fills in the
  // speeds below and the stepover and step down.
  def.inputs.append(choiceInput(QStringLiteral("calc_material"), tr("Stock Material"), {}, QString())
                        .withHeading(tr("Feeds and speeds"))
                        .withChoices([](const CommandState& state) {
                          const QString setupMaterial =
                              str(setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()), "stock_material");
                          Choices choices{qMakePair(QString(), setupMaterial.isEmpty()
                                                                   ? MainWindow::tr("The setup's (not given)")
                                                                   : MainWindow::tr("The setup's (%1)").arg(
                                                                         camStockMaterialLabel(setupMaterial)))};
                          for (const auto& [word, label] : camStockMaterials()) {
                            choices.append(qMakePair(word, label));
                          }
                          return choices;
                        })
                        .withTooltip(tr("The work material Calculate… works the speeds out for"))
                        .withButtonEdit(tr("Calculate…"),
                                        tr("Fills in speeds and feeds, stepover and step down: conservative starting "
                                           "values for this cut"),
                                        [type](CommandState& state, const CommandContext& context) {
                                          calculateOperationSpeeds(state, context, type);
                                        }));
  def.inputs.append(noteInput(
      QStringLiteral("calc_note"),
      [](const CommandState& state) {
        InputNote note;
        const QJsonObject calculated = state.object(QStringLiteral("calculated"));
        if (calculated.value(QStringLiteral("warning")).toBool()) {
          note.notice = calculated.value(QStringLiteral("text")).toString();
          note.noticeLevel = NoticeLevel::Warning;
        } else {
          note.text = calculated.value(QStringLiteral("text")).toString();
        }
        return note;
      },
      [](int, const CommandState&, const CommandContext&) {}));
  def.inputs.append(valueInput(QStringLiteral("spindle_rpm"), tr("Spindle Speed (rpm)"), ValueKind::Unitless, QString())
                        .withAutoFromModel(worked("spindle_rpm", ValueKind::Unitless))
                        .withAutoSource(source("spindle_rpm"))
                        .withTooltip(tr("Revolutions per minute; empty: the tool's")));
  def.inputs.append(valueInput(QStringLiteral("feed"), tr("Feed per Minute"), ValueKind::Length, QString())
                        .withAutoFromModel(worked("feed"))
                        .withAutoSource(source("feed"))
                        .withTooltip(tr("A length per minute: 1200 mm or 40 in; empty: the tool's")));
  def.inputs.append(valueInput(QStringLiteral("plunge_feed"), tr("Plunge Feed per Minute"), ValueKind::Length, QString())
                        .withAutoFromModel(worked("plunge_feed"))
                        .withAutoSource(source("plunge_feed"))
                        .withTooltip(tr("A length per minute for going down; empty: the tool's")));
  // Adaptive Clearing spaces its cuts by the tool's engagement and Rest
  // Machining follows the walls: neither has a stepover (mitcad#2824).
  if (facing || type == QStringLiteral("pocket") || roughing || raster) {
    def.inputs.append(valueInput(QStringLiteral("stepover"), tr("Stepover"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("stepover"))
                          .withAutoSource(source("stepover"))
                          .withTooltip(tr("The distance between rows or loops; empty: a share of the diameter")));
  }
  if (type == QStringLiteral("adaptive")) {
    // Optimal Load, the width of cut, or the angle itself: one or
    // the other (the model refuses both).
    def.inputs.append(
        valueInput(QStringLiteral("optimal_load"), tr("Optimal Load"), ValueKind::Length, QString())
            .withAutoFromModel([](const CommandState&, const CommandContext&) {
              return MainWindow::tr("from Maximum Engagement");
            })
            .withTooltip(tr("The width of a straight cut the tool's load is kept to, in place of Maximum Engagement")));
    // Empty: "Auto (45°)", the model's default, shown in this application
    // panel as the model-read Auto values are.
    def.inputs.append(valueInput(QStringLiteral("max_engagement"), tr("Maximum Engagement"), ValueKind::Angle, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext&) {
                            return MainWindow::tr("45°");
                          })
                          .withTooltip(tr("The largest arc of the tool's edge in the material; empty: 45°")));
    // Minimum Cutting Radius; empty: fully into the corners.
    def.inputs.append(
        valueInput(QStringLiteral("min_cutting_radius"), tr("Minimum Cutting Radius"), ValueKind::Length, QString())
            .withAutoFromModel([](const CommandState&, const CommandContext& context) {
              return cmd::lengthText(0.0, context);
            })
            .withTooltip(tr("The tightest turn of the tool in an inside corner; the corner is left for Rest Machining")));
    // New operations are smooth; one opened from an older design shows
    // Straight line, what it cuts.
    def.inputs.append(choiceInput(QStringLiteral("transition_type"), tr("Transition Type"),
                                  {{QStringLiteral("smooth"), QStringLiteral("Smooth")},
                                   {QStringLiteral("straight_line"), QStringLiteral("Straight line")}},
                                  QStringLiteral("smooth"))
                          .withTooltip(tr("How the tool goes from one cut to the next where it stays down")));
    // No-Engagement Feedrate; empty: the cutting feed.
    def.inputs.append(
        valueInput(QStringLiteral("no_engagement_feed"), tr("No-Engagement Feedrate"), ValueKind::Length, QString())
            .withAutoFromModel([](const CommandState&, const CommandContext&) {
              return MainWindow::tr("cutting feed");
            })
            .withTooltip(tr("The feed of the moves between cuts that the simulation shows cut nothing")));
    // Lift Height; empty: stays at the floor.
    def.inputs.append(valueInput(QStringLiteral("lift_height"), tr("Lift Height"), ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("How far the tool lifts off the floor on the moves between cuts that cut "
                                          "nothing")));
  }
  if (contour || clearing || surface) {
    def.inputs.append(valueInput(QStringLiteral("stock_to_leave"),
                                 surface ? tr("Stock to Leave") : tr("Radial (wall) Stock to Leave"), ValueKind::Length,
                                 QString())
                          .withAutoFromModel(worked("stock_to_leave"))
                          .withTooltip(tr("Material left on the walls for a finishing pass")));
  }
  if (contour || clearing) {
    def.inputs.append(valueInput(QStringLiteral("axial_stock_to_leave"), tr("Axial (floor) Stock to Leave"),
                                 ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("Material left on the floor: the bottom is cut this much higher; empty: none")));
  }
  if (type == QStringLiteral("adaptive")) {
    // Adaptive Clearing's Direction also offers Both Ways (GitHub #1254),
    // saved as climb with the kind's both_ways.
    def.inputs.append(choiceInput(QStringLiteral("direction"), tr("Direction"),
                                  {{QStringLiteral("climb"), QStringLiteral("Climb")},
                                   {QStringLiteral("conventional"), QStringLiteral("Conventional")},
                                   {QStringLiteral("both_ways"), QStringLiteral("Both Ways")}},
                                  QStringLiteral("climb"))
                          .withTooltip(tr("Climb or conventional milling; Both Ways also cuts back where that saves "
                                          "travel")));
  } else if (!drill && !raster) {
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
    // A Contour's ramp down the contour (mitcad#3017) takes the entry's
    // place: first under the heading, the entry's inputs hidden (their
    // values kept) while it is on. Its empty fields show the step down and
    // the cutting feed, as typed or as worked out.
    const auto typedOrWorked = [worked](const char* key) {
      const auto fromModel = worked(key);
      return [key, fromModel](const CommandState& state, const CommandContext& context) {
        const QString typed = state.text(QLatin1String(key)).trimmed();
        return typed.isEmpty() ? fromModel(state, context) : typed;
      };
    };
    const auto rampOn = [](const CommandState& state) { return state.checked(QStringLiteral("contour_ramp")); };
    if (contour) {
      def.inputs.append(checkInput(QStringLiteral("contour_ramp"), tr("Ramp Down the Contour"))
                            .withHeading(tr("Entry"))
                            .withTooltip(tr("Goes down all the way along each outline, then once round level at the bottom")));
      def.inputs.append(valueInput(QStringLiteral("contour_ramp_angle"), tr("Ramping Angle"), ValueKind::Angle,
                                   QStringLiteral("2 deg"))
                            .withTooltip(tr("How steeply the tool goes down along the outline"))
                            .withVisible(rampOn));
      def.inputs.append(valueInput(QStringLiteral("contour_ramp_stepdown"), tr("Maximum Ramp Stepdown"),
                                   ValueKind::Length, QString())
                            .withAutoFromModel(typedOrWorked("step_down"))
                            .withTooltip(tr("The most it goes down in one lap; empty: the Step Down"))
                            .withVisible(rampOn));
      def.inputs.append(valueInput(QStringLiteral("contour_ramp_feed"), tr("Ramp Feedrate"), ValueKind::Length,
                                   QString())
                            .withAutoFromModel(typedOrWorked("feed"))
                            .withTooltip(tr("The feed of the laps going down; empty: the cutting feed"))
                            .withVisible(rampOn));
    }
    // The Ramp section of Pocket, Adaptive Clearing and 3D Roughing
    // (GitHub #1254): Ramp Type with Zig-Zag (the kind `ramp`), Ramping
    // Angle and Helical Ramp Diameter. The Contour (its heading Entry
    // above) and Rest Machining keep Entry, Ramp, Ramp Angle, Helix Radius
    // and Helix Angle.
    const bool ramps = rampSection(type);
    def.inputs.append(choiceInput(QStringLiteral("entry"), ramps ? tr("Ramp Type") : tr("Entry"),
                                  {{QStringLiteral("plunge"), QStringLiteral("Plunge")},
                                   {QStringLiteral("ramp"), ramps ? QStringLiteral("Zig-Zag") : QStringLiteral("Ramp")},
                                   {QStringLiteral("helix"), QStringLiteral("Helix")}},
                                  QStringLiteral("plunge"))
                          .withHeading(contour ? QString() : ramps ? tr("Ramp") : tr("Entry"))
                          .withTooltip(tr("How the tool goes down into the material"))
                          .withVisible([rampOn](const CommandState& state) { return !rampOn(state); }));
    def.inputs.append(valueInput(QStringLiteral("ramp_angle"), ramps ? tr("Ramping Angle") : tr("Ramp Angle"),
                                 ValueKind::Angle, QStringLiteral("3 deg"))
                          .withVisible(entryIs("ramp")));
    if (ramps) {
      def.inputs.append(
          valueInput(QStringLiteral("helix_diameter"), tr("Helical Ramp Diameter"), ValueKind::Length, QString())
              .withAutoFromModel(worked("helix_diameter"))
              .withAutoSource(source("helix_diameter"))
              .withTooltip(tr("The diameter of the circle the tool's center follows; empty: half the tool's "
                              "diameter"))
              .withVisible(entryIs("helix")));
    } else {
      def.inputs.append(valueInput(QStringLiteral("helix_radius"), tr("Helix Radius"), ValueKind::Length, QString())
                            .withAutoFromModel(worked("helix_radius"))
                            .withAutoSource(source("helix_radius"))
                            .withTooltip(tr("Empty: a quarter of the tool's diameter"))
                            .withVisible(entryIs("helix")));
    }
    def.inputs.append(valueInput(QStringLiteral("helix_angle"), ramps ? tr("Ramping Angle") : tr("Helix Angle"),
                                 ValueKind::Angle, QStringLiteral("3 deg"))
                          .withVisible(entryIs("helix")));
    if (type == QStringLiteral("adaptive")) {
      // Minimum Ramp Diameter; empty: the helix shrinks to fit.
      def.inputs.append(
          valueInput(QStringLiteral("min_ramp_diameter"), tr("Minimum Ramp Diameter"), ValueKind::Length, QString())
              .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("None"); })
              .withTooltip(tr("The smallest helix allowed; an area too tight for it is refused, never plunged"))
              .withVisible(entryIs("helix")));
      // Maximum Ramp Stepdown; empty: the ramping angle alone.
      def.inputs.append(
          valueInput(QStringLiteral("max_ramp_stepdown"), tr("Maximum Ramp Stepdown"), ValueKind::Length, QString())
              .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("None"); })
              .withTooltip(tr("The most the helix goes down in one turn; a wide helix turns at a shallower angle"))
              .withVisible(entryIs("helix")));
      // Ramp Clearance Height; empty: the ramp starts at the top.
      const auto rampsDown = [](const CommandState& state) {
        const QString entry = state.choice(QStringLiteral("entry"));
        return entry == QLatin1String("helix") || entry == QLatin1String("ramp");
      };
      def.inputs.append(
          valueInput(QStringLiteral("ramp_clearance"), tr("Ramp Clearance Height"), ValueKind::Length, QString())
              .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                return cmd::lengthText(0.0, context);
              })
              .withTooltip(tr("How far above each level's top the ramp starts, at most at the Retract Height"))
              .withVisible(rampsDown));
    }
  }
  const auto checked = [](const char* id) {
    return [id](const CommandState& state) { return state.checked(QLatin1String(id)); };
  };
  if (contour || chamfer) {
    // (A 2D Chamfer has no entry: its leads start their own heading.)
    def.inputs.append(checkInput(QStringLiteral("lead"), tr("Lead In and Out"))
                          .withHeading(chamfer ? tr("Leads") : QString())
                          .withTooltip(tr("Moves into and out of the wall from the waste side, so the tool "
                                          "leaves no mark where it starts")));
    // The lead kinds (LK5a): Arc (an arc after a straight line square to
    // the wall), Perpendicular (a line square to it), Straight (a line in
    // line with it).
    const QList<std::pair<QString, QString>> leadKinds{{QStringLiteral("arc"), QStringLiteral("Arc")},
                                                       {QStringLiteral("perpendicular"), QStringLiteral("Perpendicular")},
                                                       {QStringLiteral("straight"), QStringLiteral("Straight")}};
    const auto leadIs = [](const char* id, bool arc) {
      return [id, arc](const CommandState& state) {
        return state.checked(QStringLiteral("lead")) &&
               (state.choice(QLatin1String(id)) == QLatin1String("arc")) == arc;
      };
    };
    const auto ownOut = [](const CommandState& state) {
      return state.checked(QStringLiteral("lead")) && !state.checked(QStringLiteral("lead_out_same"));
    };
    def.inputs.append(choiceInput(QStringLiteral("lead_kind"), tr("Lead-In"), leadKinds, QStringLiteral("arc"))
                          .withTooltip(tr("Arc: an arc into the wall. Perpendicular: a line square to it. Straight: "
                                          "a line along it"))
                          .withVisible(checked("lead")));
    def.inputs.append(valueInput(QStringLiteral("lead_radius"), tr("Lead Radius"), ValueKind::Length, QStringLiteral("2 mm"))
                          .withVisible(leadIs("lead_kind", true)));
    def.inputs.append(valueInput(QStringLiteral("lead_linear"), tr("Linear Lead-In Distance"), ValueKind::Length,
                                 QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("none"); })
                          .withTooltip(tr("The lead's straight line: before the arc, or all of a Perpendicular or "
                                          "Straight lead"))
                          .withVisible(checked("lead")));
    def.inputs.append(checkInput(QStringLiteral("lead_out_same"), tr("Same as Lead-In"), true)
                          .withTooltip(tr("The lead out mirrors the lead in; untick to give it its own kind and "
                                          "size"))
                          .withVisible(checked("lead")));
    def.inputs.append(choiceInput(QStringLiteral("lead_out_kind"), tr("Lead-Out"), leadKinds, QStringLiteral("arc"))
                          .withVisible(ownOut));
    def.inputs.append(valueInput(QStringLiteral("lead_out_radius"), tr("Lead-Out Radius"), ValueKind::Length,
                                 QStringLiteral("2 mm"))
                          .withVisible([ownOut](const CommandState& state) {
                            return ownOut(state) && state.choice(QStringLiteral("lead_out_kind")) == QLatin1String("arc");
                          }));
    def.inputs.append(valueInput(QStringLiteral("lead_out_linear"), tr("Linear Lead-Out Distance"), ValueKind::Length,
                                 QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("none"); })
                          .withVisible(ownOut));
    // Entry Positions (LK5a): where each closed outline's cut starts.
    def.inputs.append(selectionInput(QStringLiteral("entry_positions"), tr("Entry Positions"),
                                     SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point | SelectKind::Edge,
                                     0, 0)
                          .withTooltip(tr("Each closed outline's cut starts nearest a point picked; one by an open "
                                          "outline is not used"))
                          .withVisible([](const CommandState& state) {
                            return state.choice(QStringLiteral("side")) != QStringLiteral("on");
                          }));
    def.inputs.append(valueInput(QStringLiteral("tangential_extension"), tr("Tangential Extension"), ValueKind::Length,
                                 QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("None"); })
                          .withTooltip(tr("How far the tool runs on past each end of an open outline, "
                                          "to start and end clear of the part"))
                          .withVisible([](const CommandState& state) {
                            return state.choice(QStringLiteral("side")) != QStringLiteral("on");
                          }));
  }
  if (contour) {
    def.inputs.append(checkInput(QStringLiteral("tabs"), tr("Holding Tabs"))
                          .withHeading(tr("Tabs"))
                          .withTooltip(tr("Leaves bridges that hold the part in the stock")));
    def.inputs.append(valueInput(QStringLiteral("tab_count"), tr("Tab Count"), ValueKind::Unitless, QStringLiteral("4"))
                          .withVisible(checked("tabs")));
    def.inputs.append(valueInput(QStringLiteral("tab_width"), tr("Tab Width"), ValueKind::Length, QStringLiteral("6 mm"))
                          .withVisible(checked("tabs")));
    def.inputs.append(valueInput(QStringLiteral("tab_height"), tr("Tab Height"), ValueKind::Length, QStringLiteral("2 mm"))
                          .withVisible(checked("tabs")));
  }
  if (contour || pocket) {
    const auto checked = [](const char* id) {
      return [id](const CommandState& state) { return state.checked(QLatin1String(id)); };
    };
    // A Contour's Multiple Finishing Passes count the passes in all; a
    // Pocket's come after its roughing.
    def.inputs.append(checkInput(QStringLiteral("finishing"), tr("Multiple Finishing Passes"))
                          .withHeading(tr("Passes"))
                          .withTooltip(contour ? tr("Steps in to the wall in several passes, the last at the wall")
                                               : tr("Cuts the walls in passes of their own after the roughing, the last at "
                                                    "the wall")));
    def.inputs.append(valueInput(QStringLiteral("finishing_count"), tr("Number of Finishing Passes"), ValueKind::Unitless,
                                 contour ? QStringLiteral("2") : QStringLiteral("1"))
                          .withTooltip(contour ? tr("The passes in all, the last at the wall")
                                               : tr("The finishing passes round the walls, the last at the wall"))
                          .withVisible(checked("finishing")));
    def.inputs.append(valueInput(QStringLiteral("finishing_stepover"), tr("Stepover"), ValueKind::Length, QStringLiteral("0.5 mm"))
                          .withTooltip(tr("The distance between the finishing passes"))
                          .withVisible(checked("finishing")));
    // Empty: the cutting feed, as typed or the tool's.
    const auto feedWorked = worked("feed");
    def.inputs.append(valueInput(QStringLiteral("finish_feedrate"), tr("Finish Feedrate"), ValueKind::Length, QString())
                          .withAutoFromModel([feedWorked](const CommandState& state, const CommandContext& context) {
                            const QString typed = state.text(QStringLiteral("feed")).trimmed();
                            return typed.isEmpty() ? feedWorked(state, context) : typed;
                          })
                          .withTooltip(tr("The last pass's feed per minute; empty: the cutting feed")));
    def.inputs.append(checkInput(QStringLiteral("repeat_finishing_pass"), tr("Repeat Finishing Pass"))
                          .withTooltip(tr("Runs the last pass round the wall twice (a spring pass)")));
    def.inputs.append(valueInput(QStringLiteral("finishing_overlap"), tr("Finishing Overlap"), ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("How far the last pass runs on past its start round the wall; empty: none")));
    if (contour) {
      def.inputs.append(checkInput(QStringLiteral("finish_only_at_final_depth"), tr("Finish Only at Final Depth"))
                            .withTooltip(tr("The last finishing pass once, at the bottom; the passes before it at every depth"))
                            .withVisible(checked("finishing")));
      def.inputs.append(checkInput(QStringLiteral("order_by_depth"), tr("Order by Depth"))
                            .withTooltip(tr("Every pass at one depth before the next depth; off: each pass down through all its depths"))
                            .withVisible(checked("finishing")));
    } else {
      def.inputs.append(checkInput(QStringLiteral("order_by_step"), tr("Order by Step"))
                            .withTooltip(tr("The roughing at every depth before the finishing passes; off: each depth "
                                            "finished before the next"))
                            .withVisible(checked("finishing")));
      def.inputs.append(checkInput(QStringLiteral("order_by_depth"), tr("Order by Depth"))
                            .withTooltip(tr("Several pockets cut level by level; off: each pocket to its bottom before the "
                                            "next")));
    }
  }
  if (drill) {
    // Cycle Type (H2a). An old design opens with the
    // cycle its Peck / Chip Break mean.
    const QList<QPair<QString, QString>> cycles{
        {QStringLiteral("auto"), QStringLiteral("Auto")},
        {QStringLiteral("drill"), QStringLiteral("Drilling - Rapid Out")},
        {QStringLiteral("spot"), QStringLiteral("Spot Drilling")},
        {QStringLiteral("dwell"), QStringLiteral("Counterboring - Dwell and Rapid Out")},
        {QStringLiteral("chip_break"), QStringLiteral("Chip Breaking - Partial Retract")},
        {QStringLiteral("peck"), QStringLiteral("Deep Drilling - Full Retract")}};
    const auto cycleIs = [](std::initializer_list<const char*> ids) {
      QStringList list;
      for (const char* id : ids) {
        list << QLatin1String(id);
      }
      return [list](const CommandState& state) { return list.contains(state.choice(QStringLiteral("drill_cycle"))); };
    };
    def.inputs.append(choiceInput(QStringLiteral("drill_cycle"), tr("Cycle Type"), cycles, QStringLiteral("drill"))
                          .withHeading(tr("Drilling"))
                          .withTooltip(tr("Auto: spot drill spots; others by depth: 1 x dia. in one go, 4 x chip breaking, "
                                          "deeper full retract")));
    def.inputs.append(valueInput(QStringLiteral("drill_dwell"), tr("Dwelling Period"), ValueKind::Unitless, QString())
                          .withVisible(cycleIs({"spot", "dwell"}))
                          .withTooltip(tr("Seconds at the bottom of each hole (G82); needed for Counterboring")));
    def.inputs.append(valueInput(QStringLiteral("peck_reduction"), tr("Pecking Depth Reduction"), ValueKind::Length,
                                 QString())
                          .withVisible(cycleIs({"auto", "peck", "chip_break"}))
                          .withTooltip(tr("Each peck after the first this much shorter; the pecks are then written "
                                          "as moves, not as a cycle")));
    def.inputs.append(valueInput(QStringLiteral("min_peck"), tr("Minimum Pecking Depth"), ValueKind::Length, QString())
                          .withVisible(cycleIs({"auto", "peck", "chip_break"}))
                          .withTooltip(tr("The reduced pecks never get shorter than this")));
    def.inputs.append(checkInput(QStringLiteral("tip_through"), tr("Drill Tip Through Bottom"))
                          .withTooltip(tr("Goes deeper by the drill's point length, so the full diameter comes "
                                          "through the bottom")));
    def.inputs.append(valueInput(QStringLiteral("break_through"), tr("Break-Through Depth"), ValueKind::Length,
                                 QString())
                          .withVisible(checked("tip_through"))
                          .withTooltip(tr("How much further below the bottom the full diameter goes")));
    def.inputs.append(checkInput(QStringLiteral("canned"), tr("Canned Cycle"))
                          .withTooltip(tr("Writes the controller's drilling cycle where its G-code has one")));
  }

  def.init = [this, type, autoCache, arrowCache](CommandState& state, const CommandContext&) {
    *autoCache = CamAutoValues();
    *arrowCache = CamContourArrows();
    state.setObject(QStringLiteral("cam"), camPanelData());
    rememberFlippedFor(state); // the picks made before the command
    const int setup = camDefaultSetup();
    state.setChoice(QStringLiteral("setup"), QString::number(setup));
    state.setChoice(QStringLiteral("tool"),
                    defaultTool(camData(state), setup, type, state.choice(QStringLiteral("side"))));
    state.setText(QStringLiteral("tool_kept"), state.choice(QStringLiteral("tool")));
    qInfo().noquote() << QStringLiteral("CAM operation panel %1: setup %2, tool %3")
                             .arg(type, str(setupOf(camData(state), setup), "name"), state.choice(QStringLiteral("tool")));
    // A live tool on a lathe with a C axis (mitcad#2067).
    if (setupMills(state)) {
      qInfo().noquote() << QStringLiteral("CAM operation panel %1: a live tool on the %2")
                               .arg(type, liveOnDiameter(state) ? QStringLiteral("diameter") : QStringLiteral("face"));
    }
  };
  def.modelChanged = [this, autoCache, arrowCache](CommandState& state, const CommandContext&) {
    // The tools' values, the setup's stock or the picks' geometry may have
    // changed: the Auto values and the arrows are asked again.
    *autoCache = CamAutoValues();
    *arrowCache = CamContourArrows();
    state.setObject(QStringLiteral("cam"), camPanelData());
  };
  def.load = [this, autoCache, arrowCache](const QJsonObject& op, CommandState& state, const CommandContext& context) {
    *autoCache = CamAutoValues();
    *arrowCache = CamContourArrows();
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
    // On the Sub-Spindle (mitcad#2375).
    state.setChecked(QStringLiteral("sub_spindle"), op.value(QStringLiteral("sub_spindle")).toBool());
    state.setText(QStringLiteral("name"), str(op, "name"));
    state.setItems(QStringLiteral("geometry"), camItems(op.value(QStringLiteral("inputs")).toArray(), context));
    // A Contour's flipped outlines, numbered for these picks (mitcad#3018).
    QStringList flippedTexts;
    for (const QJsonValue& number : op.value(QStringLiteral("flipped_outlines")).toArray()) {
      flippedTexts << QString::number(number.toInt());
    }
    state.setText(QStringLiteral("flipped_outlines"), flippedTexts.join(QStringLiteral(", ")));
    rememberFlippedFor(state);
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
    // Adaptive Clearing's maximum engagement (mitcad#2824).
    loadCamValue(state, QStringLiteral("max_engagement"), kind.value(QStringLiteral("max_engagement")), ValueKind::Angle,
                 context);
    loadCamValue(state, QStringLiteral("optimal_load"), kind.value(QStringLiteral("optimal_load")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("min_cutting_radius"), kind.value(QStringLiteral("min_cutting_radius")),
                 ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("no_engagement_feed"), kind.value(QStringLiteral("no_engagement_feed")),
                 ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("lift_height"), kind.value(QStringLiteral("lift_height")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("min_ramp_diameter"), kind.value(QStringLiteral("min_ramp_diameter")),
                 ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("max_ramp_stepdown"), kind.value(QStringLiteral("max_ramp_stepdown")),
                 ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("ramp_clearance"), kind.value(QStringLiteral("ramp_clearance")),
                 ValueKind::Length, context);
    state.setChoice(QStringLiteral("transition_type"), kind.value(QStringLiteral("transition_type")).toString() ==
                                                               QStringLiteral("smooth")
                                                           ? QStringLiteral("smooth")
                                                           : QStringLiteral("straight_line"));
    if (kind.contains(QStringLiteral("side"))) {
      state.setChoice(QStringLiteral("side"), str(kind, "side"));
    }
    // A 2D Chamfer's values.
    loadCamValue(state, QStringLiteral("chamfer_width"), kind.value(QStringLiteral("width")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("chamfer_tip_offset"), kind.value(QStringLiteral("tip_offset")),
                 ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("chamfer_clearance"), kind.value(QStringLiteral("clearance")),
                 ValueKind::Length, context);
    // Cycle Type (H2a): the saved one, else what Peck / Chip Break mean.
    {
      QString cycle = str(kind, "cycle");
      if (cycle.isEmpty()) {
        cycle = !kind.value(QStringLiteral("peck")).toBool()        ? QStringLiteral("drill")
                : kind.value(QStringLiteral("chip_break")).toBool() ? QStringLiteral("chip_break")
                                                                    : QStringLiteral("peck");
      }
      state.setChoice(QStringLiteral("drill_cycle"), cycle);
      loadCamValue(state, QStringLiteral("drill_dwell"), kind.value(QStringLiteral("dwell")), ValueKind::Unitless,
                   context);
      loadCamValue(state, QStringLiteral("peck_reduction"), kind.value(QStringLiteral("peck_reduction")),
                   ValueKind::Length, context);
      loadCamValue(state, QStringLiteral("min_peck"), kind.value(QStringLiteral("min_peck")), ValueKind::Length,
                   context);
      state.setChecked(QStringLiteral("tip_through"), kind.value(QStringLiteral("tip_through")).toBool());
      loadCamValue(state, QStringLiteral("break_through"), kind.value(QStringLiteral("break_through")),
                   ValueKind::Length, context);
      // Hole Selection (H1b); none saved: Selected Holes.
      const QJsonObject holes = kind.value(QStringLiteral("holes")).toObject();
      const QString mode = str(holes, "mode");
      state.setChoice(QStringLiteral("hole_mode"), mode.isEmpty() ? QStringLiteral("picked") : mode);
      loadCamValue(state, QStringLiteral("hole_min"), holes.value(QStringLiteral("min")), ValueKind::Length, context);
      loadCamValue(state, QStringLiteral("hole_max"), holes.value(QStringLiteral("max")), ValueKind::Length, context);
      state.setChecked(QStringLiteral("hole_same_depth"), holes.value(QStringLiteral("same_depth")).toBool());
      state.setChecked(QStringLiteral("hole_same_top"), holes.value(QStringLiteral("same_top")).toBool());
      state.setChecked(QStringLiteral("hole_partial"), holes.value(QStringLiteral("partial")).toBool());
    }
    state.setChecked(QStringLiteral("canned"), kind.value(QStringLiteral("canned_cycle")).toBool());
    // A rest machining's source (mitcad#2821); none written: the bigger
    // tool, as saved before.
    if (str(kind, "type") == QStringLiteral("rest")) {
      const QJsonObject source = kind.value(QStringLiteral("source")).toObject();
      const QString from = str(source, "kind");
      state.setChoice(QStringLiteral("rest_source"), from.isEmpty() ? QStringLiteral("bigger_tool") : from);
      if (source.contains(QStringLiteral("operation"))) {
        state.setChoice(QStringLiteral("rest_operation"),
                        QString::number(source.value(QStringLiteral("operation")).toInt()));
      }
    }
    // A saved Bigger Tool stays; one that is missing or not larger than the
    // Tool is flagged, OK waiting until it is chosen (mitcad#2822).
    state.setChoice(QStringLiteral("from_tool"),
                    kind.contains(QStringLiteral("from_tool"))
                        ? QString::number(kind.value(QStringLiteral("from_tool")).toInt())
                        : QString());
    state.setChoice(QStringLiteral("tool"), QString::number(op.value(QStringLiteral("tool")).toInt()));
    state.setText(QStringLiteral("tool_kept"), state.choice(QStringLiteral("tool")));
    const QJsonObject depths = op.value(QStringLiteral("depths")).toObject();
    const QJsonObject heights = op.value(QStringLiteral("heights")).toObject();
    const QJsonObject cutting = op.value(QStringLiteral("cutting")).toObject();
    loadCamValue(state, QStringLiteral("top"), depths.value(QStringLiteral("top")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("bottom"), depths.value(QStringLiteral("bottom")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("step_down"), depths.value(QStringLiteral("step_down")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("clearance"), heights.value(QStringLiteral("clearance")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("retract"), heights.value(QStringLiteral("retract")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("feed_height"), heights.value(QStringLiteral("feed")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("spindle_rpm"), cutting.value(QStringLiteral("spindle_rpm")), ValueKind::Unitless,
                 context);
    loadCamValue(state, QStringLiteral("feed"), cutting.value(QStringLiteral("feed")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("plunge_feed"), cutting.value(QStringLiteral("plunge_feed")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("stepover"), op.value(QStringLiteral("stepover")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("stock_to_leave"), op.value(QStringLiteral("stock_to_leave")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("axial_stock_to_leave"), op.value(QStringLiteral("axial_stock_to_leave")),
                 ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("stock_offset"), op.value(QStringLiteral("stock_offset")), ValueKind::Length,
                 context);
    for (const char* key : {"direction", "spindle", "coolant"}) {
      const QString chosen = str(op, key);
      if (!chosen.isEmpty()) {
        state.setChoice(QString::fromLatin1(key), chosen);
      }
    }
    // Adaptive Clearing's Both Ways is saved as climb + both_ways.
    if (op.value(QStringLiteral("kind")).toObject().value(QStringLiteral("both_ways")).toBool()) {
      state.setChoice(QStringLiteral("direction"), QStringLiteral("both_ways"));
    }
    const QJsonObject entry = op.value(QStringLiteral("entry")).toObject();
    if (!entry.isEmpty()) {
      state.setChoice(QStringLiteral("entry"), str(entry, "kind"));
      const QString angleKey = str(entry, "kind") == QStringLiteral("ramp") ? QStringLiteral("ramp_angle")
                                                                             : QStringLiteral("helix_angle");
      loadCamValue(state, angleKey, entry.value(QStringLiteral("angle")), ValueKind::Angle, context);
      // The helix's size (GitHub #1254): the Ramp section shows its
      // Helical Ramp Diameter, a saved radius (older designs) doubled; the
      // Contour and Rest Machining their Helix Radius, a saved diameter
      // halved. The next OK writes the panel's own one.
      const QJsonValue radius = entry.value(QStringLiteral("radius"));
      const QJsonValue diameter = entry.value(QStringLiteral("diameter"));
      if (!diameter.isUndefined() && !diameter.isNull()) {
        loadCamValue(state, QStringLiteral("helix_diameter"), diameter, ValueKind::Length, context);
        loadScaledLength(state, QStringLiteral("helix_radius"), diameter, false, context);
      } else {
        loadCamValue(state, QStringLiteral("helix_radius"), radius, ValueKind::Length, context);
        loadScaledLength(state, QStringLiteral("helix_diameter"), radius, true, context);
      }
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
      loadCamValue(state, QStringLiteral("lead_linear"), lead.value(QStringLiteral("linear")), ValueKind::Length, context);
      state.setChoice(QStringLiteral("lead_kind"), lead.contains(QStringLiteral("kind")) ? str(lead, "kind")
                                                                                          : QStringLiteral("arc"));
    }
    const QJsonObject leadOut = op.value(QStringLiteral("lead_out")).toObject();
    state.setChecked(QStringLiteral("lead_out_same"), leadOut.isEmpty());
    if (!leadOut.isEmpty()) {
      loadCamValue(state, QStringLiteral("lead_out_radius"), leadOut.value(QStringLiteral("radius")), ValueKind::Length,
                   context);
      loadCamValue(state, QStringLiteral("lead_out_linear"), leadOut.value(QStringLiteral("linear")), ValueKind::Length,
                   context);
      state.setChoice(QStringLiteral("lead_out_kind"), leadOut.contains(QStringLiteral("kind")) ? str(leadOut, "kind")
                                                                                                 : QStringLiteral("arc"));
    }
    state.setItems(QStringLiteral("entry_positions"),
                   camItems(op.value(QStringLiteral("entry_positions")).toArray(), context));
    loadCamValue(state, QStringLiteral("tangential_extension"), op.value(QStringLiteral("tangential_extension")),
                 ValueKind::Length, context);
    const QJsonObject finishing = op.value(QStringLiteral("finishing_passes")).toObject();
    state.setChecked(QStringLiteral("finishing"), !finishing.isEmpty());
    if (!finishing.isEmpty()) {
      loadCamValue(state, QStringLiteral("finishing_count"), finishing.value(QStringLiteral("count")), ValueKind::Unitless,
                   context);
      loadCamValue(state, QStringLiteral("finishing_stepover"), finishing.value(QStringLiteral("stepover")), ValueKind::Length,
                   context);
    }
    loadCamValue(state, QStringLiteral("finish_feedrate"), op.value(QStringLiteral("finish_feedrate")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("finishing_overlap"), op.value(QStringLiteral("finishing_overlap")), ValueKind::Length,
                 context);
    state.setChecked(QStringLiteral("repeat_finishing_pass"), op.value(QStringLiteral("repeat_finishing_pass")).toBool());
    const QJsonObject stepdowns = op.value(QStringLiteral("finishing_stepdowns")).toObject();
    if (!stepdowns.isEmpty()) {
      loadCamValue(state, QStringLiteral("finishing_stepdowns"), stepdowns.value(QStringLiteral("count")), ValueKind::Unitless,
                   context);
      loadCamValue(state, QStringLiteral("finishing_stepdown"), stepdowns.value(QStringLiteral("stepdown")), ValueKind::Length,
                   context);
    }
    state.setChecked(QStringLiteral("finish_only_at_final_depth"),
                     op.value(QStringLiteral("finish_only_at_final_depth")).toBool());
    state.setChecked(QStringLiteral("order_by_depth"), op.value(QStringLiteral("order_by_depth")).toBool());
    state.setChecked(QStringLiteral("order_by_step"), op.value(QStringLiteral("order_by_step")).toBool());
    state.setChecked(QStringLiteral("stock_contours"), op.value(QStringLiteral("stock_contours")).toBool());
    {
      const QString method = op.value(QStringLiteral("extension_method")).toString();
      state.setChoice(QStringLiteral("extension_method"), method.isEmpty() ? QStringLiteral("tangent") : method);
    }
    const QJsonObject ramp = op.value(QStringLiteral("contour_ramp")).toObject();
    state.setChecked(QStringLiteral("contour_ramp"), !ramp.isEmpty());
    if (!ramp.isEmpty()) {
      loadCamValue(state, QStringLiteral("contour_ramp_angle"), ramp.value(QStringLiteral("angle")), ValueKind::Angle,
                   context);
      loadCamValue(state, QStringLiteral("contour_ramp_stepdown"), ramp.value(QStringLiteral("max_stepdown")),
                   ValueKind::Length, context);
      loadCamValue(state, QStringLiteral("contour_ramp_feed"), ramp.value(QStringLiteral("feed")), ValueKind::Length,
                   context);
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
  } else if (action == QStringLiteral("update_tools")) {
    // Tool Library… on the setup's machine, its Update from Crib… asked.
    openCamToolLibrary(str(m_snapshot.camSetup(setup), "machine"), true);
  }
}

void MainWindow::readCribChanges(bool force) {
  // Only the machines that came from a library have a crib; the files are
  // read when the design's machines or the project are not those read last.
  const QByteArray key = QJsonDocument(m_snapshot.camMachines).toJson(QJsonDocument::Compact) +
                         projectFolder().toUtf8();
  if (force || key != m_cribChangedFor) {
    m_cribChangedFor = key;
    m_cribChanged.clear();
    QStringList logged;
    for (const QJsonValue& value : std::as_const(m_snapshot.camMachines)) {
      const QString id = str(value.toObject(), "id");
      QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_design_tool_changes")},
                        {QStringLiteral("machine"), id}};
      if (!projectFolder().isEmpty()) {
        asked.insert(QStringLiteral("project"), projectFolder());
      }
      QJsonObject changes;
      try {
        changes = query(asked).toObject();
      } catch (const std::exception& e) {
        qDebug().noquote() << QStringLiteral("CAM crib changes of %1 not read: %2").arg(id, QString::fromUtf8(e.what()));
        continue;
      }
      for (const QJsonValue& tool : changes.value(QStringLiteral("tools")).toArray()) {
        if (str(tool.toObject(), "status") == QStringLiteral("crib_changed")) {
          m_cribChanged[id] << tool.toObject().value(QStringLiteral("number")).toInt();
        }
      }
      if (m_cribChanged.contains(id)) {
        QStringList numbers;
        for (int n : std::as_const(m_cribChanged[id])) {
          numbers << QStringLiteral("T%1").arg(n);
        }
        logged << QStringLiteral("%1 %2").arg(id, numbers.join(QLatin1Char(' ')));
      }
    }
    qInfo().noquote() << QStringLiteral("CAM crib changed: %1")
                             .arg(logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(", ")));
  }
  m_snapshot.camCribChanged = m_cribChanged;
  // The browser shows the marks again when they change.
  for (auto it = m_cribChanged.cbegin(); it != m_cribChanged.cend(); ++it) {
    m_snapshot.key += it.key().toUtf8();
    for (int n : it.value()) {
      m_snapshot.key += QByteArray::number(n);
    }
  }
}

void MainWindow::postCamOperations(int setup, const QList<int>& operations) { postProcessCam(setup, operations); }

void MainWindow::simulateCamOperations(int setup, const QList<int>& operations, bool raw) {
  simulateCam(setup, operations, raw);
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
  // The toolpaths it makes drawn and kept (S4b): the only place the view's
  // toolpaths are computed (the model keeps what Generate computed, so
  // drawing reads them without computing again). The refresh after the
  // command draws them; when it changed nothing (all up to date, an opened
  // file) they are drawn here.
  m_camComputeSetup = setup > 0 ? setup : 0;
  const int drawnBefore = m_camComputeDraws;
  QJsonObject result;
  const bool ran = runModelCommand(command, &result);
  if (ran && m_camComputeDraws == drawnBefore) {
    updateCamToolpaths();
  }
  m_camComputeSetup = -1;
  if (!ran) {
    qInfo().noquote() << QStringLiteral("CAM generate refused: %1").arg(m_lastError);
    return;
  }
  int done = 0;
  bool skippedSpatialChecks = false;
  // The operations that failed for their own reasons, and the setups that
  // could not be computed at all (their work frame, no machine), counted
  // apart (mitcad#2841): a setup's failure fails each of its operations
  // with the setup's reason, and is said once, as the setup's.
  int failedOperations = 0;
  int failedSetups = 0;
  QString firstFailure;
  QString firstSetupFailure;
  // The places the first failure names (mitcad#3273: a refusal about a
  // place, such as an open outline's lead or extension into the part or a
  // turning undercut too deep, gives the point in the error's placed tail):
  // the message keeps the words, the view paints them while the pointer is
  // over it.
  QJsonArray failurePlaces;
  QString firstFinding;
  bool firstFindingAlone = false;
  QStringList bottomDetails;
  bool usedLegacyBottom = false;
  for (const QJsonValue& value : result.value(QStringLiteral("setups")).toArray()) {
    const QJsonObject generated = value.toObject();
    const QString setupName = str(generated, "name");
    skippedSpatialChecks |= generated.value(QStringLiteral("spatial_checks_skipped")).toBool();
    const bool setupFailed = generated.contains(QStringLiteral("error"));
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
        // What the operation left unused (an entry position by an open
        // outline, LK5a), in words.
        for (const QJsonValue& note : op.value(QStringLiteral("notes")).toArray()) {
          qInfo().noquote() << QStringLiteral("CAM note %1: %2").arg(str(op, "name"), note.toString());
          bottomDetails << QStringLiteral("%1: %2").arg(str(op, "name"), modelMessage(note.toString()));
        }
        parts << QStringLiteral("%1 up_to_date, %2 moves, %3 mm, %4 min")
                     .arg(str(op, "name"))
                     .arg(op.value(QStringLiteral("moves")).toInt())
                     .arg(cam::shortNumber(op.value(QStringLiteral("cut_length")).toDouble()),
                          cam::shortNumber(op.value(QStringLiteral("duration")).toDouble()));
      } else if (state == QStringLiteral("failed")) {
        parts << QStringLiteral("%1 failed: %2").arg(str(op, "name"), str(op, "error"));
        if (!setupFailed) {
          ++failedOperations;
          if (firstFailure.isEmpty()) {
            firstFailure = QStringLiteral("%1: %2").arg(str(op, "name"), modelMessage(userText(str(op, "error"))));
            failurePlaces = userPlaces(str(op, "error"));
          }
        }
      } else {
        parts << QStringLiteral("%1 %2").arg(str(op, "name"), state);
      }
    }
    qInfo().noquote() << QStringLiteral("CAM generate %1: %2")
                             .arg(setupName, parts.isEmpty() ? QStringLiteral("no operations")
                                                             : parts.join(QStringLiteral("; ")));
    if (setupFailed) {
      ++failedSetups;
      qInfo().noquote() << QStringLiteral("CAM generate %1 failed: %2").arg(setupName, str(generated, "error"));
      if (firstSetupFailure.isEmpty()) {
        firstSetupFailure = QStringLiteral("%1: %2").arg(setupName, modelMessage(userText(str(generated, "error"))));
        if (failurePlaces.isEmpty()) {
          failurePlaces = userPlaces(str(generated, "error"));
        }
      }
    }
    // The machine check's findings: what the machine cannot do, in words
    // (their places go to the log only).
    for (const QJsonValue& finding : generated.value(QStringLiteral("findings")).toArray()) {
      const QString message = str(finding.toObject(), "message");
      qInfo().noquote() << QStringLiteral("CAM finding %1: %2").arg(setupName, message);
      if (firstFinding.isEmpty()) {
        firstFinding = modelMessage(message);
        // The run-alone check (LK0) is not the machine's.
        firstFindingAlone = str(finding.toObject(), "kind") == QStringLiteral("alone");
      }
    }
  }
  const bool failed = failedOperations > 0 || failedSetups > 0;
  QString message;
  if (failed) {
    // How many failed, and the first of each kind in words; the Browser
    // marks each failed operation with its reason (mitcad#2841).
    qInfo().noquote() << QStringLiteral("CAM generate failures: %1 operation(s), %2 setup(s)")
                             .arg(failedOperations)
                             .arg(failedSetups);
    message = tr("Could not generate every toolpath.");
    if (failedOperations > 0) {
      message += QLatin1Char(' ') +
                 tr("%n operation(s) failed: the Browser marks each with its reason.", nullptr,
                    failedOperations) +
                 QLatin1Char(' ') + firstFailure;
    }
    if (failedSetups > 0) {
      message += QLatin1Char(' ') + tr("%n setup(s) could not be computed.", nullptr, failedSetups) +
                 QLatin1Char(' ') + firstSetupFailure;
    }
  } else if (!firstFinding.isEmpty()) {
    message = firstFindingAlone ? tr("A safety check found a problem. %1").arg(firstFinding)
                                : tr("The machine check found a problem. %1").arg(firstFinding);
  } else {
    message = tr("Generated %n toolpath(s).", nullptr, done);
  }
  if (skippedSpatialChecks) {
    message += QLatin1Char(' ');
    message += tr("Travel and keep-out checks were skipped where work zero has no machine position.");
  }
  if (!bottomDetails.isEmpty()) {
    message += QLatin1Char(' ') + bottomDetails.join(QLatin1Char(' '));
  }
  if (!failurePlaces.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM generate failure places: %1").arg(placesText(failurePlaces));
  }
  showPlacedStatus(message,
                   failed || !firstFinding.isEmpty() || usedLegacyBottom ? NoticeLevel::Warning
                                                                         : NoticeLevel::Information,
                   failed ? failurePlaces : QJsonArray());
}

// ---------------------------------------------------------------------------
// Post Process and Simulate use generated toolpaths only (S4b)

bool MainWindow::camToolpathsReady(const QString& action, int setup, const QList<int>& operations, bool raw) {
  // The operations it uses, in the setup's order: the chosen ones (all
  // without a choice) and, unless from the raw stock, every one before the
  // last chosen (their cuts are the stock it starts from).
  const auto used = [this, setup, &operations, raw] {
    const QJsonArray all = m_snapshot.camSetup(setup).value(QStringLiteral("operations")).toArray();
    qsizetype last = all.size() - 1;
    if (!operations.isEmpty()) {
      last = -1;
      for (qsizetype i = 0; i < all.size(); ++i) {
        if (operations.contains(idOf(all.at(i).toObject()))) {
          last = i;
        }
      }
    }
    QList<QJsonObject> out;
    for (qsizetype i = 0; i <= last; ++i) {
      const QJsonObject op = all.at(i).toObject();
      if (raw && !operations.isEmpty() && !operations.contains(idOf(op))) {
        continue;
      }
      out << op;
    }
    return out;
  };
  QStringList waiting;
  for (const QJsonObject& op : used()) {
    const QString state = str(op, "state");
    if (state == QStringLiteral("out_of_date")) {
      waiting << tr("%1 (out of date: changed since it was generated)").arg(str(op, "name"));
    } else if (state == QStringLiteral("not_generated")) {
      waiting << tr("%1 (not generated yet)").arg(str(op, "name"));
    }
  }
  if (waiting.isEmpty()) {
    return true;
  }
  const QString setupName = str(m_snapshot.camSetup(setup), "name");
  qInfo().noquote() << QStringLiteral("CAM %1 of %2 waits for Generate: %3")
                           .arg(action, setupName, waiting.join(QStringLiteral("; ")));
  QStringList bullets;
  for (const QString& line : std::as_const(waiting)) {
    bullets << QStringLiteral("\u2022 %1").arg(line);
  }
  QMessageBox box(QMessageBox::Question, action,
                  tr("These operations of %1 have no toolpath generated from them as they are now:\n\n%2\n\n"
                     "%3 uses generated toolpaths only. Generate brings %1 up to date, then %3 goes on.")
                      .arg(setupName, bullets.join(QLatin1Char('\n')), action),
                  QMessageBox::Cancel, this);
  box.setObjectName(QStringLiteral("camGenerateFirst"));
  QPushButton* generate = box.addButton(tr("Generate"), QMessageBox::AcceptRole);
  box.setDefaultButton(generate);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() != generate) {
    qInfo().noquote() << QStringLiteral("CAM %1 of %2 cancelled: not generated").arg(action, setupName);
    return false;
  }
  generateCam(setup);
  // Up to date now? A failure stays as Generate said it: nothing goes on.
  for (const QJsonObject& op : used()) {
    const QString state = str(op, "state");
    if (state == QStringLiteral("out_of_date") || state == QStringLiteral("not_generated") ||
        state == QStringLiteral("failed")) {
      qInfo().noquote() << QStringLiteral("CAM %1 of %2 stopped: %3 %4 after Generate")
                               .arg(action, setupName, str(op, "name"), state);
      return false;
    }
  }
  qInfo().noquote() << QStringLiteral("CAM %1 of %2 goes on after Generate").arg(action, setupName);
  return true;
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
  m_camCopyLines.clear();
  int copiesDrawn = 0;
  int operations = 0;
  int moves = 0;
  m_camWorkZeros.clear();
  int profilesShown = 0;
  QStringList undrawn;
  if (m_camComputeSetup >= 0) {
    ++m_camComputeDraws;
  }
  for (const QJsonValue& value : std::as_const(m_snapshot.camSetups)) {
    const QJsonObject setup = value.toObject();
    const int id = idOf(setup);
    const bool computing = m_camComputeSetup == 0 || m_camComputeSetup == id;
    const QJsonArray setupOperations = setup.value(QStringLiteral("operations")).toArray();
    if (computing) {
      // Generate asks (a hidden setup too, drawn once shown): its
      // up-to-date operations' lines, all of the setup (in order, so the
      // rapids between them are as drawn before), kept by the fingerprint
      // just recorded.
      QJsonArray ids;
      QHash<int, QString> recorded;
      for (const QJsonValue& entry : setupOperations) {
        const QJsonObject op = entry.toObject();
        if (str(op, "state") == QStringLiteral("up_to_date")) {
          ids.append(idOf(op));
          recorded.insert(idOf(op), str(op, "generated"));
        }
      }
      if (!ids.isEmpty()) {
        try {
          const QJsonObject answer = query({{QStringLiteral("query"), QStringLiteral("cam_toolpaths")},
                                            {QStringLiteral("setup"), id},
                                            {QStringLiteral("operations"), ids}})
                                         .toObject();
          const cam::WorkFrame frame = cam::WorkFrame::of(answer.value(QStringLiteral("work")).toObject());
          // A milling setup's ramps apart from its plunges (mitcad#3017); a
          // lathe's toolpaths keep their look (going down there is along
          // the axis).
          const bool turning = answer.value(QStringLiteral("turning")).toBool() ||
                               answer.value(QStringLiteral("work")).toObject().contains(QStringLiteral("turning"));
          std::optional<cam::Point3> at;
          for (const QJsonValue& entry : answer.value(QStringLiteral("operations")).toArray()) {
            const QJsonObject op = entry.toObject();
            const QJsonArray path =
                op.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray();
            const QString generated = recorded.value(idOf(op));
            if (path.isEmpty() || !frame.valid || generated.isEmpty()) {
              continue;
            }
            QList<CamKeptLines>& kept = m_camKeptLines[idOf(op)];
            kept.erase(std::remove_if(kept.begin(), kept.end(),
                                      [&generated](const CamKeptLines& k) { return k.generated == generated; }),
                       kept.end());
            kept.prepend({generated, cam::pathLines(path, frame, at, !turning)});
            while (kept.size() > 3) {
              kept.removeLast();
            }
          }
        } catch (const std::exception& e) {
          qWarning().noquote() << QStringLiteral("CAM toolpaths of %1 not read: %2")
                                      .arg(str(setup, "name"), QString::fromUtf8(e.what()));
        }
      }
    }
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
    // Its toolpath patterns' copies (PT2): each operation's shifts (work X,
    // Y, the setup's frame) to its copies but the first, its pattern not
    // suppressed.
    QHash<int, QVector<cam::Point3>> copyShifts;
    const cam::WorkFrame setupFrame = cam::WorkFrame::of(setup.value(QStringLiteral("work")).toObject());
    for (const QJsonValue& entry : setup.value(QStringLiteral("patterns")).toArray()) {
      const QJsonObject pattern = entry.toObject();
      if (pattern.value(QStringLiteral("suppressed")).toBool() || !setupFrame.valid) {
        continue;
      }
      QVector<cam::Point3> shifts;
      for (const QJsonValue& copy : pattern.value(QStringLiteral("copies")).toArray()) {
        const QJsonArray shift = copy.toObject().value(QStringLiteral("shift")).toArray();
        if (copy.toObject().value(QStringLiteral("number")).toInt() == 1 || shift.size() < 2) {
          continue;
        }
        shifts.append(setupFrame.directionToModel({shift.at(0).toDouble(), shift.at(1).toDouble(), 0.0}));
      }
      for (const QJsonValue& member : pattern.value(QStringLiteral("operations")).toArray()) {
        copyShifts.insert(member.toInt(), shifts);
      }
    }
    const auto addCopies = [&](const cam::PathLines& lines, const QVector<cam::Point3>& shifts) {
      for (const cam::Point3& d : shifts) {
        for (const std::vector<float>* part : {&lines.feeds, &lines.entries, &lines.ramps}) {
          for (std::size_t k = 0; k + 2 < part->size(); k += 3) {
            m_camCopyLines.push_back(part->at(k) + static_cast<float>(d[0]));
            m_camCopyLines.push_back(part->at(k + 1) + static_cast<float>(d[1]));
            m_camCopyLines.push_back(part->at(k + 2) + static_cast<float>(d[2]));
          }
        }
        ++copiesDrawn;
      }
    };
    // Its operations' toolpaths as the last Generate made them (S4b, user
    // 2026-12-08: toolpaths come only from Generate, not from OK or opening
    // a file): the lines kept by the fingerprint Generate recorded. Up to
    // date drawn as it is, out of date (or failed since) muted: its old
    // toolpath, not the one its inputs would make now. None kept (a file
    // just opened): not drawn until Generate.
    for (const QJsonValue& entry : setupOperations) {
      const QJsonObject op = entry.toObject();
      const QString state = str(op, "state");
      const QString generated = str(op, "generated");
      // Suppressed, never generated, or its eye off (S4b): not drawn.
      if (state == QStringLiteral("suppressed") || generated.isEmpty() ||
          !op.value(QStringLiteral("visible")).toBool(true)) {
        continue;
      }
      const auto found = m_camKeptLines.constFind(idOf(op));
      const bool keptOne = found != m_camKeptLines.constEnd() &&
                           std::any_of(found->cbegin(), found->cend(),
                                       [&generated](const CamKeptLines& k) { return k.generated == generated; });
      if (!keptOne) {
        // Generated before (an opened file, an undo past what is kept):
        // drawn once Generate runs.
        undrawn << str(op, "name");
        continue;
      }
      for (const CamKeptLines& kept : *found) {
        if (kept.generated != generated) {
          continue;
        }
        CamLines lines;
        lines.setup = id;
        lines.operation = idOf(op);
        lines.stale = state != QStringLiteral("up_to_date");
        lines.lines = kept.lines;
        ++operations;
        moves += lines.lines.moves;
        qDebug().noquote() << QStringLiteral("CAM toolpath %1%2")
                                  .arg(cam::pathLinesLog(str(op, "name"), lines.lines),
                                       lines.stale ? QStringLiteral(" (out of date: as last generated)") : QString());
        addCopies(lines.lines, copyShifts.value(idOf(op)));
        m_camLines.push_back(std::move(lines));
        break;
      }
    }
  }
  qInfo().noquote() << QStringLiteral("CAM toolpaths drawn: %1 operation(s), %2 moves").arg(operations).arg(moves);
  if (copiesDrawn > 0) {
    qInfo().noquote() << QStringLiteral("CAM pattern copies drawn: %1").arg(copiesDrawn);
  }
  // Generated operations whose toolpaths this session has not computed
  // (S4b): said once when there come to be some, as the Browser calls them
  // up to date.
  if (!undrawn.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM toolpaths not drawn until Generate: %1").arg(undrawn.join(QStringLiteral(", ")));
  }
  if (!undrawn.isEmpty() && !m_camUndrawnSaid) {
    showHint(tr("Toolpaths are computed only by Generate: Generate draws them."));
  }
  m_camUndrawnSaid = !undrawn.isEmpty();
  qInfo().noquote() << QStringLiteral("CAM points profiles drawn: %1").arg(profilesShown);
  // The shown setups' stock before any cut, with or without toolpaths,
  // from the stock CAM computes with (mitcad#2552): it follows the
  // margins, the stock, the work frame and the eyes as the setups change;
  // none while Simulate's Stock is cleared (mitcad#3629).
  m_viewer->setCamUncutStock(camStockHidden() ? cam::UncutStock{} : cam::uncutStockOfSetups(m_snapshot.camSetups));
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
  m_camPanelSetupProblem.clear();
  if (!fields.isEmpty()) {
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_setup_work")},
                      {QStringLiteral("changes"), fields}};
    if (m_camPanelSetup > 0) {
      asked.insert(QStringLiteral("setup"), m_camPanelSetup);
    }
    try {
      const QJsonObject work = query(asked).toObject().value(QStringLiteral("work")).toObject();
      m_camPanelWorkZero = cam::workZeroOf(work, m_camPanelSetup);
      // Fields OK keeps but cannot machine with; a refusal is OK's to say.
      if (!work.value(QStringLiteral("refused")).toBool()) {
        m_camPanelSetupProblem = str(work, "error");
      }
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM setup work zero not read: %1").arg(QString::fromUtf8(e.what()));
    }
  }
  showCamWorkZeros();
}

void MainWindow::drawCamScene() {
  using Look = cam::ToolpathScene::Look;
  cam::ToolpathScene scene;
  // One group per look, in the enum's order (group() indexes by it).
  for (const Look look : {Look::Rapid, Look::Feed, Look::Entry, Look::Stale, Look::Current, Look::CurrentRapid,
                          Look::Profile, Look::Ramp, Look::CurrentEntry, Look::CurrentRamp}) {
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
      // Its cuts in the selection's colour; its plunges and ramps keep
      // their colours, drawn over the cuts (S4b: a dense toolpath is no
      // longer one blue blob).
      append(group(Look::Current), entry.lines.feeds);
      append(group(Look::CurrentEntry), entry.lines.entries);
      append(group(Look::CurrentRamp), entry.lines.ramps);
    } else if (entry.stale) {
      append(group(Look::Stale), entry.lines.rapids);
      append(group(Look::Stale), entry.lines.feeds);
      append(group(Look::Stale), entry.lines.entries);
      append(group(Look::Stale), entry.lines.ramps);
    } else {
      append(group(Look::Rapid), entry.lines.rapids);
      append(group(Look::Feed), entry.lines.feeds);
      append(group(Look::Entry), entry.lines.entries);
      append(group(Look::Ramp), entry.lines.ramps);
    }
  }
  // The shown points profiles, faint (mitcad#2767).
  append(group(Look::Profile), m_camProfileLines);
  // The toolpath patterns' copies, faint too (PT2).
  append(group(Look::Profile), m_camCopyLines);
  // The Points Profile panel's contour, as the current operation's.
  append(group(Look::Current), m_camPointsPreview.feeds);
  append(group(Look::Current), m_camPointsPreview.entries);
  // Simulate's tool, holder and spindle (a lathe's sub-spindle and turret,
  // mitcad#2405, mitcad#2412; a mill's spindle nose) and zones, each as its
  // check box has it (mitcad#3629).
  const bool simulating = m_camSimulate != nullptr;
  if (!simulating || m_camSimulate->showsTool()) {
    scene.tool = m_camTool;
  }
  if (!simulating || m_camSimulate->showsHolder()) {
    append(scene.machine, m_camMachineLines);
  }
  if (!simulating || m_camSimulate->showsZones()) {
    append(scene.machine, m_camZoneLines);
  }
  scene.marks = m_camMarkLines;
  m_viewer->setCamToolpaths(scene);
}

// ---------------------------------------------------------------------------
// Simulate

namespace {

// A number of the readouts in the program's units: millimetres to three
// decimals, inches to four, without trailing zeros (mitcad#3629).
QString programNumber(double millimetres, bool inches) {
  QString text = inches ? QString::number(millimetres / 25.4, 'f', 4) : QString::number(millimetres, 'f', 3);
  while (text.contains(QLatin1Char('.')) && (text.endsWith(QLatin1Char('0')) || text.endsWith(QLatin1Char('.')))) {
    text.chop(1);
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

// The estimated run time in words: seconds, minutes and seconds, or hours
// and minutes; partial when an operation could not be simulated.
QString runTimeText(const cam::RunTime& time) {
  const long long seconds = std::llround(std::max(0.0, time.minutes) * 60.0);
  QString text;
  if (seconds < 60) {
    text = MainWindow::tr("%1 s").arg(seconds);
  } else if (seconds < 3600) {
    text = MainWindow::tr("%1 min %2 s").arg(seconds / 60).arg(seconds % 60);
  } else {
    const long long minutes = (seconds + 30) / 60;
    text = MainWindow::tr("%1 h %2 min").arg(minutes / 60).arg(minutes % 60);
  }
  if (time.partial) {
    text = MainWindow::tr("%1, partial: an operation could not be simulated").arg(text);
  }
  return text;
}

} // namespace

void MainWindow::simulateCam(int setup, const QList<int>& operations, bool raw) {
  const int id = setup > 0 ? setup : camDefaultSetup();
  if (m_snapshot.camSetup(id).isEmpty()) {
    showHint(tr("Add a setup first: New Setup."));
    return;
  }
  // Generated toolpaths only (S4b): the ones it would play out of date or
  // not generated are named, Generate offered.
  if (!camToolpathsReady(tr("Simulate"), id, operations, raw)) {
    return;
  }
  // As the setup is after a Generate the question may have run.
  const QJsonObject json = m_snapshot.camSetup(id);
  QJsonObject answer;
  try {
    answer = query({{QStringLiteral("query"), QStringLiteral("cam_toolpaths")}, {QStringLiteral("setup"), id}}).toObject();
  } catch (const std::exception& e) {
    showWarning(tr("Could not simulate %1: %2").arg(str(json, "name"), modelMessage(userText(QString::fromUtf8(e.what())))));
    return;
  }
  const cam::WorkFrame frame = cam::WorkFrame::of(answer.value(QStringLiteral("work")).toObject());
  // A milling setup and a lathe setup turning in X and Z play in the
  // player dock (cam/MainWindowCamPlayer.cpp); a lathe setup with live
  // tools or the sub-spindle in Simulate's window until mill-turn plays
  // there too.
  bool millTurn = false;
  for (const QJsonValue& value : answer.value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = value.toObject();
    millTurn = millTurn || op.contains(QStringLiteral("live")) || op.value(QStringLiteral("sub_spindle")).toBool();
  }
  if (!millTurn) {
    playCam(id, json, answer, frame, operations, raw);
    return;
  }
  if (!operations.isEmpty()) {
    showHint(tr("Some operations alone play in the player; a lathe setup with live tools or the sub-spindle "
                "is simulated whole for now."));
  }
  if (m_camPlayer != nullptr && m_camPlayer->isVisible()) {
    m_camPlayer->close();
  }
  m_camPlayback.clear();
  m_camPlaybackOperations.clear();
  std::optional<cam::Point3> at;
  QString firstFailure;
  QJsonArray failurePlaces; // what it names, painted on hover (mitcad#3273)
  const QJsonArray answered = answer.value(QStringLiteral("operations")).toArray();
  for (const QJsonValue& entry : answered) {
    const QJsonObject op = entry.toObject();
    const QString error = str(op, "error");
    if (!error.isEmpty() && firstFailure.isEmpty()) {
      firstFailure = QStringLiteral("%1: %2").arg(str(op, "name"), modelMessage(userText(error)));
      failurePlaces = userPlaces(error);
    }
    const QJsonArray moves = op.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).toArray();
    if (moves.isEmpty() || !frame.valid) {
      continue;
    }
    const QJsonObject tool = op.value(QStringLiteral("tool")).toObject();
    CamPlaybackOperation played;
    played.id = idOf(op);
    played.name = str(op, "name");
    played.bottomDescription = autoBottomDescription(op, *this);
    played.diameter = tool.value(QStringLiteral("diameter")).toDouble(6.0);
    // The readouts' (mitcad#3629): the moves counted at their source's
    // ends, the work offset, the spindle, the stick-out.
    played.moves = cam::appendPlayback(op, frame, static_cast<int>(m_camPlaybackOperations.size()), at, m_camPlayback);
    played.workOffset = std::clamp(op.value(QStringLiteral("work_offset")).toInt(1), 1, 6);
    played.subSpindle = op.value(QStringLiteral("sub_spindle")).toBool();
    played.turning = op.value(QStringLiteral("feed_per_revolution")).toBool();
    played.spindleRpm = op.value(QStringLiteral("spindle_rpm")).toDouble();
    played.latheSpindle = op.value(QStringLiteral("spindle")).toObject();
    played.toolLength = tool.value(QStringLiteral("length")).toDouble();
    m_camPlaybackOperations.push_back(played);
  }
  if (m_camPlayback.empty()) {
    if (firstFailure.isEmpty()) {
      showHint(tr("No toolpath to play back: Generate computes them."));
    } else {
      showPlacedStatus(tr("Could not simulate any toolpaths. %1").arg(firstFailure), NoticeLevel::Warning,
                       failurePlaces);
    }
    qInfo().noquote() << QStringLiteral("CAM simulate %1: no toolpaths").arg(str(json, "name"));
    return;
  }
  if (!firstFailure.isEmpty()) {
    showPlacedStatus(tr("Could not simulate every toolpath. %1").arg(firstFailure), NoticeLevel::Warning,
                     failurePlaces);
  }
  m_camPlaybackAxis = frame.z;
  m_camPlaybackInches = json.value(QStringLiteral("post")).toObject().value(QStringLiteral("units")).toString() ==
                        QStringLiteral("inches");
  m_camSpindleNose.reset();
  const QJsonObject nose = answer.value(QStringLiteral("spindle_nose")).toObject();
  if (!nose.isEmpty()) {
    m_camSpindleNose = std::make_pair(nose.value(QStringLiteral("diameter")).toDouble(),
                                      nose.value(QStringLiteral("length")).toDouble());
  }
  if (m_camSimulate == nullptr) {
    m_camSimulate = new CamSimulateDialog(this);
    connect(m_camSimulate.data(), &CamSimulateDialog::positionChanged, this, [this](int index) { camSimulateAt(index); });
    connect(m_camSimulate.data(), &CamSimulateDialog::graphicsChanged, this, [this] { applyCamSimulateGraphics(); });
    connect(m_camSimulate.data(), &QDialog::finished, this, [this] {
      m_camTool.reset();
      m_camCurrentOperation = 0;
      clearCamStock();
      // The uncut stock back as it was before Simulate (mitcad#3629: also
      // when its Stock was cleared).
      if (m_camStockHidden) {
        m_camStockHidden = false;
        m_viewer->setCamUncutStock(cam::uncutStockOfSetups(m_snapshot.camSetups));
      }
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
  // The graphics the setup has, the run time (mitcad#3629).
  const bool holder = m_camSpindleNose.has_value() || m_camSubSpindle.has_value() ||
                      (m_camMachineDrawn && !m_camMachineDrawn->turret.isEmpty());
  bool zones = false;
  if (m_camMachineDrawn) {
    for (const QJsonValue& entry : m_camMachineDrawn->zones) {
      zones = zones || !entry.toObject().value(QStringLiteral("zones")).toArray().isEmpty();
    }
  }
  m_camSimulate->setGraphics(holder, zones);
  const cam::RunTime runTime = cam::runTimeOf(answered);
  m_camSimulate->setRunTime(runTimeText(runTime));
  qInfo().noquote() << QStringLiteral("CAM simulate run time: %1: %2 min%3; holder %4, zones %5")
                           .arg(str(json, "name"), cam::shortNumber(runTime.minutes),
                                runTime.partial ? QStringLiteral(", partial") : QString(),
                                holder ? QStringLiteral("yes") : QStringLiteral("no"),
                                zones ? QStringLiteral("yes") : QStringLiteral("no"));
  applyCamSimulateGraphics();
  m_camSimulate->setPlayback(static_cast<int>(m_camPlayback.size()), cam::moveEnds(m_camPlayback));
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
  // Its stick-out where the operation gives it, up to the spindle nose
  // (mitcad#3629).
  tool.length = op.toolLength > 0.0 ? op.toolLength : std::max(10.0, op.diameter * 3.0);
  m_camTool = tool;
  m_camCurrentOperation = op.id;
  // The readouts (mitcad#3629): the work offset, the tool tip in the
  // program's coordinates and units, the spindle speed there, the feed of
  // the move bringing the tool there.
  const bool inches = m_camPlaybackInches;
  const QString workOffset = QStringLiteral("G%1").arg(53 + op.workOffset);
  const cam::Point3& p = point.program;
  const QString lengthUnit = inches ? QStringLiteral("in") : QStringLiteral("mm");
  QString tip;
  if (op.turning) {
    tip = tr("X Ø%1, Z %2 %3").arg(programNumber(2.0 * std::hypot(p[0], p[1]), inches), programNumber(p[2], inches),
                                    lengthUnit);
  } else {
    tip = tr("X %1, Y %2, Z %3 %4")
              .arg(programNumber(p[0], inches), programNumber(p[1], inches), programNumber(p[2], inches), lengthUnit);
  }
  double rpm = op.spindleRpm;
  QString spindle;
  if (!op.latheSpindle.isEmpty()) {
    rpm = cam::latheSpindleRpm(op.latheSpindle, std::hypot(p[0], p[1])).value_or(0.0);
    if (str(op.latheSpindle, "kind") == QStringLiteral("css")) {
      const double surface = op.latheSpindle.value(QStringLiteral("surface_speed")).toDouble();
      spindle = inches ? tr("%1 rpm, constant surface speed %2 ft/min")
                             .arg(std::llround(rpm))
                             .arg(cam::shortNumber(std::round(surface * 1000.0 / 304.8)))
                       : tr("%1 rpm, constant surface speed %2 m/min").arg(std::llround(rpm)).arg(cam::shortNumber(surface));
    }
  }
  if (spindle.isEmpty()) {
    spindle = tr("%1 rpm").arg(std::llround(rpm));
  }
  QString feed;
  if (!point.feed) {
    feed = tr("Rapid");
  } else {
    const QString rate = op.turning ? (inches ? QStringLiteral("in/rev") : QStringLiteral("mm/rev"))
                                    : (inches ? QStringLiteral("in/min") : QStringLiteral("mm/min"));
    feed = QStringLiteral("%1 %2").arg(programNumber(*point.feed, inches), rate);
  }
  if (m_camSimulate != nullptr) {
    QString position = tr("%1, move %2 of %3").arg(op.name).arg(point.move + 1).arg(op.moves);
    if (!op.bottomDescription.isEmpty()) {
      position += QLatin1Char('\n') + op.bottomDescription;
    }
    m_camSimulate->setPositionText(position);
    m_camSimulate->setReadouts(op.subSpindle ? tr("%1 on the sub-spindle").arg(workOffset) : workOffset, tip, spindle,
                               feed);
  }
  qDebug().noquote() << QStringLiteral("CAM simulate at %1 of %2: %3, move %4")
                            .arg(index + 1)
                            .arg(m_camPlayback.size())
                            .arg(op.name)
                            .arg(point.move + 1);
  qDebug().noquote() << QStringLiteral("CAM simulate readout: %1 %2; tip %3, %4, %5%6; rpm %7; feed %8")
                            .arg(workOffset, op.subSpindle ? QStringLiteral("sub-spindle") : QStringLiteral("main"),
                                 cam::shortNumber(p[0]), cam::shortNumber(p[1]), cam::shortNumber(p[2]),
                                 op.turning ? QStringLiteral(" turning") : QString(),
                                 QString::number(std::llround(rpm)),
                                 point.feed ? cam::shortNumber(*point.feed) : QStringLiteral("rapid"));
  showCamStock(index);
  showCamSubSpindle(op.id, op.name);
  // The zones and the turret's body round the tool (mitcad#2412).
  showCamMachineParts(op.id, op.name, point.work);
  // A mill's holder and spindle body above the tool (mitcad#3629).
  if (m_camSpindleNose && op.toolLength > 0.0) {
    const std::vector<float> nose =
        cam::spindleNoseLines(point.at, m_camPlaybackAxis, op.toolLength, m_camSpindleNose->first,
                              m_camSpindleNose->second);
    m_camMachineLines.insert(m_camMachineLines.end(), nose.begin(), nose.end());
  }
  drawCamScene();
}

void MainWindow::applyCamSimulateGraphics() {
  if (m_camSimulate == nullptr) {
    return;
  }
  // The stock and the uncut stock with it: hidden both, or back (the
  // milling snapshot at the slider's place, a lathe's turned stock).
  const bool hidden = !m_camSimulate->showsStock();
  if (hidden != m_camStockHidden) {
    m_camStockHidden = hidden;
    if (hidden) {
      m_viewer->setCamUncutStock(cam::UncutStock{});
    } else {
      m_viewer->setCamUncutStock(cam::uncutStockOfSetups(m_snapshot.camSetups));
    }
  }
  drawCamStock();
  drawCamScene();
}

// ---------------------------------------------------------------------------
// Post Process…

void MainWindow::postProcessCam(int setup, const QList<int>& operations) {
  if (m_snapshot.camSetups.isEmpty()) {
    showHint(tr("Add a setup first: New Setup."));
    return;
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
  // Some of the setup's operations (their Browser rows, mitcad#2806): the
  // setup fixed, the operations named in its order, and the operations
  // before them that run and are left out counted (as cam_post counts
  // them in the program's name).
  QStringList operationNames;
  int earlier = 0;
  if (!operations.isEmpty()) {
    setups->setEnabled(false);
    int skipped = 0;
    for (const QJsonValue& value : m_snapshot.camSetup(setup).value(QStringLiteral("operations")).toArray()) {
      const QJsonObject op = value.toObject();
      if (operations.contains(idOf(op))) {
        operationNames << str(op, "name");
        earlier = skipped;
      } else if (!op.value(QStringLiteral("suppressed")).toBool()) {
        ++skipped;
      }
    }
    auto* names = new QLabel(operationNames.join(QStringLiteral(", ")));
    names->setObjectName(QStringLiteral("camPostOperations"));
    names->setWordWrap(true);
    form->addRow(tr("Operations"), names);
  }
  auto* dialect = new QComboBox;
  dialect->setObjectName(QStringLiteral("camPostDialect"));
  // The built-in dialects and the design's posts of your own (mitcad#2838),
  // `keep` chosen when it is among them.
  const auto loadDialects = [this, dialect](const QString& keep) {
    QJsonArray dialects;
    try {
      dialects = query({{QStringLiteral("query"), QStringLiteral("cam_dialects")}})
                     .toObject()
                     .value(QStringLiteral("dialects"))
                     .toArray();
    } catch (const std::exception&) {
    }
    const QSignalBlocker blocker(dialect);
    dialect->clear();
    for (const QJsonValue& value : std::as_const(dialects)) {
      dialect->addItem(dialectLabel(value.toObject()), str(value.toObject(), "id"));
    }
    if (!keep.isEmpty()) {
      dialect->setCurrentIndex(std::max(0, dialect->findData(keep)));
    }
  };
  loadDialects(QString());
  dialect->setToolTip(tr("The controller the G-code is written for"));
  auto* saveAsMine = new QPushButton(tr("Save as My Post…"));
  saveAsMine->setObjectName(QStringLiteral("camPostSaveAsMyPost"));
  saveAsMine->setToolTip(tr("Copies the controller's post into a post of your own that updates never change"));
  auto* controllerRow = new QHBoxLayout;
  controllerRow->setContentsMargins(0, 0, 0, 0);
  controllerRow->addWidget(dialect, 1);
  controllerRow->addWidget(saveAsMine);
  form->addRow(tr("Controller"), controllerRow);
  auto* units = new QComboBox;
  units->setObjectName(QStringLiteral("camPostUnits"));
  units->addItem(tr("Millimeters"), QStringLiteral("millimetres"));
  units->addItem(tr("Inches"), QStringLiteral("inches"));
  form->addRow(tr("Units"), units);
  const auto defaults = [this, setups, dialect, units] {
    const QJsonObject json = m_snapshot.camSetup(setups->currentData().toInt());
    // A stored controller this MitCad or this design does not have stays
    // chosen as it is, never another in its place: the post refuses it in
    // words and nothing changes it (mitcad#2838).
    const QString stored = str(json, "effective_dialect");
    int index = dialect->findData(stored);
    if (index < 0 && !stored.isEmpty()) {
      dialect->addItem(tr("%1 (not available)").arg(stored), stored);
      index = dialect->count() - 1;
    }
    dialect->setCurrentIndex(std::max(0, index));
    units->setCurrentIndex(
        std::max(0, units->findData(str(json.value(QStringLiteral("post")).toObject(), "units"))));
  };
  defaults();
  connect(setups, &QComboBox::currentIndexChanged, &dialog, defaults);
  // Save as My Post (mitcad#2838): the chosen controller's post copied,
  // edited and kept in the design (and in the user's library, when there
  // is one); a post of your own chosen is edited as itself.
  connect(saveAsMine, &QPushButton::clicked, &dialog, [this, &dialog, dialect, loadDialects] {
    CamMachinesDialog::Host host;
    host.query = [this](const QJsonObject& asked) { return query(asked); };
    host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
    host.lastError = [this] { return m_lastError; };
    const QString controller =
        saveAsMyPost(&dialog, host, dialect->currentData().toString(), dialect->currentText());
    if (controller.isEmpty()) {
      return;
    }
    loadDialects(controller);
    showStatus(tr("Saved the post as %1. A machine writes with it once Machines and Tools… makes it its "
                  "controller.")
                   .arg(dialect->currentText()),
               NoticeLevel::Information);
  });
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
  // Operations after earlier ones left out (mitcad#2806): their toolpaths
  // follow what those cut, so they run only after them.
  if (earlier > 0) {
    auto* order = new QLabel(noticeLevelText(
        NoticeLevel::Warning,
        tr("Only these operations, after %n earlier operation(s) of the setup left out: their toolpaths follow "
           "what the earlier operations cut. Run those first, or post the whole setup.",
           nullptr, earlier)));
    order->setObjectName(QStringLiteral("camPostOrderNotice"));
    order->setWordWrap(true);
    order->setMargin(8);
    order->setAutoFillBackground(true);
    QPalette orderPalette = order->palette();
    orderPalette.setColor(QPalette::Window, noticeFill(NoticeLevel::Warning, orderPalette));
    order->setPalette(orderPalette);
    layout->addWidget(order);
  }
  layout->addWidget(notice);
  layout->addWidget(buttons);
  if (!operations.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM post dialog: operations %1, after %2 earlier operation(s) left out")
                             .arg(operationNames.join(QStringLiteral(", ")))
                             .arg(earlier);
  }
  qInfo().noquote() << QStringLiteral("CAM post dialog: the notice that CAM is highly experimental is shown");
  qInfo().noquote() << QStringLiteral("CAM post dialog: setup %1, %2, %3")
                           .arg(setups->currentText(), dialect->currentData().toString(), units->currentData().toString());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const int id = setups->currentData().toInt();
  // Generated toolpaths only (S4b): the ones it would post out of date or
  // not generated are named, Generate offered.
  if (!camToolpathsReady(tr("Post Process"), id, operations, false)) {
    return;
  }
  // The program's name in the messages: the setup's, or its operations'.
  const QString setupName = operations.isEmpty()
                                ? setups->currentText()
                                : tr("%1 of %2").arg(operationNames.join(QStringLiteral(", ")), setups->currentText());
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_post")},
                    {QStringLiteral("setup"), id},
                    {QStringLiteral("dialect"), dialect->currentData().toString()},
                    {QStringLiteral("units"), units->currentData().toString()}};
  if (!operations.isEmpty()) {
    QJsonArray ids;
    for (const int operation : operations) {
      ids.append(operation);
    }
    asked.insert(QStringLiteral("operations"), ids);
  }
  QJsonObject posted;
  try {
    posted = query(asked).toObject();
  } catch (const std::exception& e) {
    const QString error = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM post refused: %1").arg(error);
    sheetWarning(this, tr("Post Process"),
                 tr("Could not write the program of %1:\n%2").arg(setupName, modelMessage(userText(error))));
    return;
  }
  // A repeat post that writes the same program differently, from the same
  // toolpaths and choices (mitcad#2838): its changed lines first, written
  // only when asked to. A first post, the same program, and other
  // toolpaths or choices go on.
  const QJsonObject compare = posted.value(QStringLiteral("compare")).toObject();
  const QString compared = str(compare, "state");
  qInfo().noquote() << QStringLiteral("CAM post compared: %1").arg(compared);
  if (compared == QStringLiteral("post_changed") && !confirmChangedProgram(this, setupName, compare)) {
    showStatus(tr("Did not write the program of %1.").arg(setupName), NoticeLevel::Information);
    return;
  }
  const QString extension = str(posted, "extension");
  // The file named for the setup, and for its operation, or how many,
  // when some are posted (mitcad#2806).
  QString program = setups->currentText();
  if (operationNames.size() == 1) {
    program += QLatin1Char('-') + operationNames.first();
  } else if (!operationNames.isEmpty()) {
    program += QLatin1Char('-') + tr("%n operation(s)", nullptr, static_cast<int>(operationNames.size()));
  }
  const QString base = m_filePath.isEmpty() ? program : QFileInfo(m_filePath).completeBaseName() + QLatin1Char('-') + program;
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
  // What the next post compares with (mitcad#2838): only a program written,
  // and only the setup's whole program (some of its operations come
  // without a record, mitcad#2806).
  if (posted.contains(QStringLiteral("record"))) {
    QJsonObject record = posted.value(QStringLiteral("record")).toObject();
    record.insert(QStringLiteral("text"), text);
    record.insert(QStringLiteral("date"), QDate::currentDate().toString(Qt::ISODate));
    if (runModelCommand({{QStringLiteral("cmd"), QStringLiteral("cam_post_record")},
                         {QStringLiteral("setup"), id},
                         {QStringLiteral("record"), record}})) {
      qInfo().noquote() << QStringLiteral("CAM post recorded: setup %1").arg(id);
    } else {
      qWarning().noquote() << QStringLiteral("CAM post not recorded: %1").arg(m_lastError);
    }
  }
  // Manual G-code in it (mitcad#2506): the status says it was not checked.
  const int manual = static_cast<int>(posted.value(QStringLiteral("manual")).toArray().size());
  if (manual > 0) {
    qInfo().noquote() << QStringLiteral("CAM post: %1 manual G-code block(s), not simulated or read back").arg(manual);
    showStatus(tr("Wrote the program of %1 to %2. Its manual G-code is neither simulated nor read back.")
                   .arg(setupName, QDir::toNativeSeparators(path)),
               NoticeLevel::Information);
    return;
  }
  // Told apart from a post that writes differently: the toolpaths or the
  // posting choices changed since the program last posted.
  if (compared == QStringLiteral("toolpaths_changed")) {
    showStatus(tr("Wrote the program of %1 to %2. Its toolpaths changed since it was last posted.")
                   .arg(setupName, QDir::toNativeSeparators(path)),
               NoticeLevel::Information);
    return;
  }
  if (compared == QStringLiteral("choices_changed")) {
    showStatus(tr("Wrote the program of %1 to %2. Its controller, units or post settings changed since it was "
                  "last posted.")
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
  if (designOpen()) {
    readCribChanges(true);
    refreshScene();
  }
}

void MainWindow::openCamMachineLibrary() {
  CamMachinesDialog::Host host;
  host.lengthText = [this](double millimetres) { return cmd::lengthText(millimetres, *this); };
  host.projectFolder = projectFolder();
  host.library = QStringLiteral("user");
  // The open design's model where it can change; else (the empty Untitled
  // design a window starts with, as the print managers, mitcad#1135; a
  // sketch or a command open) one of the window's own that holds no
  // design, so that nothing of a design changes.
  std::shared_ptr<LibraryItemsHost> libraries;
  if (designOpen() && m_mode == Mode::Idle && !windowReadOnly()) {
    host.query = [this](const QJsonObject& asked) { return query(asked); };
    host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
    host.lastError = [this] { return m_lastError; };
  } else {
    libraries = std::make_shared<LibraryItemsHost>();
    libraries->setProjectFolder(host.projectFolder);
    host.query = [libraries](const QJsonObject& asked) { return libraries->model().query(asked); };
    host.run = [libraries](const QJsonObject& command, QJsonObject* result) {
      return libraries->runModelCommand(command, result);
    };
    host.lastError = [libraries] { return libraries->lastError(); };
    host.design = false;
  }
  // The Libraries window on its Machines tab (ML1).
  CamLibrariesDialog dialog(std::move(host), CamLibrariesDialog::Tab::Machines, this);
  qInfo().noquote() << QStringLiteral("CAM machine library opened: user%1")
                           .arg(libraries ? QStringLiteral(", without a design") : QString());
  prepareModal(&dialog);
  execDialog(&dialog);
  qInfo().noquote() << QStringLiteral("CAM machine library closed: user");
  if (designOpen()) {
    readCribChanges(true);
    refreshScene();
  }
}

// ML3: the Setup and operation panels' library picks. The design's model
// even while the panel is open (the picks are steps of their own).
QString MainWindow::pickCamLibraryMachine() {
  if (!designOpen() || windowReadOnly()) {
    return {};
  }
  campick::Host host;
  host.query = [this](const QJsonObject& asked) { return query(asked); };
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.lastError = [this] { return m_lastError; };
  host.lengthText = [this](double millimetres) { return cmd::lengthText(millimetres, *this); };
  host.projectFolder = projectFolder();
  const QJsonArray machines = camPanelData().value(QStringLiteral("machines")).toArray();
  return campick::machineFromLibrary(this, host, machines);
}

int MainWindow::pickCamLibraryTool(const QString& machine, const QString& type, const QString& side) {
  if (!designOpen() || windowReadOnly()) {
    return 0;
  }
  campick::Host host;
  host.query = [this](const QJsonObject& asked) { return query(asked); };
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.lastError = [this] { return m_lastError; };
  host.lengthText = [this](double millimetres) { return cmd::lengthText(millimetres, *this); };
  host.projectFolder = projectFolder();
  QJsonObject entry;
  try {
    for (const QJsonValue& value : query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                                       .toObject()
                                       .value(QStringLiteral("machines"))
                                       .toArray()) {
      if (str(value.toObject(), "id") == machine) {
        entry = value.toObject();
      }
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM pick tool: machines not read: %1").arg(QString::fromUtf8(e.what()));
  }
  if (entry.isEmpty()) {
    return 0;
  }
  const cam::Cutters cutters = cam::cuttersOf(type, side);
  return campick::toolFromLibrary(this, host, entry,
                                  [cutters](const QJsonObject& tool) { return cam::toolFits(tool, cutters); });
}

void MainWindow::editCamDesignMachine(const QString& machine) {
  if (!designOpen() || windowReadOnly()) {
    return;
  }
  CamMachinesDialog::Host host;
  host.lengthText = [this](double millimetres) { return cmd::lengthText(millimetres, *this); };
  host.projectFolder = projectFolder();
  host.query = [this](const QJsonObject& asked) { return query(asked); };
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.lastError = [this] { return m_lastError; };
  host.library = QString(); // This design
  CamLibrariesDialog dialog(std::move(host), CamLibrariesDialog::Tab::Machines, this);
  if (!machine.isEmpty() && dialog.designMachines() != nullptr) {
    dialog.designMachines()->selectMachine(machine);
  }
  qInfo().noquote() << QStringLiteral("CAM machine library opened: design machine %1").arg(machine);
  prepareModal(&dialog);
  execDialog(&dialog);
  qInfo().noquote() << QStringLiteral("CAM machine library closed: design machine");
  readCribChanges(true);
  refreshScene();
}

void MainWindow::openCamToolLibrary(const QString& machine, bool update) {
  CamMachinesDialog::Host host;
  host.lengthText = [this](double millimetres) { return cmd::lengthText(millimetres, *this); };
  host.projectFolder = projectFolder();
  // As Machine Library…: the open design's model where it can change, else
  // one of the window's own holding no design (no This Design then).
  std::shared_ptr<LibraryItemsHost> libraries;
  if (designOpen() && m_mode == Mode::Idle && !windowReadOnly()) {
    host.query = [this](const QJsonObject& asked) { return query(asked); };
    host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
    host.lastError = [this] { return m_lastError; };
  } else {
    libraries = std::make_shared<LibraryItemsHost>();
    libraries->setProjectFolder(host.projectFolder);
    host.query = [libraries](const QJsonObject& asked) { return libraries->model().query(asked); };
    host.run = [libraries](const QJsonObject& command, QJsonObject* result) {
      return libraries->runModelCommand(command, result);
    };
    host.lastError = [libraries] { return libraries->lastError(); };
    host.design = false;
  }
  // The Libraries window on its Tools tab (ML1).
  CamLibrariesDialog dialog(std::move(host), CamLibrariesDialog::Tab::Tools, this);
  qInfo().noquote() << QStringLiteral("CAM tool library opened%1")
                           .arg(libraries ? QStringLiteral(": without a design") : QString());
  if (!machine.isEmpty() && !libraries) {
    dialog.toolLibrary()->showDesignMachine(machine, update);
  }
  prepareModal(&dialog);
  execDialog(&dialog);
  qInfo().noquote() << QStringLiteral("CAM tool library closed");
  // A crib or the design's tools may have changed.
  if (designOpen()) {
    readCribChanges(true);
    refreshScene();
  }
}

} // namespace mitcad
