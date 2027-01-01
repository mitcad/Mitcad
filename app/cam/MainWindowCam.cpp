// SPDX-License-Identifier: MIT
// CAM in the application (mitcad#1013, docs/cam.md "UI", app/COMMANDS.md
// "The CNC group"): the Make tab's CNC group and what it drives.
//
//   - New Setup and the operations' panels (Facing, Contour, Pocket,
//     Adaptive Clearing, Rest Machining, Drill; 3D Roughing, Raster
//     Finishing, Waterline Finishing, Horizontal Finishing, Round Finishing on the
//     bodies' surfaces): application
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
#include "CamDeburrPanel.hpp"
#include "CamHolePlanDialog.hpp"
#include "CamStockMaterials.hpp"
#include "CamTemplateDialog.hpp"
#include "CamTexturePanel.hpp"
#include "CamThreadMillPanel.hpp"
#include "CamTracePanel.hpp"
#include "../framework/Json.hpp"
#include "../report/ReportCenter.hpp"

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <initializer_list>
#include <memory>
#include <limits>
#include <optional>
#include <tuple>
#include <utility>
#include <vector>

#include <QBuffer>
#include <QCheckBox>
#include <QColor>
#include <QImage>
#include <QUrl>
#include <QCursor>
#include <QMenu>
#include <QSettings>
#include <QComboBox>
#include <QSet>
#include <QCoreApplication>
#include <QDate>
#include <QDialogButtonBox>
#include <QDir>
#include <QElapsedTimer>
#include <QFileInfo>
#include <QFontDatabase>
#include <QFormLayout>
#include <QFrame>
#include <QHash>
#include <QHBoxLayout>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QLocale>
#include <QMessageBox>
#include <QPalette>
#include <QPlainTextEdit>
#include <QPushButton>
#include <QRegularExpression>
#include <QSaveFile>
#include <QScopedValueRollback>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QStringList>
#include <QVBoxLayout>
#include <QTimer>
#include <QWidget>
#include <QtLogging>
#include <QtMath>

#include "../browser/BrowserController.hpp"
#include "../commands/CommandSupport.hpp"
#include "../commands/FontInput.hpp"
#include "../commands/SketchNormal.hpp"
#include "../framework/Appearances.hpp"
#include "../framework/Command.hpp"
#include "../framework/CommandRegistry.hpp"
#include "../framework/CommandSession.hpp"
#include "../framework/DesignWindows.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FitToScreen.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/ModelWorker.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/NoticePlaces.hpp"
#include "../framework/PanelDefaults.hpp"
#include "../framework/PickerComboBox.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "../print/PrintItemsHost.hpp"
#include "../sketch/FontFiles.hpp"
#include "CamMachinesDialog.hpp"
#include "CamLibrariesDialog.hpp"
#include "CamSavePlace.hpp"
#include "CamLibraryPick.hpp"
#include "CamToolLibraryDialog.hpp"
#include "CamFeedColor.hpp"
#include "CamHoles.hpp"
#include "CamOperationSections.hpp"
#include "CamPanelTabs.hpp"
#include "CamPatterns.hpp"
#include "CamManualCode.hpp"
#include "CamMessages.hpp"
#include "CamProgramUnits.hpp"
#include "CamPlayerDock.hpp"
#include "CamSimulateDialog.hpp"
#include "CamSheetPictures.hpp"
#include "CamStock.hpp"
#include "CamEdgeFill.hpp"
#include "CamTabPositions.hpp"
#include "CamTable.hpp"
#include "CamToolFit.hpp"
#include "CamToolpaths.hpp"
#include "CamUnitTexts.hpp"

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
    QT_TRANSLATE_NOOP("Choice", "Slots only"),
    QT_TRANSLATE_NOOP("Choice", "By engagement"),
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
    // Waterline Finishing's Descent (mitcad#6016).
    QT_TRANSLATE_NOOP("Choice", "Constant Z"),
    // A setup's Stock Material (mitcad#4008, mitcad#7215).
    QT_TRANSLATE_NOOP("Choice", "Not given"),
    QT_TRANSLATE_NOOP("Choice", "From Body"),
    // Drill's Selection Mode and Cycle Type.
    QT_TRANSLATE_NOOP("Choice", "Selected Holes"),
    QT_TRANSLATE_NOOP("Choice", "Same Diameter"),
    QT_TRANSLATE_NOOP("Choice", "Diameter Range"),
    QT_TRANSLATE_NOOP("Choice", "Same Thread"),
    QT_TRANSLATE_NOOP("Choice", "Auto"),
    QT_TRANSLATE_NOOP("Choice", "Drilling"),
    QT_TRANSLATE_NOOP("Choice", "Drilling - Rapid Out"),
    QT_TRANSLATE_NOOP("Choice", "Spot Drilling"),
    QT_TRANSLATE_NOOP("Choice", "Counterboring - Dwell and Rapid Out"),
    QT_TRANSLATE_NOOP("Choice", "Chip Breaking - Partial Retract"),
    QT_TRANSLATE_NOOP("Choice", "Deep Drilling - Full Retract"),
    QT_TRANSLATE_NOOP("Choice", "% of Tool Diameter"),
    QT_TRANSLATE_NOOP("Choice", "Full Slot"),
    QT_TRANSLATE_NOOP("Choice", "Step Down"),
    QT_TRANSLATE_NOOP("Choice", "Tapping"),
    QT_TRANSLATE_NOOP("Choice", "Reaming - Feed Out"),
    QT_TRANSLATE_NOOP("Choice", "Boring - Dwell and Feed Out"),
    QT_TRANSLATE_NOOP("Choice", "Stop Boring - Rapid Out, Spindle Turning"),
    // Drill's Hole Order; Facing's Direction; the Setup's stock and work zero.
    QT_TRANSLATE_NOOP("Choice", "Nearest First"),
    QT_TRANSLATE_NOOP("Choice", "In Rows"),
    QT_TRANSLATE_NOOP("Choice", "As Picked"),
    QT_TRANSLATE_NOOP("Choice", "Along the Long Side"),
    QT_TRANSLATE_NOOP("Choice", "Fixed size"),
    QT_TRANSLATE_NOOP("Choice", "Round bar"),
    QT_TRANSLATE_NOOP("Choice", "Along Z (upright)"),
    QT_TRANSLATE_NOOP("Choice", "Box point"),
    QT_TRANSLATE_NOOP("Choice", "Stock and model"),
    QT_TRANSLATE_NOOP("Choice", "Stock only"),
    QT_TRANSLATE_NOOP("Choice", "Model only"),
    // A Contour's Tab Layout (GitHub #1770).
    QT_TRANSLATE_NOOP("Choice", "By Count"),
    QT_TRANSLATE_NOOP("Choice", "By Spacing"),
    // Tabs where they are clicked, and their shape (mitcad#6197).
    QT_TRANSLATE_NOOP("Choice", "At Positions"),
    QT_TRANSLATE_NOOP("Choice", "Flat"),
    QT_TRANSLATE_NOOP("Choice", "Triangular"),
    // A V-Carve's typed text's alignment (mitcad#5836).
    QT_TRANSLATE_NOOP("Choice", "Left"),
    QT_TRANSLATE_NOOP("Choice", "Center"),
    QT_TRANSLATE_NOOP("Choice", "Right"),
    QT_TRANSLATE_NOOP("Choice", "Baseline"),
    QT_TRANSLATE_NOOP("Choice", "Bottom"),
    QT_TRANSLATE_NOOP("Choice", "Middle"),
    QT_TRANSLATE_NOOP("Choice", "Top"),
    // Round Finishing's Pattern and Pass Order (mitcad#6017).
    QT_TRANSLATE_NOOP("Choice", "Spiral"),
    QT_TRANSLATE_NOOP("Choice", "Radial"),
    QT_TRANSLATE_NOOP("Choice", "Inside Out"),
    QT_TRANSLATE_NOOP("Choice", "Outside In"),
    // Slope Finishing's areas, order and shallow passes.
    QT_TRANSLATE_NOOP("Choice", "Steep and Shallow"),
    QT_TRANSLATE_NOOP("Choice", "Steep Only"),
    QT_TRANSLATE_NOOP("Choice", "Shallow Only"),
    QT_TRANSLATE_NOOP("Choice", "Top First"),
    QT_TRANSLATE_NOOP("Choice", "Steep First"),
    QT_TRANSLATE_NOOP("Choice", "Shallow First"),
    QT_TRANSLATE_NOOP("Choice", "Scallop"),
    QT_TRANSLATE_NOOP("Choice", "Parallel"),
    // A 3D operation's Tool Containment.
    QT_TRANSLATE_NOOP("Choice", "Tool Inside Boundary"),
    QT_TRANSLATE_NOOP("Choice", "Tool Center on Boundary"),
    QT_TRANSLATE_NOOP("Choice", "Tool Outside Boundary"),
    // An Inlay's Half and Walls (mitcad#8015).
    QT_TRANSLATE_NOOP("Choice", "Pocket"),
    QT_TRANSLATE_NOOP("Choice", "Piece"),
    QT_TRANSLATE_NOOP("Choice", "Sloping"),
};

namespace mitcad {
namespace {

using Choices = QVector<QPair<QString, QString>>;

// A choice that stands for no machine, and for the machine's controller.
const QString kNoMachine = QStringLiteral("__none");
// A new setup's Stock Material picked by hand: it no longer follows the
// bodies picked (mitcad#7215).
const QString kStockPicked = QStringLiteral("stock_material_picked");
const QString kMachineDialect = QStringLiteral("__machine");
// The Machine and Tool lists' last entries (ML3): a library machine or a
// standard library's tool picked, then chosen; never kept as a choice.
const QString kFromMachineLibrary = QStringLiteral("__from_machine_library");
const QString kFromToolLibrary = QStringLiteral("__from_tool_library");
const QString kWorkZeroMachinePosition = QStringLiteral("work_zero_machine_position");
const QString kUseClampHeight = QStringLiteral("use_clamp_height");
const QString kMachineX = QStringLiteral("machine_x");
const QString kMachineY = QStringLiteral("machine_y");
const QString kMachineZ = QStringLiteral("machine_z");
// After an axis's id: its text as Edit Setup first showed it (mitcad#6495).
const QString kShownPosition = QStringLiteral("_shown");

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
    // V-Carve (mitcad#5828).
    {"v_carve", "cnc-v-carve"},
    // Both halves of an inlay (mitcad#8015).
    {"inlay", "cnc-inlay"},
    // Short seeded strokes over an area, or along curves (GitHub #2036).
    {"texture", "cnc-texture"},
    // The tool along lines: on them, or beside them.
    {"trace", "cnc-trace"},
    // V-Carve Clearance (mitcad#5844): added by the V-Carve panel's
    // Clearance Tools, its own panel opened from the Browser.
    {"v_carve_clearance", "cnc-pocket"},
    // Round holes milled to size down a helix (mitcad#6014).
    {"helical_bore", "cnc-helical-bore"},
    // Threads in holes and on bosses, with a thread mill down a helix.
    {"thread_mill", "cnc-thread-mill"},
    // 3-axis machining of the bodies' surfaces (mitcad#1013, phase 3).
    {"roughing_3d", "cnc-roughing-3d"}, {"raster_finish", "cnc-raster"}, {"waterline_finish", "cnc-waterline"},
    // The level areas, each at its own height (mitcad#6015).
    {"horizontal_finish", "cnc-horizontal"},
    // Spiral and Radial finishing of round shapes (mitcad#6017).
    {"round_finish", "cnc-round"},
    // Loops on the shallow ground and levels round the walls in one.
    {"slope_finish", "cnc-slope"},
    // A chamfer mill along every sharp edge of the bodies.
    {"deburr", "cnc-deburr"},
};

QString operationName(const QString& type) {
  if (type == QStringLiteral("facing")) return MainWindow::tr("Facing");
  if (type == QStringLiteral("contour")) return MainWindow::tr("Contour");
  if (type == QStringLiteral("chamfer_2d")) return MainWindow::tr("2D Chamfer");
  if (type == QStringLiteral("v_carve")) return MainWindow::tr("V-Carve");
  if (type == QStringLiteral("inlay")) return MainWindow::tr("Inlay");
  if (type == QStringLiteral("trace")) return MainWindow::tr("Trace");
  if (type == QStringLiteral("texture")) return MainWindow::tr("Texture");
  if (type == QStringLiteral("v_carve_clearance")) return MainWindow::tr("V-Carve Clearance");
  if (type == QStringLiteral("pocket")) return MainWindow::tr("Pocket");
  if (type == QStringLiteral("adaptive")) return MainWindow::tr("Adaptive Clearing");
  if (type == QStringLiteral("rest")) return MainWindow::tr("Rest Machining");
  if (type == QStringLiteral("roughing_3d")) return MainWindow::tr("3D Roughing");
  if (type == QStringLiteral("raster_finish")) return MainWindow::tr("Raster Finishing");
  if (type == QStringLiteral("waterline_finish")) return MainWindow::tr("Waterline Finishing");
  if (type == QStringLiteral("horizontal_finish")) return MainWindow::tr("Horizontal Finishing");
  if (type == QStringLiteral("helical_bore")) return MainWindow::tr("Helical Bore");
  if (type == QStringLiteral("thread_mill")) return MainWindow::tr("Thread Milling");
  if (type == QStringLiteral("round_finish")) return MainWindow::tr("Round Finishing");
  if (type == QStringLiteral("slope_finish")) return MainWindow::tr("Slope Finishing");
  if (type == QStringLiteral("deburr")) return MainWindow::tr("Deburr");
  return MainWindow::tr("Drill");
}

QString operationTooltip(const QString& type) {
  if (type == QStringLiteral("facing")) return MainWindow::tr("Adds rows that face the stock's top flat");
  if (type == QStringLiteral("contour"))
    return MainWindow::tr("Adds a cut along outlines: outside, inside or on the line");
  if (type == QStringLiteral("chamfer_2d"))
    return MainWindow::tr("Adds a chamfer along the top edges of walls with a chamfer mill");
  if (type == QStringLiteral("v_carve"))
    return MainWindow::tr("Adds a V-bit cut along the middle of closed outlines, as deep as they are wide");
  if (type == QStringLiteral("inlay"))
    return MainWindow::tr("Adds the pocket or the matching piece of an inlay, both from the same closed outlines");
  if (type == QStringLiteral("texture"))
    return MainWindow::tr("Adds many short strokes of a ball end mill or a V-bit that scoop an area into a texture");
  if (type == QStringLiteral("trace"))
    return MainWindow::tr("Adds a cut along lines, open or closed: engraving, single-line text, narrow slots");
  if (type == QStringLiteral("v_carve_clearance"))
    return MainWindow::tr("Clears a V-Carve's flat floor with an end mill before its V-bit");
  if (type == QStringLiteral("pocket")) return MainWindow::tr("Adds offset loops that clear an area with its islands");
  if (type == QStringLiteral("adaptive")) return MainWindow::tr("Adds clearing that keeps the tool's engagement even");
  if (type == QStringLiteral("rest")) return MainWindow::tr("Adds clearing of what earlier cutting left in an area");
  if (type == QStringLiteral("roughing_3d"))
    return MainWindow::tr("Adds clearing of the stock round the bodies, level by level");
  if (type == QStringLiteral("raster_finish"))
    return MainWindow::tr("Adds parallel finishing passes over the bodies' surfaces");
  if (type == QStringLiteral("waterline_finish"))
    return MainWindow::tr("Adds finishing passes round the bodies' steep walls, level by level");
  if (type == QStringLiteral("horizontal_finish"))
    return MainWindow::tr("Adds finishing passes over the bodies' level areas, each at its own height");
  if (type == QStringLiteral("helical_bore"))
    return MainWindow::tr("Adds round holes milled to size down a helix with an end mill");
  if (type == QStringLiteral("thread_mill"))
    return MainWindow::tr("Adds threads in drilled holes or on bosses, cut with a thread mill");
  if (type == QStringLiteral("round_finish"))
    return MainWindow::tr("Adds a finishing spiral or passes along radii over round surfaces");
  if (type == QStringLiteral("slope_finish"))
    return MainWindow::tr("Adds level passes round the steep surfaces and loops over the shallow ones, in one operation");
  if (type == QStringLiteral("deburr"))
    return MainWindow::tr("Breaks the bodies' sharp edges, level or sloping, with a chamfer mill");
  return MainWindow::tr("Adds holes at points, in one go or in pecks");
}

QString commandOf(const QString& type) { return QStringLiteral("make.cam_") + type; }

bool clears(const QString& type) {
  return type == QStringLiteral("pocket") || type == QStringLiteral("adaptive") || type == QStringLiteral("rest");
}

// The operations that take holes, each pick a point: Drill, Helical Bore
// (mitcad#6014) and Thread Milling.
bool takesHoles(const QString& type) {
  return type == QStringLiteral("drill") || type == QStringLiteral("helical_bore") ||
         type == QStringLiteral("thread_mill");
}

// The operations whose entry is the Ramp section (GitHub #1254): Ramp
// Type (Plunge, Zig-Zag, Helix), Ramping Angle and Helical Ramp Diameter.
// The Contour and Rest Machining keep Entry, Ramp Angle, Helix Radius and
// Helix Angle. A V-Carve Clearance pockets: the Ramp section (mitcad#5844).
bool rampSection(const QString& type) {
  return type == QStringLiteral("pocket") || type == QStringLiteral("adaptive") ||
         type == QStringLiteral("roughing_3d") || type == QStringLiteral("v_carve_clearance");
}

// The 3-axis operations: they machine the bodies' surfaces (the model's
// `body` inputs) within a boundary of faces or profiles.
bool machinesSurfaces(const QString& type) {
  return type == QStringLiteral("roughing_3d") || type == QStringLiteral("raster_finish") ||
         type == QStringLiteral("waterline_finish") || type == QStringLiteral("horizontal_finish") ||
         type == QStringLiteral("round_finish") || type == QStringLiteral("slope_finish");
}

// The operations whose walls and floors keep a stock to leave of their
// own (Radial (wall) and Axial (floor) Stock to Leave); Raster,
// Waterline and Round Finishing leave theirs all round (mitcad#6015).
bool leavesFloors(const QString& type) {
  return type == QStringLiteral("contour") || clears(type) || type == QStringLiteral("roughing_3d") ||
         type == QStringLiteral("horizontal_finish") || type == QStringLiteral("helical_bore");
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

// V-Carve Clearance (mitcad#5844): the V-Carves and Inlays of the panel's
// setup a clearance may clear for.
Choices vcarveChoices(const CommandState& state) {
  Choices choices;
  for (const QJsonValue& value :
       setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()).value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = value.toObject();
    const QString kind = str(op.value(QStringLiteral("kind")).toObject(), "type");
    if (kind == QStringLiteral("v_carve") || kind == QStringLiteral("inlay")) {
      choices.append(qMakePair(QString::number(idOf(op)), str(op, "name")));
    }
  }
  return choices;
}

// A V-Carve Clearance's V-Carve kept when its setup has it, else the
// setup's last V-Carve (none: empty).
void recheckVCarveOf(CommandState& state) {
  const Choices choices = vcarveChoices(state);
  const QString chosen = state.choice(QStringLiteral("vcarve_of"));
  if (std::any_of(choices.begin(), choices.end(), [&chosen](const auto& c) { return c.first == chosen; })) {
    return;
  }
  state.setChoice(QStringLiteral("vcarve_of"), choices.isEmpty() ? QString() : choices.last().first);
}

// Whether an Inlay's walls are straight (mitcad#8015); no other operation
// has the choice.
bool straightInlay(const CommandState& state) {
  return state.choice(QStringLiteral("inlay_walls")) == QStringLiteral("straight");
}

// What of the panel's choices says which cutters an operation takes besides
// its kind (cam::cuttersOf): a contour's Side, an Inlay's Walls.
QString cutterSide(const CommandState& state, const QString& type) {
  return state.choice(type == QStringLiteral("inlay") ? QStringLiteral("inlay_walls") : QStringLiteral("side"));
}

// The V-Carve panel's Clearance Tools (mitcad#5844): a check per flat end
// mill of the setup's machine, largest first (cam::clearanceMills), in
// rows `vcarve_clear_1` and on; a machine's first kClearanceRows.
constexpr int kClearanceRows = 12;

QString clearanceRow(int index) { return QStringLiteral("vcarve_clear_%1").arg(index + 1); }

QJsonArray clearanceMillsOf(const CommandState& state) {
  return cam::clearanceMills(toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt()));
}

// The end mill the model offers for a pointed V-bit's flat floor
// (`vcarve_clearance_tool`), as the V-Carve panel's note about the ridges
// last read it: its number (0: none), its Clearance Tools row and label.
struct VCarveClearanceOffer {
  int tool = 0;
  int row = 0;
  QString label;
};

// The tools ticked in the Clearance Tools, largest first (their numbers).
QList<int> tickedClearanceTools(const CommandState& state) {
  const QJsonArray mills = clearanceMillsOf(state);
  QList<int> ticked;
  for (int i = 0; i < kClearanceRows && i < mills.size(); ++i) {
    if (state.checked(clearanceRow(i))) {
      ticked << mills.at(i).toObject().value(QStringLiteral("number")).toInt();
    }
  }
  return ticked;
}

// The Clearance Tools ticked as the V-Carve edited has them in its setup
// (its V-Carve Clearances' tools); none for a new V-Carve or in another
// setup.
void loadClearanceTicks(CommandState& state) {
  const int setupId = state.choice(QStringLiteral("setup")).toInt();
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  QSet<int> tools;
  if (!edited.isEmpty() && edited.value(QStringLiteral("setup_id")).toInt() == setupId) {
    for (const QJsonValue& value : setupOf(camData(state), setupId).value(QStringLiteral("operations")).toArray()) {
      if (cam::clearsFor(value.toObject(), idOf(edited))) {
        tools.insert(value.toObject().value(QStringLiteral("tool")).toInt());
      }
    }
  }
  const QJsonArray mills = clearanceMillsOf(state);
  for (int i = 0; i < kClearanceRows; ++i) {
    state.setChecked(clearanceRow(i), i < mills.size() &&
                                          tools.contains(mills.at(i).toObject().value(QStringLiteral("number")).toInt()));
  }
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
  const cam::Cutters cutters = cam::cuttersOf(type, cutterSide(state, type));
  Choices choices;
  const QJsonArray tools = toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  // The tools the setup's operations already cut with first, then the
  // machine's others (idea C7): the next op mostly takes one of them.
  QSet<int> used;
  for (const QJsonValue& op :
       setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()).value(QStringLiteral("operations")).toArray()) {
    used.insert(op.toObject().value(QStringLiteral("tool")).toInt());
  }
  QList<QPair<QString, QString>> first;
  QList<QPair<QString, QString>> others;
  for (const QJsonValue& value : cam::offeredTools(tools, cutters, current)) {
    const int number = value.toObject().value(QStringLiteral("number")).toInt();
    (used.contains(number) ? first : others).append(qMakePair(QString::number(number), toolLabel(value.toObject())));
  }
  choices.append(first);
  if (!first.isEmpty() && !others.isEmpty()) {
    choices.append(qMakePair(choiceSeparatorPrefix() + QStringLiteral("used"), QString()));
  }
  choices.append(others);
  // A setup on a machine: a tool of the standard libraries added to it.
  if (!str(setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()), "machine").isEmpty()) {
    choices.append(qMakePair(choiceSeparatorPrefix() + QStringLiteral("library"), QString()));
    choices.append(qMakePair(kFromToolLibrary, QCoreApplication::translate("Choice", "From Tool Library…")));
  }
  return choices;
}

// Whether an operation panel's chosen tool is one its generator takes on
// the setup's machine.
// The kind of the panel's tool ("tap", "reamer", ...); empty without one.
QString chosenToolKind(const CommandState& state) {
  const QString chosen = state.choice(QStringLiteral("tool"));
  if (chosen.isEmpty()) {
    return {};
  }
  const QJsonObject tool =
      cam::toolOf(toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt()), chosen.toInt());
  return tool.value(QStringLiteral("shape")).toObject().value(QStringLiteral("kind")).toString();
}

// Whether the panel's tool is a tap (H2b: a drilling with it taps).
bool chosenToolIsTap(const CommandState& state) { return chosenToolKind(state) == QStringLiteral("tap"); }

// Whether the drilling checks the hole was drilled first (H3): a tap's
// does; a reamer or a boring head is not checked.
bool chosenToolNeedsHole(const CommandState& state) { return chosenToolIsTap(state); }

// Whether the drilling taps (H2b): Tapping, or Auto with a tap.
bool drillTaps(const CommandState& state) {
  const QString cycle = state.choice(QStringLiteral("drill_cycle"));
  return cycle == QStringLiteral("tapping") || (cycle == QStringLiteral("auto") && chosenToolIsTap(state));
}

bool chosenToolFits(const CommandState& state, const QString& type) {
  const QString chosen = state.choice(QStringLiteral("tool"));
  if (chosen.isEmpty()) {
    return false;
  }
  const QJsonObject tool =
      cam::toolOf(toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt()), chosen.toInt());
  return !tool.isEmpty() && cam::toolFits(tool, cam::cuttersOf(type, cutterSide(state, type)));
}

// Why an operation panel's tool cannot be used (mitcad#2590): the machine
// has no tool the operation takes, or the one chosen is not one of them;
// empty when it fits (Drill takes any).
QString toolProblem(const CommandState& state, const QString& type) {
  const QString side = cutterSide(state, type);
  const cam::Cutters cutters = cam::cuttersOf(type, side);
  const QJsonArray tools = toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  const QString chosen = state.choice(QStringLiteral("tool"));
  if (tools.isEmpty()) {
    return MainWindow::tr("The setup's machine has no tools yet: add them with Machines and Tools….");
  }
  if (cutters == cam::Cutters::Any) {
    return chosen.isEmpty() ? MainWindow::tr("Choose a tool of the setup's machine.") : QString();
  }
  const bool inlay = type == QStringLiteral("inlay");
  if (cam::defaultTool(tools, type, side).isEmpty()) {
    if (inlay) {
      return cutters == cam::Cutters::FlatEndMill
                 ? MainWindow::tr("The setup's machine has no flat end mill for an Inlay's straight walls: add one with "
                                  "Machines and Tools….")
                 : MainWindow::tr("The setup's machine has no engraving cutter or chamfer mill for an Inlay's sloping "
                                  "walls: add one with Machines and Tools….");
    }
    switch (cutters) {
    case cam::Cutters::EndMillOrVBit:
      return MainWindow::tr("The setup's machine has no flat or bull nose end mill, engraving cutter or chamfer "
                            "mill for this contour: add one with Machines and Tools….");
    case cam::Cutters::Finishing:
      return MainWindow::tr("The setup's machine has no flat, ball or bull nose end mill for this operation: add "
                            "one with Machines and Tools….");
    case cam::Cutters::Surfacing:
      return MainWindow::tr("The setup's machine has no flat, ball or bull nose end mill and no tapered mill with a "
                            "ball tip for this operation: add one with Machines and Tools….");
    case cam::Cutters::Roughing:
      return MainWindow::tr("The setup's machine has no flat or bull nose end mill and no tapered mill with a ball "
                            "tip for this operation: add one with Machines and Tools….");
    case cam::Cutters::Deburring:
      return MainWindow::tr("The setup's machine has no chamfer mill, engraving cutter, ball end mill, "
                            "lollipop mill or dovetail mill for a Deburr: add one with Machines and Tools….");
    case cam::Cutters::VBit:
      return MainWindow::tr("The setup's machine has no chamfer mill or engraving cutter for a 2D Chamfer: add one "
                            "with Machines and Tools….");
    case cam::Cutters::Engraver:
      return MainWindow::tr("The setup's machine has no engraving cutter or chamfer mill for a V-Carve: add one "
                            "with Machines and Tools….");
    case cam::Cutters::FlatEndMill:
      return MainWindow::tr("The setup's machine has no flat end mill for a V-Carve Clearance: add one with "
                            "Machines and Tools….");
    case cam::Cutters::ThreadMill:
      return MainWindow::tr("The setup's machine has no thread mill for Thread Milling: add one with Machines and "
                            "Tools….");
    case cam::Cutters::Tracing:
      return MainWindow::tr("The setup's machine has no end mill, engraving cutter or chamfer mill for a Trace: add "
                            "one with Machines and Tools….");
    case cam::Cutters::Texturing:
      return MainWindow::tr("The setup's machine has no ball end mill, engraving cutter or chamfer mill for a Texture: "
                            "add one with Machines and Tools….");
    case cam::Cutters::Facing:
      return MainWindow::tr("The setup's machine has no flat or bull nose end mill and no face mill for this "
                            "operation: add one with Machines and Tools….");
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
  if (inlay) {
    return cutters == cam::Cutters::FlatEndMill
               ? MainWindow::tr("An Inlay's straight walls are cut with a flat end mill: choose one as the Tool.")
               : MainWindow::tr("An Inlay's sloping walls are cut with an engraving cutter or a chamfer mill: choose one "
                                "as the Tool.");
  }
  switch (cutters) {
  case cam::Cutters::EndMillOrVBit:
    return MainWindow::tr("On the line, a contour cuts with a flat or bull nose end mill, an engraving cutter or a "
                          "chamfer mill: choose one as the Tool.");
  case cam::Cutters::Finishing:
    return MainWindow::tr("This operation cuts with a flat, ball or bull nose end mill: choose one as the Tool.");
  case cam::Cutters::Surfacing:
    return MainWindow::tr("This operation cuts with a flat, ball or bull nose end mill or a tapered mill with a ball "
                          "tip: choose one as the Tool.");
  case cam::Cutters::Roughing:
    return MainWindow::tr("This operation cuts with a flat or bull nose end mill or a tapered mill with a ball tip: "
                          "choose one as the Tool.");
  case cam::Cutters::Deburring:
    return MainWindow::tr("A Deburr cuts with a chamfer mill, an engraving cutter or a ball end mill, and from below "
                          "with a lollipop or a dovetail mill: choose one as the Tool.");
  case cam::Cutters::VBit:
    return MainWindow::tr("A 2D Chamfer cuts with a chamfer mill or an engraving cutter: choose one as the Tool.");
  case cam::Cutters::Engraver:
    return MainWindow::tr("A V-Carve cuts with an engraving cutter or a chamfer mill: choose one as the Tool.");
  case cam::Cutters::FlatEndMill:
    return MainWindow::tr("A V-Carve Clearance cuts with a flat end mill: choose one as the Tool.");
  case cam::Cutters::ThreadMill:
    return MainWindow::tr("Thread Milling cuts with a thread mill: choose one as the Tool.");
  case cam::Cutters::Tracing:
    return MainWindow::tr("A Trace cuts with an end mill, an engraving cutter or a chamfer mill: choose one as the "
                          "Tool.");
  case cam::Cutters::Texturing:
    return MainWindow::tr("A Texture cuts with a ball end mill, an engraving cutter or a chamfer mill: choose one as "
                          "the Tool.");
  case cam::Cutters::Facing:
    return MainWindow::tr("This operation cuts with a flat or bull nose end mill or a face mill: choose one as the "
                          "Tool.");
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

// New Setup's made default Controller (right-click > Make Default,
// mitcad#6328). The session looks for it before `init` has read the
// dialects, when only the machine's controller is offered, so `init` takes
// it here. Empty when none is made, when the design does not offer it (a
// post of another design's own), and when it does not write for the panel's
// kind of machine: a mill's program is no lathe's.
QString madeDialect(const CommandState& state, const QString& command) {
  if (!panelDefaultsUsed()) {
    return {};
  }
  const QString made = madeDefault(command, QStringLiteral("dialect"));
  for (const QJsonValue& value : camData(state).value(QStringLiteral("dialects")).toArray()) {
    const QJsonObject dialect = value.toObject();
    if (str(dialect, "id") != made) {
      continue;
    }
    const bool turning = dialect.value(QStringLiteral("lathe")).toBool();
    return (turning ? onMillingMachine(state) : onLatheMachine(state)) ? QString() : made;
  }
  return {};
}

// New Setup's made default Program Units (mitcad#6328), empty when none is
// made: `init` starts them from the design's unit otherwise.
QString madeProgramUnits(const QString& command) {
  const QString made = panelDefaultsUsed() ? madeDefault(command, QStringLiteral("units")) : QString();
  return made == QStringLiteral("inches") || made == QStringLiteral("millimetres") ? made : QString();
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

// Whether an adaptive clearing's Rest Machining is ticked (a mill setup's).
bool restMachining(const CommandState& state) {
  return state.checked(QStringLiteral("rest_machining")) && !setupOnLathe(state);
}

// Whether the operation clears adaptively: Adaptive Clearing, or 3D Roughing
// with its Adaptive Clearing tick, which take the same settings.
bool clearsAdaptively(const CommandState& state, const QString& type) {
  return type == QStringLiteral("adaptive") ||
         (type == QStringLiteral("roughing_3d") && state.checked(QStringLiteral("adaptive")));
}

// Whether an operation of this type is left to compute later by Finish
// unless told otherwise (idea C3, OperationKind::heavy in the model).
bool heavyOperation(const QString& type) {
  return type == QStringLiteral("adaptive") || type == QStringLiteral("rest") ||
         type == QStringLiteral("roughing_3d") || type == QStringLiteral("raster_finish") ||
         type == QStringLiteral("waterline_finish") || type == QStringLiteral("horizontal_finish") ||
         type == QStringLiteral("round_finish") || type == QStringLiteral("slope_finish");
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
    case ValueKind::Ratio:
      state.setText(id, cam::shortNumber(value.toDouble()));
      break;
    }
  }
}

// A value input filled by another input's reaction: without a value, so that
// the session evaluates the new text. With the old one left in place the model
// would go on getting the old expression.
void fillValue(CommandState& state, const QString& id, const QString& text) {
  state.setText(id, text);
  state.setValue(id, std::numeric_limits<double>::quiet_NaN());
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
    } else if (isSketchText(item) && isSketchTextId(item.name)) {
      // A whole sketch text (a V-Carve's, mitcad#5828): the profile of
      // all its letters, `r{t3}`, whatever its words become.
      inputs.append(withOccurrence(
          QJsonObject{{QStringLiteral("kind"), QStringLiteral("region")},
                      {QStringLiteral("sketch"), item.owner},
                      {QStringLiteral("region"), QStringLiteral("r{%1}").arg(item.name)}},
          item.occurrence));
    } else if (item.kind == SelectKind::Sketch) {
      // A whole sketch (a V-Carve's, mitcad#5836): all its closed areas,
      // whatever its curves become.
      inputs.append(withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("sketch")},
                                               {QStringLiteral("sketch"), item.owner}},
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

// The inputs of a Helical Bore's picks (mitcad#6014): holes' walls, round
// edges and sketch circles as points; a level face or a sketch profile
// that is one circle (an operation made through the API) as it is.
QJsonArray camBoreInputs(const Selection& items) {
  Selection holes;
  Selection areas;
  for (const SelectionItem& item : items) {
    const bool area = item.kind == SelectKind::Profile ||
                      (item.kind == SelectKind::Face && item.geometry == QStringLiteral("plane"));
    (area ? areas : holes).append(item);
  }
  QJsonArray inputs = camInputs(holes, true);
  for (const QJsonValue& value : camInputs(areas, false)) {
    inputs.append(value);
  }
  return inputs;
}

// A reference's pick (a point, a plane, an axis) as an item in its
// occurrence; an invalid item when it names nothing.
SelectionItem camItemOf(const QJsonValue& at, const QString& occurrence, const CommandContext& context) {
  // A point kept as its place (mitcad#6681) stays picked, so that OK keeps it.
  const SelectionItem place = cam::placeItem(at, occurrence);
  if (place.isValid()) {
    return place;
  }
  SelectionItem item = cmd::itemOf(at, context);
  if (item.isValid()) {
    item.occurrence = occurrence;
    return item;
  }
  // A work axis kept as a fixed plane or a fixed axis (mitcad#6685) stays
  // picked, so that OK keeps it.
  return fixedDirectionItem(at, occurrence);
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
      // A whole text's profile (`r{t3}`, mitcad#5828) is its text picked.
      const QString region = str(input, "region");
      const QString inner = region.startsWith(QStringLiteral("r{")) && region.endsWith(QLatin1Char('}'))
                                ? region.mid(2, region.size() - 3)
                                : QString();
      if (isSketchTextId(inner)) {
        items.append(SelectionItem{SelectKind::SketchCurve, str(input, "sketch"), inner, QStringLiteral("text"),
                                   occurrence});
      } else {
        items.append(SelectionItem{SelectKind::Profile, str(input, "sketch"), region, QStringLiteral("plane"),
                                   occurrence});
      }
    } else if (kind == QStringLiteral("sketch")) {
      // A whole sketch (mitcad#5836); a typed text ("text") is in its own
      // fields, not among the picks.
      items.append(SelectionItem{SelectKind::Sketch, str(input, "sketch"), QString(), QString(), occurrence});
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
// The 26 points of a box a work zero may be on (the model's StockPoint):
// the top's 9, the 8 round the middle, the bottom's 9.
const QStringList& boxPointNames() {
  static const QStringList names = [] {
    QStringList out;
    for (const char* z : {"top", "middle", "bottom"}) {
      for (const char* y : {"front", "", "back"}) {
        for (const char* x : {"left", "", "right"}) {
          QStringList words{QString::fromLatin1(z)};
          if (*y) {
            words << QString::fromLatin1(y);
          }
          if (*x) {
            words << QString::fromLatin1(x);
          }
          if (words.size() == 1) {
            if (words[0] == QStringLiteral("middle")) {
              continue; // the box's middle is on none of its faces
            }
            words << QStringLiteral("center");
          }
          out << words.join(QLatin1Char('_'));
        }
      }
    }
    return out;
  }();
  return names;
}

// The bodies picked, each as its occurrence places it: the id alone in the
// root.
QJsonArray placedBodies(const CommandState& state, const QString& id) {
  QJsonArray bodies;
  for (const SelectionItem& item : state.items(id)) {
    if (item.occurrence.isEmpty()) {
      bodies.append(item.owner);
    } else {
      bodies.append(withOccurrence(QJsonObject{{QStringLiteral("body"), item.owner}}, item.occurrence));
    }
  }
  return bodies;
}

// The materials a setup's stock can be made of (camPanelData).
QVector<cam::StockMaterial> stockMaterials(const QJsonObject& data) {
  return cam::stockMaterialsOf(data.value(QStringLiteral("stock_materials")).toArray());
}

// Names the library a `stock_material` comes from, for a command or a query.
void nameStockLibrary(QJsonObject& request, const QString& library, const QString& project) {
  if (library.isEmpty()) {
    return;
  }
  request.insert(QStringLiteral("library"), library);
  if (!project.isEmpty()) {
    request.insert(QStringLiteral("project"), project);
  }
}

// New Setup's Round bar (GitHub #2061), a mill's: its fields show.
bool roundBarStock(const CommandState& state) {
  return state.choice(QStringLiteral("stock")) == QStringLiteral("round") && !onLatheMachine(state);
}

// What Round bar's fields were last filled with: until one is typed over,
// another Axis fills them again.
constexpr auto kBarFilled = QLatin1String("bar_filled");

QString barFields(const CommandState& state) {
  return QStringList{state.text(QStringLiteral("bar_diameter")), state.text(QStringLiteral("bar_length")),
                     state.text(QStringLiteral("bar_top_offset"))}
      .join(QLatin1Char('|'));
}

// Round bar's fields from a setup's `stock`.
void loadRoundBar(CommandState& state, const QJsonObject& stock, const CommandContext& context) {
  state.setChoice(QStringLiteral("stock"), QStringLiteral("round"));
  const QString axis = str(stock, "axis");
  state.setChoice(QStringLiteral("bar_axis"), axis.isEmpty() ? QStringLiteral("x") : axis);
  const std::pair<const char*, const char*> sizes[] = {
      {"bar_diameter", "diameter"}, {"bar_length", "length"}, {"bar_top_offset", "top"}};
  for (const auto& [id, key] : sizes) {
    loadCamValue(state, QString::fromLatin1(id), stock.value(QLatin1String(key)), ValueKind::Length, context);
  }
}

QJsonObject setupFields(const CommandState& state, QString* why, QString* input) {
  const bool edit = editing(state);
  QJsonObject setup;
  const QString name = state.text(QStringLiteral("name")).trimmed();
  if (!name.isEmpty()) {
    setup.insert(QStringLiteral("name"), name);
  }
  const QJsonArray bodies = placedBodies(state, QStringLiteral("bodies"));
  if (!bodies.isEmpty() || edit) {
    setup.insert(QStringLiteral("bodies"), bodies);
  }
  // What holds the stock (FX2), on a mill: cleared on an edit without any.
  const QJsonArray fixtures = onLatheMachine(state) ? QJsonArray() : placedBodies(state, QStringLiteral("fixtures"));
  if (!fixtures.isEmpty() || edit) {
    setup.insert(QStringLiteral("fixtures"), fixtures);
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
  } else if (state.choice(QStringLiteral("stock")) == QStringLiteral("fixed") && !onLatheMachine(state)) {
    // A bought size (idea I6a): its X, Y and Z and the Top Offset.
    QJsonObject stock{{QStringLiteral("kind"), QStringLiteral("fixed")}};
    const std::pair<const char*, QString> sizes[] = {{"stock_x", MainWindow::tr("Size X")},
                                                     {"stock_y", MainWindow::tr("Size Y")},
                                                     {"stock_z", MainWindow::tr("Size Z")},
                                                     {"stock_top_offset", MainWindow::tr("Top Offset")},
                                                     {"stock_x_offset", MainWindow::tr("X Offset")},
                                                     {"stock_y_offset", MainWindow::tr("Y Offset")}};
    const char* keys[] = {"x", "y", "z", "top", "x_offset", "y_offset"};
    int k = 0;
    for (const auto& [id, label] : sizes) {
      const QJsonValue size = value(id, ValueKind::Length, label);
      if (size.isNull() && k < 3) {
        *why = MainWindow::tr("Give the stock's %1.").arg(label);
        *input = QString::fromLatin1(id);
        return {};
      }
      if (!size.isNull()) {
        stock.insert(QLatin1String(keys[k]), size);
      }
      ++k;
    }
    setup.insert(QStringLiteral("stock"), stock);
  } else if (roundBarStock(state)) {
    // A round bar (GitHub #2061): its sizes, how it lies and its Top Offset.
    QJsonObject stock{{QStringLiteral("kind"), QStringLiteral("round")},
                      {QStringLiteral("axis"), state.choice(QStringLiteral("bar_axis"))}};
    const std::tuple<const char*, const char*, QString> sizes[] = {
        {"bar_diameter", "diameter", MainWindow::tr("Diameter")},
        {"bar_length", "length", MainWindow::tr("Length")},
        {"bar_top_offset", "top", MainWindow::tr("Top Offset")}};
    for (const auto& [id, key, label] : sizes) {
      const QJsonValue size = value(id, ValueKind::Length, label);
      if (!size.isNull()) {
        stock.insert(QLatin1String(key), size);
      } else if (qstrcmp(key, "top") != 0) {
        *why = MainWindow::tr("Give the stock's %1.").arg(label);
        *input = QString::fromLatin1(id);
        return {};
      }
    }
    setup.insert(QStringLiteral("stock"), stock);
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
  // The stock's material (mitcad#7215); a lathe's setup has none to choose,
  // and one it was given as a mill's is kept.
  if (!onLatheMachine(state)) {
    // Null for Not given, said for a new setup too: one that is told nothing
    // starts From Body.
    setup.insert(QStringLiteral("stock_material"),
                 cam::stockField(state.choice(QStringLiteral("stock_material")), stockMaterials(camData(state)), nullptr));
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
    // A point of the stock's box, or of the bodies' own (the model box):
    // "stock:top_front_left", "model:top_center".
    const QStringList parts = state.text(QStringLiteral("box_point")).split(QLatin1Char(':'));
    const bool model = parts.size() == 2 && parts[0] == QStringLiteral("model");
    const QString corner = parts.size() == 2 && boxPointNames().contains(parts[1]) ? parts[1]
                                                                                   : QStringLiteral("top_front_left");
    wcs.insert(QStringLiteral("origin"),
               QJsonObject{{QStringLiteral("kind"), model ? QStringLiteral("model") : QStringLiteral("stock")},
                           {QStringLiteral("corner"), corner}});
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
  // The Clamp Height (a mill's): ticked, its work Z;
  // unticked, cleared on an edit.
  if (!onLatheMachine(state) && state.checked(kUseClampHeight)) {
    const QJsonValue clamp = value("clamp_height", ValueKind::Length, MainWindow::tr("Clamp Height"));
    if (clamp.isNull()) {
      if (why->isEmpty()) {
        *why = MainWindow::tr("Enter the Clamp Height, or untick it.");
        *input = QStringLiteral("clamp_height");
      }
      return {};
    }
    setup.insert(QStringLiteral("clamp_height"), clamp);
  } else if (edit) {
    setup.insert(QStringLiteral("clamp_height"), QJsonValue(QJsonValue::Null));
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
      const QJsonArray stored = state.object(QStringLiteral("edited")).value(QStringLiteral("placement")).toArray();
      for (const QString& axis : {kMachineX, kMachineY, kMachineZ}) {
        // A field left as the edited setup's was shown: that position to
        // the last digit, which a text in inches may round (mitcad#6495).
        const QString shown = state.text(axis + kShownPosition);
        if (!shown.isEmpty() && state.text(axis).trimmed() == shown && stored.size() == 3) {
          position.append(stored.at(position.size()));
          continue;
        }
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
  // The setup's notes (SS2); an edit sends them even when cleared.
  const QString notes = state.text(QStringLiteral("notes")).trimmed();
  if (!notes.isEmpty() || edit) {
    setup.insert(QStringLiteral("notes"), notes);
  }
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

// The start of the ids of an operation's typed text rows.
QString textPrefix(const QString& type) {
  return type == QStringLiteral("trace") ? QStringLiteral("trace_") : QStringLiteral("vcarve_");
}

// A V-Carve's typed text input (mitcad#5836) from its panel's Text, Font,
// Text Height, Text Angle, Alignment, Vertical Alignment and Place At;
// empty with `why` (and its input) when not complete. A Trace's as well:
// its rows' ids start with `prefix`, `trace_` for `vcarve_`.
QJsonObject typedTextFields(const CommandState& state, const QString& prefix, QString* why, QString* input) {
  const Selection& place = state.items(prefix + QStringLiteral("text_at"));
  if (place.isEmpty()) {
    *why = MainWindow::tr("Pick where the text goes: a point, a straight or round edge, a sketch curve or a "
                          "planar face.");
    *input = prefix + QStringLiteral("text_at");
    return {};
  }
  QString problem;
  const QJsonValue height = camValue(state, prefix + QStringLiteral("text_height"), ValueKind::Length,
                                     MainWindow::tr("Text Height"), &problem);
  if (!problem.isEmpty() || height.isNull()) {
    *why = problem.isEmpty() ? MainWindow::tr("Set how high the text is.") : problem;
    *input = prefix + QStringLiteral("text_height");
    return {};
  }
  const QJsonValue angle = camValue(state, prefix + QStringLiteral("text_angle"), ValueKind::Angle,
                                    MainWindow::tr("Text Angle"), &problem);
  if (!problem.isEmpty()) {
    *why = problem;
    *input = prefix + QStringLiteral("text_angle");
    return {};
  }
  QJsonObject text{{QStringLiteral("words"), state.text(prefix + QStringLiteral("text"))},
                   {QStringLiteral("height"), height}};
  if (!angle.isNull()) {
    text.insert(QStringLiteral("angle"), angle);
  }
  // The bundled font is the model's default, not named: a text saved without
  // a font stays as it is.
  const QString font = state.choice(prefix + QStringLiteral("font"));
  const QString fontFile = sketch::fontFileOfChoice(font);
  if (!fontFile.isEmpty()) {
    text.insert(QStringLiteral("font_file"), fontFile);
  } else if (!font.isEmpty() && font != cmd::defaultFontFamily()) {
    text.insert(QStringLiteral("font"), font);
  }
  const QString align = state.choice(prefix + QStringLiteral("text_align"));
  if (!align.isEmpty() && align != QStringLiteral("left")) {
    text.insert(QStringLiteral("align"), align);
  }
  const QString valign = state.choice(prefix + QStringLiteral("text_valign"));
  if (!valign.isEmpty() && valign != QStringLiteral("baseline")) {
    text.insert(QStringLiteral("valign"), valign);
  }
  const SelectionItem& at = place.first();
  return withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("text")},
                                    {QStringLiteral("text"), text},
                                    {QStringLiteral("at"), at.reference()}},
                        at.occurrence);
}

// A saved V-Carve's or Trace's typed text (mitcad#5836) back into its panel's fields;
// the place picked as the item it names.
void loadTypedText(CommandState& state, const QString& prefix, const QJsonArray& inputs,
                   const CommandContext& context) {
  for (const QJsonValue& value : inputs) {
    const QJsonObject in = value.toObject();
    if (str(in, "kind") != QStringLiteral("text")) {
      continue;
    }
    const QJsonObject text = in.value(QStringLiteral("text")).toObject();
    state.setText(prefix + QStringLiteral("text"), str(text, "words"));
    state.setChoice(prefix + QStringLiteral("font"),
                    cmd::fontChoice(str(text, "font"), str(text.value(QStringLiteral("font_file")).toObject(), "path")));
    loadCamValue(state, prefix + QStringLiteral("text_height"), text.value(QStringLiteral("height")), ValueKind::Length,
                 context);
    loadCamValue(state, prefix + QStringLiteral("text_angle"), text.value(QStringLiteral("angle")), ValueKind::Angle,
                 context);
    const QString align = str(text, "align");
    state.setChoice(prefix + QStringLiteral("text_align"), align.isEmpty() ? QStringLiteral("left") : align);
    const QString valign = str(text, "valign");
    state.setChoice(prefix + QStringLiteral("text_valign"), valign.isEmpty() ? QStringLiteral("baseline") : valign);
    const QString occurrence = str(in, "occurrence");
    const QJsonObject ref = in.value(QStringLiteral("at")).toObject();
    SelectionItem at;
    if (ref.contains(QStringLiteral("face"))) {
      at = SelectionItem{SelectKind::Face, str(ref, "body"), str(ref, "face"), QStringLiteral("plane"), occurrence};
    } else if (ref.contains(QStringLiteral("edge"))) {
      at = SelectionItem{SelectKind::Edge, str(ref, "body"), str(ref, "edge"), QString(), occurrence};
    } else {
      at = camItemOf(in.value(QStringLiteral("at")), occurrence, context);
    }
    state.setItems(prefix + QStringLiteral("text_at"), at.isValid() ? Selection{at} : Selection{});
    return;
  }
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
  const bool bore = type == QStringLiteral("helical_bore");
  const bool contour = type == QStringLiteral("contour");
  const bool chamfer = type == QStringLiteral("chamfer_2d");
  // An Inlay takes a V-Carve's picks, text and depths (mitcad#8015).
  const bool inlay = type == QStringLiteral("inlay");
  const bool vcarve = inlay || type == QStringLiteral("v_carve");
  const bool vclear = type == QStringLiteral("v_carve_clearance");
  const bool trace = type == QStringLiteral("trace");
  const bool texture = type == QStringLiteral("texture");
  const bool thread = type == QStringLiteral("thread_mill");
  const bool deburr = type == QStringLiteral("deburr");
  const bool surface = machinesSurfaces(type);
  const bool raster = type == QStringLiteral("raster_finish");
  const bool roundFinish = type == QStringLiteral("round_finish");
  const bool slopeFinish = type == QStringLiteral("slope_finish");
  const bool roughing = type == QStringLiteral("roughing_3d");
  const bool horizontal = type == QStringLiteral("horizontal_finish");
  QJsonObject op;
  const QString name = state.text(QStringLiteral("name")).trimmed();
  if (!name.isEmpty()) {
    op.insert(QStringLiteral("name"), name);
  }
  // Notes (B4): sent when there are some, and on an edit also empty, to
  // clear them.
  const QString notes = state.text(QStringLiteral("notes")).trimmed();
  if (!notes.isEmpty() || edit) {
    op.insert(QStringLiteral("notes"), notes);
  }
  // Generate in Background (idea C3): kept only when not the kind's
  // default; on an edit back to the default, cleared.
  const bool background = state.checked(QStringLiteral("background"));
  if (background != heavyOperation(type)) {
    op.insert(QStringLiteral("background"), background);
  } else if (edit) {
    op.insert(QStringLiteral("background"), QJsonValue::Null);
  }
  QJsonObject kind{{QStringLiteral("type"), type}};
  if (type == QStringLiteral("facing")) {
    // Facing options (idea I2): kept only when not today's (rows along X,
    // back and forth).
    const QString rows = state.choice(QStringLiteral("facing_rows"));
    if (!rows.isEmpty() && rows != QStringLiteral("along_x")) {
      kind.insert(QStringLiteral("rows"), rows);
    }
    if (state.checked(QStringLiteral("one_way"))) {
      kind.insert(QStringLiteral("one_way"), true);
    }
  }
  if (contour || chamfer) {
    kind.insert(QStringLiteral("side"), state.choice(QStringLiteral("side")));
  } else if (drill) {
    // Hole Order (idea I14): kept only when not nearest first.
    const QString holeOrder = state.choice(QStringLiteral("hole_order"));
    if (!holeOrder.isEmpty() && holeOrder != QStringLiteral("nearest")) {
      kind.insert(QStringLiteral("order"), holeOrder);
    }
    // Accept Oversize (HR1): kept only when ticked.
    if (state.checked(QStringLiteral("oversize_ok"))) {
      kind.insert(QStringLiteral("oversize_ok"), true);
    }
    // Cycle Type (H2a); the old peck / chip_break written to match, so the
    // design still drills the same way where `cycle` isn't read.
    const QString cycle = state.choice(QStringLiteral("drill_cycle"));
    // A tap only taps, and tapping needs a tap (H2b): said at the field.
    if (chosenToolIsTap(state) && cycle != QStringLiteral("tapping") && cycle != QStringLiteral("auto")) {
      *why = MainWindow::tr("A tap only taps: choose Tapping (or Auto) as the Cycle Type.");
      *input = QStringLiteral("drill_cycle");
      return {};
    }
    if (cycle == QStringLiteral("tapping") && !chosenToolIsTap(state)) {
      *why = MainWindow::tr("Tapping cuts with a tap: choose a tap as the tool.");
      *input = QStringLiteral("tool");
      return {};
    }
    // Rigid Tapping (H2b): kept only when off (a floating holder).
    if (drillTaps(state) && !state.checked(QStringLiteral("rigid_tapping"))) {
      kind.insert(QStringLiteral("rigid_tapping"), false);
    }
    // Already Drilled (H3): kept only when ticked, with a tap, a reamer or
    // a boring head.
    if (chosenToolNeedsHole(state) && state.checked(QStringLiteral("already_drilled"))) {
      kind.insert(QStringLiteral("already_drilled"), true);
    }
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
    if (state.checked(QStringLiteral("fine_steps"))) {
      kind.insert(QStringLiteral("fine_steps"), true);
    }
    // A 3D Adaptive Clearing stays one with Fine Stepdown off.
    if (state.checked(QStringLiteral("deep_first"))) {
      kind.insert(QStringLiteral("deep_first"), true);
    }
    if (state.checked(QStringLiteral("wide_where_shallow"))) {
      kind.insert(QStringLiteral("wide_where_shallow"), true);
    }
  } else if (vclear) {
    // The V-Carve whose floors it clears (mitcad#5844).
    const QString carve = state.choice(QStringLiteral("vcarve_of"));
    if (carve.isEmpty()) {
      *why = MainWindow::tr("Choose the V-Carve the clearance is for.");
      *input = QStringLiteral("vcarve_of");
      return {};
    }
    kind.insert(QStringLiteral("v_carve"), carve.toInt());
  }
  if (clearsAdaptively(state, type) && restMachining(state)) {
    // Adaptive Clearing's Rest Machining, 2D or 3D: written only when
    // ticked, what the earlier operations or a chosen one left.
    QJsonObject from{{QStringLiteral("kind"), state.choice(QStringLiteral("rest_source"))}};
    if (state.choice(QStringLiteral("rest_source")) == QStringLiteral("operation")) {
      const QString followed = state.choice(QStringLiteral("rest_operation"));
      if (followed.isEmpty()) {
        *why = MainWindow::tr("Choose the operation the rest machining follows.");
        *input = QStringLiteral("rest_operation");
        return {};
      }
      from.insert(QStringLiteral("operation"), followed.toInt());
    }
    kind.insert(QStringLiteral("rest"), from);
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
  // message says what to do, as a click on one does. A V-Carve carves a
  // whole text (mitcad#5828).
  if (!vcarve && !trace && !texture && std::any_of(picks.begin(), picks.end(), isSketchText)) {
    *why = sketchTextRefusal();
    *input = QStringLiteral("geometry");
    return {};
  }
  QJsonArray inputs = bore || thread ? camBoreInputs(picks) : camInputs(picks, drill);
  // A V-Carve's or a Trace's typed text (mitcad#5836): its words, look and
  // place, after the picks.
  if ((vcarve || trace) && !state.text(textPrefix(type) + QStringLiteral("text")).trimmed().isEmpty()) {
    const QJsonObject text = typedTextFields(state, textPrefix(type), why, input);
    if (text.isEmpty()) {
      return {};
    }
    inputs.append(text);
  }
  // The bodies a 3-axis operation machines (none: the setup's), each in
  // its occurrence; its picks are its boundary (none: the stock). A
  // Deburr's bodies as well; its picks are edges of theirs.
  if (surface || deburr) {
    for (const SelectionItem& item : state.items(QStringLiteral("bodies"))) {
      inputs.append(withOccurrence(
          QJsonObject{{QStringLiteral("kind"), QStringLiteral("body")}, {QStringLiteral("body"), item.owner}},
          item.occurrence));
    }
  }
  // The faces a Slope Finishing keeps away from.
  if (slopeFinish) {
    for (const SelectionItem& item : state.items(QStringLiteral("avoid_faces"))) {
      inputs.append(withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("avoid")},
                                               {QStringLiteral("body"), item.owner},
                                               {QStringLiteral("face"), item.name}},
                                   item.occurrence));
    }
  }
  // A rest machining that follows a chosen operation cuts that
  // operation's areas when it has none (mitcad#2821): sent without any,
  // so that its Auto values and its toolpath take them (mitcad#2915).
  const bool followsChosen =
      type == QStringLiteral("rest") && state.choice(QStringLiteral("rest_source")) == QStringLiteral("operation");
  // A Diameter Range finds its holes without picks (H1b).
  const bool holesByRule = (drill || bore || thread) && !setupOnLathe(state);
  const bool holesByRange =
      holesByRule && state.choice(QStringLiteral("hole_mode")) == QStringLiteral("diameter_range");
  // A V-Carve Clearance cuts its V-Carve's areas: no picks of its own
  // (mitcad#5844).
  // A Deburr without picks breaks every sharp edge; a Texture's rows fill
  // the stock's outline.
  const bool wholeStock = texture && cam::texturesRows(state);
  if (inputs.isEmpty() && !surface && !deburr && !followsChosen && !holesByRange && !vclear && !wholeStock &&
      !(texture && forAuto)) {
    if (type != QStringLiteral("facing") && !forAuto) {
      *why = drill    ? MainWindow::tr("Pick the holes: points, vertices, round edges or holes' faces.")
             : bore   ? MainWindow::tr("Pick the holes: holes' faces, round edges or sketch circles.")
             : thread ? MainWindow::tr("Pick what to thread: holes' or round bosses' faces, round edges or sketch "
                                       "circles.")
             : vcarve ? MainWindow::tr("Pick what to carve: faces, sketch profiles, a sketch text or a sketch; "
                                       "or type a text.")
             : texture
                 ? MainWindow::tr("Pick the curves to cut along: sketch curves, edges, a sketch text or a sketch.")
             : trace  ? MainWindow::tr("Pick what to trace: sketch curves, edges, faces, profiles, a sketch text or a "
                                       "sketch; or type a text.")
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
    const bool dwells = cycle == QStringLiteral("spot") || cycle == QStringLiteral("dwell") ||
                        cycle == QStringLiteral("boring") || cycle == QStringLiteral("stop_boring") ||
                        (drillTaps(state) && !state.checked(QStringLiteral("rigid_tapping")));
    const bool pecks = (cycle == QStringLiteral("peck") || cycle == QStringLiteral("chip_break") ||
                        cycle == QStringLiteral("auto")) &&
                       !drillTaps(state);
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
    if (!drillTaps(state) && state.checked(QStringLiteral("tip_through"))) {
      drillKind.insert(QStringLiteral("tip_through"), true);
      const QJsonValue v = value("break_through", ValueKind::Length, MainWindow::tr("Break-Through Depth"));
      if (!v.isNull()) {
        drillKind.insert(QStringLiteral("break_through"), v);
      }
    }
    op.insert(QStringLiteral("kind"), drillKind);
  }
  // Hole Selection (H1b); Selected Holes: none, as before.
  const QString holeMode = state.choice(QStringLiteral("hole_mode"));
  if (holesByRule && (holeMode == QStringLiteral("same_diameter") || holeMode == QStringLiteral("diameter_range") ||
                      holeMode == QStringLiteral("same_thread"))) {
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
      if (!holes.contains(QStringLiteral("min")) && !holes.contains(QStringLiteral("max")) && why->isEmpty()) {
        *why = MainWindow::tr("Diameter Range needs a smallest or a largest diameter.");
        *input = QStringLiteral("hole_min");
      }
    }
    for (const auto& [id, key] : {std::pair{"hole_same_depth", "same_depth"}, std::pair{"hole_same_top", "same_top"},
                                  std::pair{"hole_partial", "partial"}}) {
      if (state.checked(QLatin1String(id))) {
        holes.insert(QLatin1String(key), true);
      }
    }
    QJsonObject holesKind = op.value(QStringLiteral("kind")).toObject();
    holesKind.insert(QStringLiteral("holes"), holes);
    op.insert(QStringLiteral("kind"), holesKind);
  }
  // A Helical Bore's Pitch and Ramping Angle, each a limit of its own, and
  // its finishing pass (mitcad#6014), each written only when set.
  if (bore) {
    QJsonObject boreKind = op.value(QStringLiteral("kind")).toObject();
    const auto more = [&](const char* id, const QJsonValue& v, const QString& label) {
      if (!v.isNull() && !(state.value(QLatin1String(id)) > 0.0) && why->isEmpty()) {
        *why = MainWindow::tr("%1 must be more than 0.").arg(label);
        *input = QLatin1String(id);
      }
    };
    const QString pitchLabel = MainWindow::tr("Pitch");
    const QJsonValue pitch = value("bore_pitch", ValueKind::Length, pitchLabel);
    more("bore_pitch", pitch, pitchLabel);
    if (!pitch.isNull()) {
      boreKind.insert(QStringLiteral("pitch"), pitch);
    }
    const QJsonValue angle = value("bore_angle", ValueKind::Angle, MainWindow::tr("Ramping Angle"));
    if (!angle.isNull()) {
      const double degrees = qRadiansToDegrees(state.value(QStringLiteral("bore_angle")));
      if (!(degrees > 0.0 && degrees < 90.0) && why->isEmpty()) {
        *why = MainWindow::tr("Ramping Angle must be more than 0° and less than 90°.");
        *input = QStringLiteral("bore_angle");
      }
      boreKind.insert(QStringLiteral("angle"), angle);
    }
    if (state.checked(QStringLiteral("bore_finish"))) {
      QJsonObject finish;
      for (const auto& [id, key, label] :
           {std::tuple{"bore_finish_stock", "stock", MainWindow::tr("Finishing Stock")},
            std::tuple{"bore_finish_feed", "feed", MainWindow::tr("Finish Feedrate")}}) {
        const QJsonValue v = value(id, ValueKind::Length, label);
        more(id, v, label);
        if (!v.isNull()) {
          finish.insert(QLatin1String(key), v);
        }
      }
      boreKind.insert(QStringLiteral("finish"), finish);
    }
    op.insert(QStringLiteral("kind"), boreKind);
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
  // A 2D Chamfer goes as deep as its width asks, at each edge's height; a
  // V-Carve as deep as its outlines are wide, with a Top and a Maximum
  // Stepdown (mitcad#5828); a Helical Bore's turns by its Pitch and Ramping
  // Angle.
  if (vcarve) {
    group("depths", {{"top", {ValueKind::Length, MainWindow::tr("Top")}},
                     {"step_down", {ValueKind::Length, MainWindow::tr("Maximum Stepdown")}}});
  } else if (texture) {
    // As deep as its Cut Depths (GitHub #2036).
    group("depths", {{"top", {ValueKind::Length, MainWindow::tr("Top")}},
                     {"step_down", {ValueKind::Length, MainWindow::tr("Step Down")}}});
  } else if (vclear) {
    // From its V-Carve's Start Depth down to its Flat Depth: no Top or
    // Bottom (mitcad#5844).
    group("depths", {{"step_down", {ValueKind::Length, MainWindow::tr("Maximum Stepdown")}}});
  } else if (bore || thread) {
    group("depths", {{"top", {ValueKind::Length, MainWindow::tr("Top")}},
                     {"bottom", {ValueKind::Length, MainWindow::tr("Bottom")}}});
  } else if (!chamfer) {
    group("depths", {{"top", {ValueKind::Length, MainWindow::tr("Top")}},
                     {"bottom", {ValueKind::Length, MainWindow::tr("Bottom")}},
                     {"step_down", {ValueKind::Length, MainWindow::tr("Step Down")}}});
  }
  // An Inlay's half, lengths and walls (mitcad#8015), the lengths written
  // for either half, so that it can become the other.
  if (inlay) {
    QJsonObject values = op.value(QStringLiteral("kind")).toObject();
    if (state.choice(QStringLiteral("inlay_half")) == QStringLiteral("piece")) {
      values.insert(QStringLiteral("half"), QStringLiteral("piece"));
    }
    if (straightInlay(state)) {
      values.insert(QStringLiteral("walls"), QStringLiteral("straight"));
    }
    if (state.text(QStringLiteral("inlay_pocket_depth")).trimmed().isEmpty() && !forAuto && why->isEmpty()) {
      *why = MainWindow::tr("Set the Pocket Depth.");
      *input = QStringLiteral("inlay_pocket_depth");
    }
    // A piece is cut from solid material: no one pass, as its row says.
    if (state.choice(QStringLiteral("inlay_half")) == QStringLiteral("piece") && !straightInlay(state) &&
        state.text(QStringLiteral("step_down")).trimmed().isEmpty() && !forAuto && why->isEmpty()) {
      *why = MainWindow::tr("An inlay piece is cut from solid material: set its Maximum Stepdown.");
      *input = QStringLiteral("step_down");
    }
    for (const auto& [id, key, kindOfValue, label] :
         {std::tuple{"inlay_pocket_depth", "pocket_depth", ValueKind::Length, MainWindow::tr("Pocket Depth")},
          std::tuple{"inlay_bottom_gap", "bottom_gap", ValueKind::Length, MainWindow::tr("Bottom Gap")},
          std::tuple{"inlay_surface_gap", "surface_gap", ValueKind::Length, MainWindow::tr("Surface Gap")},
          std::tuple{"inlay_border_width", "border_width", ValueKind::Length, MainWindow::tr("Border Width")},
          std::tuple{"inlay_side_clearance", "side_clearance", ValueKind::Length, MainWindow::tr("Side Clearance")},
          std::tuple{"vcarve_sharp_corner_angle", "sharp_corner_angle", ValueKind::Angle,
                     MainWindow::tr("Sharp Corner Angle")},
          std::tuple{"vcarve_tolerance", "tolerance", ValueKind::Length, MainWindow::tr("Tolerance")},
          std::tuple{"vcarve_flat_stepover", "flat_stepover", ValueKind::Length, MainWindow::tr("Flat Stepover")}}) {
      const QJsonValue v = value(id, kindOfValue, label);
      if (!v.isNull()) {
        values.insert(QLatin1String(key), v);
      }
    }
    if (state.checked(QStringLiteral("vcarve_preserve_order"))) {
      values.insert(QStringLiteral("preserve_order"), true);
    }
    op.insert(QStringLiteral("kind"), values);
  }
  // A V-Carve's values (mitcad#5828), each written only when set.
  if (vcarve && !inlay) {
    QJsonObject values = op.value(QStringLiteral("kind")).toObject();
    for (const auto& [id, key, kindOfValue, label] :
         {std::tuple{"vcarve_start_depth", "start_depth", ValueKind::Length, MainWindow::tr("Start Depth")},
          std::tuple{"vcarve_flat_depth", "flat_depth", ValueKind::Length, MainWindow::tr("Flat Depth")},
          std::tuple{"vcarve_sharp_corner_angle", "sharp_corner_angle", ValueKind::Angle,
                     MainWindow::tr("Sharp Corner Angle")},
          std::tuple{"vcarve_tolerance", "tolerance", ValueKind::Length, MainWindow::tr("Tolerance")},
          std::tuple{"vcarve_flat_stepover", "flat_stepover", ValueKind::Length, MainWindow::tr("Flat Stepover")}}) {
      const QJsonValue v = value(id, kindOfValue, label);
      if (!v.isNull()) {
        values.insert(QLatin1String(key), v);
      }
    }
    if (state.checked(QStringLiteral("vcarve_preserve_order"))) {
      values.insert(QStringLiteral("preserve_order"), true);
    }
    if (state.checked(QStringLiteral("vcarve_corner_sharpen"))) {
      values.insert(QStringLiteral("corner_sharpen"), true);
    }
    op.insert(QStringLiteral("kind"), values);
  }
  // Thread Milling's rows (cam/CamThreadMillPanel).
  if (thread) {
    QJsonObject values = op.value(QStringLiteral("kind")).toObject();
    cam::threadFields(
        state, [&value](const char* id, const QString& label) { return value(id, ValueKind::Length, label); }, values,
        why, input);
    op.insert(QStringLiteral("kind"), values);
  }
  // A Deburr's rows (cam/CamDeburrPanel).
  if (deburr) {
    QJsonObject values = op.value(QStringLiteral("kind")).toObject();
    cam::deburrFields(state, value, values, why, input);
    op.insert(QStringLiteral("kind"), values);
  }
  // A Texture's rows (cam/CamTexturePanel).
  if (texture) {
    QJsonObject values = op.value(QStringLiteral("kind")).toObject();
    cam::textureFields(state, value, values, why, input);
    op.insert(QStringLiteral("kind"), values);
  }
  // A Trace's rows (cam/CamTracePanel).
  if (trace) {
    QJsonObject values = op.value(QStringLiteral("kind")).toObject();
    cam::traceFields(
        state,
        cam::toolOf(toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt()),
                    state.choice(QStringLiteral("tool")).toInt()),
        [&value](const char* id, const QString& label) { return value(id, ValueKind::Length, label); }, values, op,
        why, input);
    op.insert(QStringLiteral("kind"), values);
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
  // A Contour's Width and Height of Cut (calculator), each written only
  // when given.
  if (contour) {
    QJsonObject values = op.value(QStringLiteral("kind")).toObject();
    for (const auto& [id, label] : {std::pair{"width_of_cut", MainWindow::tr("Width of Cut")},
                                    std::pair{"height_of_cut", MainWindow::tr("Height of Cut")}}) {
      const QString mode = state.choice(QLatin1String(id));
      if (mode.isEmpty()) {
        continue;
      }
      const QString field = QLatin1String(id) + QLatin1Char('_') + mode;
      const QJsonValue v = value(field.toLatin1().constData(),
                                 mode == QStringLiteral("percent") ? ValueKind::Unitless : ValueKind::Length, label);
      if (v.isNull()) {
        if (why->isEmpty()) {
          *why = MainWindow::tr("Give the %1, or choose %2.")
                     .arg(label, QLatin1String(id) == QLatin1String("width_of_cut") ? MainWindow::tr("Full Slot")
                                                                                    : MainWindow::tr("Step Down"));
          *input = field;
        }
        continue;
      }
      if (mode == QStringLiteral("percent") && !v.isDouble()) {
        if (why->isEmpty()) {
          *why = MainWindow::tr("Give the %1 as a number of percent.").arg(label);
          *input = field;
        }
        continue;
      }
      values.insert(QLatin1String(id), QJsonObject{{mode, v}});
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
                    {"plunge_feed", {ValueKind::Length, MainWindow::tr("Plunge Feed per Minute")}},
                    {"ramp_feed", {ValueKind::Length, MainWindow::tr("Ramp Feed per Minute")}}});
  const auto optional = [&](const char* id, bool used, const QString& label) {
    const QJsonValue v = used ? value(id, ValueKind::Length, label) : QJsonValue(QJsonValue::Null);
    if (!v.isNull() || edit) {
      op.insert(QLatin1String(id), v);
    }
  };
  // Adaptive Clearing and Rest Machining have no stepover (mitcad#2824): an
  // edit clears one an older design saved with them.
  optional("stepover",
           type == QStringLiteral("facing") || type == QStringLiteral("pocket") || bore ||
               (roughing && !clearsAdaptively(state, type)) || raster || horizontal || vclear || roundFinish || slopeFinish ||
               (texture && cam::texturesRows(state)),
           MainWindow::tr("Stepover"));
  // Adaptive Clearing's maximum engagement (mitcad#2824); empty: 45°.
  if (clearsAdaptively(state, type)) {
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
    // 3D Roughing's Fine Stepdown: its value written only when set (empty:
    // a quarter of the step down).
    if (roughing && state.checked(QStringLiteral("fine_steps"))) {
      const QJsonValue fine = value("fine_step_down", ValueKind::Length, MainWindow::tr("Fine Stepdown"));
      if (!fine.isNull()) {
        QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
        adaptive.insert(QStringLiteral("fine_step_down"), fine);
        op.insert(QStringLiteral("kind"), adaptive);
      }
    }
    // Direction "Both Ways": climb, with the fronts allowed back
    // the other way; written only when chosen.
    if (state.choice(QStringLiteral("direction")) == QStringLiteral("both_ways")) {
      QJsonObject adaptive = op.value(QStringLiteral("kind")).toObject();
      adaptive.insert(QStringLiteral("both_ways"), true);
      op.insert(QStringLiteral("kind"), adaptive);
    }
  }
  // Radial (wall) and Axial (floor) Stock to Leave on the 2D operations,
  // 3D Roughing and Horizontal Finishing; Raster and Waterline Finishing
  // keep one Stock to Leave all round. A V-Carve Clearance's is its
  // Allowance inside the V-bit's walls (mitcad#5844).
  optional("stock_to_leave", contour || clears(type) || bore || surface || vclear || thread,
           leavesFloors(type) ? MainWindow::tr("Radial (wall) Stock to Leave")
           : vclear || thread ? MainWindow::tr("Allowance")
                              : MainWindow::tr("Stock to Leave"));
  optional("axial_stock_to_leave", leavesFloors(type), MainWindow::tr("Axial (floor) Stock to Leave"));
  if (type == QStringLiteral("pocket") || type == QStringLiteral("adaptive") || roughing) {
    // (3D Roughing's with Adaptive Clearing only.)
    const bool stockContours =
        state.checked(QStringLiteral("stock_contours")) && (!roughing || clearsAdaptively(state, type));
    op.insert(QStringLiteral("stock_contours"), stockContours);
    // Tangent, the default, is left out of the file. Adaptive Clearing's
    // also without Stock Contours: its open pockets run out to the stock
    // by it.
    const QString method = state.choice(QStringLiteral("extension_method"));
    const bool runsOut = !roughing && (stockContours || type == QStringLiteral("adaptive"));
    if (runsOut && !method.isEmpty() && method != QStringLiteral("tangent")) {
      op.insert(QStringLiteral("extension_method"), method);
    } else if (edit) {
      op.insert(QStringLiteral("extension_method"), QJsonValue(QJsonValue::Null));
    }
    // Stock Offset, with Stock Contours and an Adaptive Clearing's open
    // pockets: empty, none.
    const QJsonValue offset = stockContours || type == QStringLiteral("adaptive")
                                  ? value("stock_offset", ValueKind::Length, MainWindow::tr("Stock Offset"))
                                  : QJsonValue(QJsonValue::Null);
    if (!offset.isNull() || edit) {
      op.insert(QStringLiteral("stock_offset"), offset);
    }
  }
  if (!drill && !raster && !trace && !texture) {
    const QString direction = state.choice(QStringLiteral("direction"));
    op.insert(QStringLiteral("direction"),
              direction == QStringLiteral("both_ways") ? QStringLiteral("climb") : direction);
  }
  // A 3D operation's Tool Containment and Additional Offset of its Boundary.
  if (surface && !horizontal) {
    const QString containment = state.choice(QStringLiteral("tool_containment"));
    if (!containment.isEmpty() && containment != QStringLiteral("center")) {
      op.insert(QStringLiteral("tool_containment"), containment);
    } else if (edit) {
      op.insert(QStringLiteral("tool_containment"), QJsonValue(QJsonValue::Null));
    }
    optional("boundary_offset", true, MainWindow::tr("Additional Offset"));
  }
  // The finishing kinds' angles: the passes' direction and the slope that
  // splits the surfaces between them (left out: every slope).
  if (surface && !roughing && !horizontal) {
    QJsonObject finish = op.value(QStringLiteral("kind")).toObject();
    if (raster || slopeFinish) {
      const QJsonValue passAngle = value("angle", ValueKind::Angle, MainWindow::tr("Pass Angle"));
      if (!passAngle.isNull()) {
        finish.insert(QStringLiteral("angle"), passAngle);
      }
    }
    // Round Finishing (mitcad#6017): what is not the default is written.
    if (roundFinish) {
      const QString pattern = state.choice(QStringLiteral("round_pattern"));
      finish.insert(QStringLiteral("pattern"), pattern.isEmpty() ? QStringLiteral("spiral") : pattern);
      const QJsonArray center = camInputs(state.items(QStringLiteral("round_center")), true);
      if (!center.isEmpty()) {
        finish.insert(QStringLiteral("center"), center.first());
      }
      if (state.choice(QStringLiteral("round_order")) == QStringLiteral("outside_in")) {
        finish.insert(QStringLiteral("outside_in"), true);
      }
      const QJsonValue radius = pattern == QStringLiteral("radial")
                                    ? value("stepover_radius", ValueKind::Length, MainWindow::tr("Stepover Radius"))
                                    : QJsonValue(QJsonValue::Null);
      if (!radius.isNull()) {
        finish.insert(QStringLiteral("stepover_radius"), radius);
      }
    }
    // Slope Finishing: what is not the default is written.
    if (slopeFinish) {
      const auto length = [&](const char* id, const QString& label) {
        const QJsonValue v = value(id, ValueKind::Length, label);
        if (!v.isNull()) {
          finish.insert(QLatin1String(id), v);
        }
      };
      length("cusp", MainWindow::tr("Cusp Height"));
      length("overlap", MainWindow::tr("Overlap"));
      length("no_engagement_feed", MainWindow::tr("No-Engagement Feedrate"));
      const auto angle = [&](const char* id, const QString& label) {
        const QJsonValue v = value(id, ValueKind::Angle, label);
        if (!v.isNull()) {
          finish.insert(QLatin1String(id), v);
        }
      };
      angle("slope_from", MainWindow::tr("Slope From"));
      angle("slope_to", MainWindow::tr("Slope To"));
      const auto chosen = [&](const char* id, const char* key, const char* usual) {
        const QString choice = state.choice(QLatin1String(id));
        if (!choice.isEmpty() && choice != QLatin1String(usual)) {
          finish.insert(QLatin1String(key), choice);
        }
      };
      chosen("slope_areas", "areas", "both");
      chosen("slope_shallow", "shallow", "scallop");
      chosen("slope_order", "order", "top_first");
      const auto ticked = [&](const char* id, const char* key) {
        if (state.checked(QLatin1String(id))) {
          finish.insert(QLatin1String(key), true);
        }
      };
      ticked("slope_by_depth", "by_depth");
      if (!state.checked(QStringLiteral("slope_spiral_steep"))) {
        finish.insert(QStringLiteral("spiral_steep"), false);
      }
      ticked("slope_spiral_shallow", "spiral_shallow");
      if (!state.items(QStringLiteral("avoid_faces")).isEmpty()) {
        length("avoid_clearance", MainWindow::tr("Avoid Clearance"));
      }
      ticked("slope_exclude_flats", "exclude_flats");
      ticked("slope_contact_only", "contact_only");
      if (state.choice(QStringLiteral("direction")) == QStringLiteral("both_ways")) {
        finish.insert(QStringLiteral("both_ways"), true);
      }
    }
    const QJsonValue slope = value("slope", ValueKind::Angle, raster || roundFinish ? MainWindow::tr("Steepest Slope")
                                                              : slopeFinish ? MainWindow::tr("Split Angle")
                                                                            : MainWindow::tr("Shallowest Slope"));
    if (!slope.isNull()) {
      finish.insert(QStringLiteral("slope"), slope);
    }
    // Waterline Finishing's Ramp (mitcad#6016); left out, Constant Z.
    if (!raster && state.choice(QStringLiteral("descent")) == QStringLiteral("ramp")) {
      QJsonObject ramp{
          {QStringLiteral("angle"), value("descent_angle", ValueKind::Angle, MainWindow::tr("Ramping Angle"))}};
      const double degrees = qRadiansToDegrees(state.value(QStringLiteral("descent_angle")));
      if (!(degrees > 0.0 && degrees < 90.0) && why->isEmpty()) {
        *why = MainWindow::tr("Ramping Angle must be more than 0° and less than 90°.");
        *input = QStringLiteral("descent_angle");
      }
      const QJsonValue stepdown =
          value("descent_stepdown", ValueKind::Length, MainWindow::tr("Maximum Ramp Stepdown"));
      if (!stepdown.isNull()) {
        ramp.insert(QStringLiteral("max_stepdown"), stepdown);
      }
      const QJsonValue rampFeed = value("descent_feed", ValueKind::Length, MainWindow::tr("Ramp Feedrate"));
      if (!rampFeed.isNull()) {
        ramp.insert(QStringLiteral("feed"), rampFeed);
      }
      finish.insert(QStringLiteral("ramp"), ramp);
    }
    op.insert(QStringLiteral("kind"), finish);
  }
  op.insert(QStringLiteral("spindle"), state.choice(QStringLiteral("spindle")));
  op.insert(QStringLiteral("coolant"), state.choice(QStringLiteral("coolant")));
  if (contour || clears(type) || roughing || vclear || trace) {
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
    QJsonObject tabs{{QStringLiteral("width"), value("tab_width", ValueKind::Length, MainWindow::tr("Tab Width"))},
                     {QStringLiteral("height"), value("tab_height", ValueKind::Length, MainWindow::tr("Tab Height"))}};
    // By Count (the default) or By Spacing (GitHub #1770): a tab about
    // every so many mm along each outline.
    if (state.choice(QStringLiteral("tab_layout")) == QStringLiteral("spacing")) {
      const QString label = MainWindow::tr("Tab Spacing");
      const QJsonValue spacing = value("tab_spacing", ValueKind::Length, label);
      // (Not yet evaluated: the model checks it.)
      const double evaluated = state.value(QStringLiteral("tab_spacing"));
      if (!std::isnan(evaluated) && evaluated <= 0.0 && why->isEmpty()) {
        *why = MainWindow::tr("%1 must be more than 0.").arg(label);
        *input = QStringLiteral("tab_spacing");
      }
      tabs.insert(QStringLiteral("spacing"), spacing);
    } else if (state.choice(QStringLiteral("tab_layout")) == QStringLiteral("positions")) {
      // Where they were clicked (mitcad#6197).
      tabs.insert(QStringLiteral("positions"), camInputs(state.items(QStringLiteral("tab_positions")), true));
    } else {
      const QJsonValue count = value("tab_count", ValueKind::Unitless, MainWindow::tr("Tab Count"));
      tabs.insert(QStringLiteral("count"), std::max(1, static_cast<int>(std::lround(count.toDouble(4)))));
    }
    if (state.choice(QStringLiteral("tab_shape")) == QStringLiteral("triangular")) {
      tabs.insert(QStringLiteral("shape"), QStringLiteral("triangular"));
    }
    op.insert(QStringLiteral("tabs"), tabs);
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
  // Adaptive Clearing's Predrill Positions, the same.
  if (type == QStringLiteral("adaptive") && !setupOnLathe(state)) {
    const QJsonArray points = camInputs(state.items(QStringLiteral("predrill_positions")), true);
    if (!points.isEmpty() || edit) {
      op.insert(QStringLiteral("predrill_positions"), points);
    }
  }
  // The run on past the ends of an open outline cut beside it (the
  // tangential extension), a Trace's Pass Extension; empty: none.
  if (contour || chamfer || trace) {
    const QJsonValue extension =
        value("tangential_extension", ValueKind::Length,
              trace ? MainWindow::tr("Pass Extension") : MainWindow::tr("Tangential Extension"));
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
    // Slot Feedrate (mitcad#8014); Feed Reduction only with it, and not the
    // usual one.
    const QJsonValue slot = value("slot_feedrate", ValueKind::Length, MainWindow::tr("Slot Feedrate"));
    if (!slot.isNull() || edit) {
      const QString reduction = state.choice(QStringLiteral("feed_reduction"));
      op.insert(QStringLiteral("slot_feedrate"), slot);
      op.insert(QStringLiteral("feed_reduction"), slot.isNull() || reduction != QStringLiteral("by_engagement")
                                                       ? QJsonValue(QJsonValue::Null)
                                                       : QJsonValue(reduction));
    }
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

// The materials a Stock Material picker offers on a machine (mitcad#7215):
// the shop's list for a mill, or for a router (a machine whose rigidity is
// Router), then the design's and the libraries'.
QVector<cam::StockMaterial> stockMaterialsFor(const QJsonObject& data, const QString& machine) {
  const bool router = machineOf(data, machine)
                          .value(QStringLiteral("machine"))
                          .toObject()
                          .value(QStringLiteral("rigidity"))
                          .toString() == QStringLiteral("router");
  return cam::shopMaterialsFirst(stockMaterials(data), data.value(QStringLiteral("cutting_data")).toObject(), router);
}

// Those as a choice's options under their headings, and as its picker's
// rows; `keep`, the value chosen now, is always offered, named `keepName`
// when the lists do not have it.
Choices stockChoices(const QVector<cam::StockMaterial>& materials, const QString& keep, const QString& keepName) {
  Choices choices;
  QString heading;
  bool kept = keep.isEmpty() || keep == cam::stockFromBody();
  for (const cam::StockMaterial& material : materials) {
    if (material.heading != heading) {
      heading = material.heading;
      choices.append(qMakePair(choiceHeadingPrefix() + heading, heading));
    }
    choices.append(qMakePair(material.value, material.name));
    kept = kept || material.value == keep;
  }
  if (!kept) {
    choices.prepend(qMakePair(keep, keepName.isEmpty() ? keep.section(QLatin1Char('/'), 1) : keepName));
  }
  return choices;
}

QVector<ChoicePickerRow> stockPickerRows(const QVector<cam::StockMaterial>& materials) {
  QVector<ChoicePickerRow> rows;
  for (const cam::StockMaterial& material : materials) {
    rows.append(ChoicePickerRow{material.value, material.heading, QString(), QString(), material.heading});
  }
  return rows;
}

QImage stockSwatch(const QHash<QString, QColor>& colors, const QString& value) {
  const auto found = colors.constFind(value);
  return found == colors.constEnd() ? QImage() : materialSwatch(*found);
}

QHash<QString, QColor> stockColors(const QVector<cam::StockMaterial>& materials) {
  QHash<QString, QColor> colors;
  for (const cam::StockMaterial& material : materials) {
    colors.insert(material.value, material.color);
  }
  return colors;
}

// What the setup panel's fields give its stock (`cam_setup_work`'s
// `stock_material` and `stock_material_now`): with the Stock Material chosen,
// or, `start`, what a new setup of these bodies starts with. Only the fields
// it depends on are sent, so that the answer is there while another field is
// not filled in yet.
QJsonObject stockQuestion(const CommandState& state, const QString& project, bool start) {
  const QString machine = state.choice(QStringLiteral("machine"));
  QJsonObject changes{{QStringLiteral("bodies"), placedBodies(state, QStringLiteral("bodies"))},
                      {QStringLiteral("fixtures"), placedBodies(state, QStringLiteral("fixtures"))},
                      {QStringLiteral("machine"), machine.isEmpty() || machine == kNoMachine
                                                      ? QJsonValue(QJsonValue::Null)
                                                      : QJsonValue(machine)}};
  const Selection& body = state.items(QStringLiteral("stock_body"));
  changes.insert(QStringLiteral("stock"),
                 state.choice(QStringLiteral("stock")) == QStringLiteral("body") && !body.isEmpty()
                     ? withOccurrence(QJsonObject{{QStringLiteral("kind"), QStringLiteral("body")},
                                                  {QStringLiteral("body"), body.first().owner}},
                                      body.first().occurrence)
                     : QJsonObject{{QStringLiteral("kind"), QStringLiteral("around_bodies")}});
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_setup_work")}};
  if (!start) {
    QString library;
    changes.insert(QStringLiteral("stock_material"),
                   cam::stockField(state.choice(QStringLiteral("stock_material")), stockMaterials(camData(state)),
                                   &library));
    nameStockLibrary(asked, library, project);
  }
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    asked.insert(QStringLiteral("setup"), idOf(edited));
  }
  asked.insert(QStringLiteral("changes"), changes);
  return asked;
}

// The materials Calculate… offers in an operation of the setup chosen: the
// design's and the built-in ones that have cutting values. A library's is
// the setup's to bring in.
QVector<cam::StockMaterial> calcMaterials(const CommandState& state) {
  const QJsonObject data = camData(state);
  QVector<cam::StockMaterial> materials;
  for (const cam::StockMaterial& material :
       stockMaterialsFor(data, str(setupOf(data, state.choice(QStringLiteral("setup")).toInt()), "machine"))) {
    if (material.library.isEmpty() && !material.group.isEmpty()) {
      materials.append(material);
    }
  }
  return materials;
}

// Its answer, asked once for each state of the fields and each design.
struct StockAnswer {
  QByteArray asked;
  QJsonObject answer;
};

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
    asked.insert(QStringLiteral("material"), cam::stockField(material, stockMaterials(camData(state)), nullptr));
  }
  QJsonObject answer;
  try {
    answer = context.query(asked).toObject();
  } catch (const std::exception& e) {
    const QString message = userText(QString::fromUtf8(e.what()));
    say(cam::camMessage(message, context.lengthUnit()), true);
    qInfo().noquote() << QStringLiteral("CAM operation calculator refused: %1")
                             .arg(logname::text(modelMessage(message)));
    return;
  }
  const QJsonObject changes = answer.value(QStringLiteral("changes")).toObject();
  const QJsonObject cutting = changes.value(QStringLiteral("cutting")).toObject();
  // Text and value both: a field the panel hides (a drilling's Feed per
  // Minute) is never read from its text, and Finish refused it as "check
  // the value".
  const auto put = [&state, &context](const char* key, double value, bool length) {
    const QString text = length ? cmd::lengthText(value, context) : cam::shortNumber(value);
    state.setText(QLatin1String(key), text);
    state.setExpression(QLatin1String(key), text);
    state.setValue(QLatin1String(key), value);
  };
  put("spindle_rpm", cutting.value(QStringLiteral("spindle_rpm")).toDouble(), false);
  put("feed", cutting.value(QStringLiteral("feed")).toDouble(), true);
  put("plunge_feed", cutting.value(QStringLiteral("plunge_feed")).toDouble(), true);
  if (changes.value(QStringLiteral("stepover")).isDouble()) {
    put("stepover", changes.value(QStringLiteral("stepover")).toDouble(), true);
  }
  const QJsonValue stepDown = changes.value(QStringLiteral("depths")).toObject().value(QStringLiteral("step_down"));
  if (stepDown.isDouble()) {
    put("step_down", stepDown.toDouble(), true);
  }
  // By the material's name, not its cutting group's (mitcad#7215).
  say(cam::calculatedText(shownMaterialName(str(answer, "material_id"), str(answer, "material_name")), answer,
                          context.lengthUnit()),
      false);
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

// The operation panels' heights in the view: each a plane the size of the
// stock's box at its work Z and a handle to drag it along the work's Z.
struct CamWork {
  std::array<double, 3> origin{0, 0, 0};
  std::array<double, 3> x{1, 0, 0};
  std::array<double, 3> y{0, 1, 0};
  std::array<double, 3> z{0, 0, 1};
  std::array<double, 3> lo{0, 0, 0};
  std::array<double, 3> hi{0, 0, 0};
  // The setup's Safe Height as a work Z; none: not known.
  std::optional<double> safe;
  gp_Pnt at(double wx, double wy, double wz) const {
    return gp_Pnt(origin[0] + wx * x[0] + wy * y[0] + wz * z[0], origin[1] + wx * x[1] + wy * y[1] + wz * z[1],
                  origin[2] + wx * x[2] + wy * y[2] + wz * z[2]);
  }
};

std::optional<CamWork> camWorkOf(const QJsonObject& setup) {
  const QJsonObject work = setup.value(QStringLiteral("work")).toObject();
  const auto vec = [&work](const char* key, std::array<double, 3>& out) {
    const QJsonArray a = work.value(QLatin1String(key)).toArray();
    if (a.size() != 3) {
      return false;
    }
    out = {a[0].toDouble(), a[1].toDouble(), a[2].toDouble()};
    return true;
  };
  CamWork w;
  if (!vec("origin", w.origin) || !vec("x", w.x) || !vec("y", w.y) || !vec("z", w.z) || !vec("stock_min", w.lo) ||
      !vec("stock_max", w.hi)) {
    return std::nullopt;
  }
  if (const QJsonValue safe = work.value(QStringLiteral("safe_z")); safe.isDouble()) {
    w.safe = safe.toDouble();
  }
  return w;
}

// The heights shown, in order, with their colours.
struct CamHeight {
  const char* key;
  ColorRole role;
  // Its name on its plane in the view.
  const char* label;
};
const CamHeight kCamHeights[] = {{"clearance", ColorRole::Input1, QT_TRANSLATE_NOOP("MainWindow", "Clearance")},
                                 {"retract", ColorRole::Input2, QT_TRANSLATE_NOOP("MainWindow", "Retract")},
                                 {"feed_height", ColorRole::Input3, QT_TRANSLATE_NOOP("MainWindow", "Feed Height")},
                                 {"top", ColorRole::Input4, QT_TRANSLATE_NOOP("MainWindow", "Top")},
                                 {"bottom", ColorRole::PreviewTarget, QT_TRANSLATE_NOOP("MainWindow", "Bottom")}};

// A plane of the stock's size at the work Z `z`, named `label` with its Z.
ViewZone camHeightPlane(const CamWork& work, double z, ColorRole role, float fill, const QString& label,
                        const CommandContext& context) {
  ViewZone zone;
  zone.role = role;
  zone.filled = true;
  zone.fill = fill;
  zone.points = {work.at(work.lo[0], work.lo[1], z), work.at(work.hi[0], work.lo[1], z),
                 work.at(work.hi[0], work.hi[1], z), work.at(work.lo[0], work.hi[1], z)};
  zone.label = MainWindow::tr("%1 Z%2").arg(label, cmd::lengthText(z, context));
  return zone;
}

// A height's work Z: typed, else its Auto value as the model last gave it.
std::optional<double> camHeightValue(const CamAutoValues& cache, const CommandState& state, const char* key) {
  const QString id = QString::fromLatin1(key);
  if (!state.text(id).trimmed().isEmpty()) {
    const double v = state.value(id);
    if (std::isfinite(v)) {
      return v;
    }
  }
  const QJsonValue v = cache.values.value(id).toObject().value(QStringLiteral("value"));
  if (v.isDouble()) {
    return v.toDouble();
  }
  return std::nullopt;
}

// The Clearance the toolpath is made with: a setup's Clamp Height above the
// one typed raises it (cam_op_levels in core/model-cam/src/document/cam.rs).
std::optional<double> camClearanceNow(const CamAutoValues& cache, const CommandState& state) {
  const std::optional<double> clearance = camHeightValue(cache, state, "clearance");
  const std::optional<double> clamp = camHeightValue(cache, state, "clamp_height");
  return clearance && clamp ? std::max(*clearance, *clamp) : clearance;
}

// The heights' refusals the panel can see itself, each with its one sure
// fix (idea A1): the words, the field to set and its value;
// an empty text clears the field (Feed Height then follows Retract).
struct CamHeightFix {
  QString words;
  QString label;
  QString key;
  QString text;
  double value = 0.0;
};

// The stock's box of the setup a panel is on, in its work coordinates.
std::optional<CamWork> camWorkIn(const CommandState& state) {
  return camWorkOf(setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()));
}

// The Retract as it follows the heights now: an Auto one stands above the
// Top by what the model last said, never over the Clearance (its last
// answer may be from before the Clearance or the Top changed).
std::optional<double> camRetractNow(const CamAutoValues& cache, const CommandState& state) {
  const std::optional<double> given = camHeightValue(cache, state, "retract");
  if (!state.text(QStringLiteral("retract")).trimmed().isEmpty()) {
    return given;
  }
  const std::optional<double> clearance = camClearanceNow(cache, state);
  const std::optional<double> top = camHeightValue(cache, state, "top");
  const QJsonValue above =
      cache.values.value(QStringLiteral("retract")).toObject().value(QStringLiteral("above"));
  if (clearance && top && above.isDouble()) {
    return std::min(*top + above.toDouble(), *clearance);
  }
  return given && clearance ? std::min(*given, *clearance) : given;
}

// How far a height may be dragged: Clearance, Retract, Feed Height, Top and
// Bottom stay in that order, and the Clearance above the stock. An Auto
// height that follows another one does not hold it.
std::pair<double, double> camHeightRange(const CamAutoValues& cache, const CommandState& state, const CamWork& work,
                                         const QString& key) {
  constexpr double kAny = std::numeric_limits<double>::infinity();
  // The least a dragged Clearance stays above the stock (mm).
  constexpr double kAboveStock = 1.0;
  const auto value = [&](const char* id) { return camHeightValue(cache, state, id); };
  const auto typed = [&](const char* id) {
    return state.text(QLatin1String(id)).trimmed().isEmpty() ? std::nullopt : value(id);
  };
  double least = -kAny;
  double most = kAny;
  const auto above = [&](const std::optional<double>& v) { least = std::max(least, v.value_or(-kAny)); };
  const auto below = [&](const std::optional<double>& v) { most = std::min(most, v.value_or(kAny)); };
  if (key == QLatin1String("clearance")) {
    least = work.hi[2] + kAboveStock;
    above(value("top"));
    above(typed("retract"));
    above(typed("feed_height"));
    above(value("clamp_height"));
  } else if (key == QLatin1String("retract")) {
    above(value("top"));
    above(typed("feed_height"));
    below(camClearanceNow(cache, state));
  } else if (key == QLatin1String("feed_height")) {
    above(value("top"));
    below(camRetractNow(cache, state));
  } else if (key == QLatin1String("top")) {
    above(value("bottom"));
    below(camClearanceNow(cache, state));
    below(typed("retract"));
    below(typed("feed_height"));
  } else if (key == QLatin1String("bottom")) {
    below(value("top"));
  }
  // The others out of order already: only up, out of the material.
  return {least, most < least ? kAny : most};
}

// The heights in `unit`, the design's length unit (mitcad#6478).
std::vector<CamHeightFix> camHeightFixes(const CamAutoValues& cache, const CommandState& state, const QString& unit) {
  std::vector<CamHeightFix> fixes;
  const auto value = [&](const char* key) { return camHeightValue(cache, state, key); };
  const auto shown = [&unit](double v) { return cam::heightText(v, unit); };
  const auto field = [&unit](double v) { return cam::heightFieldText(v, unit); };
  const std::optional<double> clearance = camClearanceNow(cache, state);
  const std::optional<double> retract = camRetractNow(cache, state);
  const std::optional<double> top = value("top");
  // An Auto Retract follows the others: it is never the one to change.
  const bool retractTyped = !state.text(QStringLiteral("retract")).trimmed().isEmpty();
  const bool feedTyped = !state.text(QStringLiteral("feed_height")).trimmed().isEmpty();
  const std::optional<double> feed = feedTyped ? value("feed_height") : std::nullopt;
  constexpr double kSame = 1e-9;
  if (retractTyped && retract && top && *retract < *top - kSame) {
    fixes.push_back({MainWindow::tr("The Retract Height is below the Top."),
                     MainWindow::tr("Use Retract %1").arg(shown(*top)), QStringLiteral("retract"), field(*top), *top});
  }
  // The Clearance at or above the Retract, and above the stock.
  const std::optional<CamWork> work = camWorkIn(state);
  const std::optional<double> stock = work ? std::optional<double>(work->hi[2]) : std::nullopt;
  const bool underRetract = clearance && retractTyped && retract && *clearance < *retract - kSame;
  const bool underTop = clearance && top && *clearance < *top - kSame;
  const bool inStock = clearance && stock && *clearance <= *stock + kSame;
  if (underRetract || underTop || inStock) {
    CamHeightFix fix;
    fix.words = underRetract ? MainWindow::tr("The Clearance Height is below the Retract Height.")
                : inStock    ? MainWindow::tr("The Clearance Height is not above the stock.")
                             : MainWindow::tr("The Clearance Height is below the Top.");
    fix.key = QStringLiteral("clearance");
    // The least that puts it right: a typed Retract, the Top.
    double least = -std::numeric_limits<double>::infinity();
    if (retractTyped && retract) {
      least = *retract;
    }
    if (top) {
      least = std::max(least, *top);
    }
    if (!stock || least > *stock + kSame) {
      fix.value = least;
      fix.text = field(least);
      fix.label = MainWindow::tr("Use Clearance %1").arg(shown(least));
    } else if (work->safe && *work->safe > *stock + kSame) {
      // Empty: the setup's Safe Height above the stock.
      fix.label = MainWindow::tr("Use Clearance Auto (%1)").arg(shown(*work->safe));
    } else {
      fix.value = stock.value_or(0.0) + 1.0;
      fix.text = field(fix.value);
      fix.label = MainWindow::tr("Use Clearance %1").arg(shown(fix.value));
    }
    fixes.push_back(fix);
  }
  if (feed && retract && *feed > *retract + kSame) {
    fixes.push_back({MainWindow::tr("The Feed Height is above the Retract Height."),
                     MainWindow::tr("Clear Feed Height (follows Retract)"), QStringLiteral("feed_height"), QString(),
                     0.0});
  } else if (feed && top && *feed < *top - kSame) {
    fixes.push_back({MainWindow::tr("The Feed Height is below the Top."),
                     MainWindow::tr("Use Feed Height %1").arg(shown(*top)), QStringLiteral("feed_height"), field(*top),
                     *top});
  }
  return fixes;
}

QJsonObject camAutoValues(CamAutoValues& cache, const CommandState& state, const CommandContext& context,
                          const QString& type);

// A feed or speed as the panel has it (mm/min, rpm): typed, else its Auto
// value as the model gives it.
std::optional<double> camFeedValue(CamAutoValues& cache, const CommandState& state, const CommandContext& context,
                                   const QString& type, const char* key) {
  const QString id = QString::fromLatin1(key);
  if (!state.text(id).trimmed().isEmpty()) {
    const double v = state.value(id);
    return std::isfinite(v) ? std::optional<double>(v) : std::nullopt;
  }
  const QJsonValue v =
      camAutoValues(cache, state, context, type).value(id).toObject().value(QStringLiteral("value"));
  return v.isDouble() ? std::optional<double>(v.toDouble()) : std::nullopt;
}

// A drilling's feed per revolution (calculator S3b): its plunge feed (the
// feed it drills at) over its spindle speed; none when either is not known.
std::optional<double> camDrillFeedPerRev(CamAutoValues& cache, const CommandState& state,
                                         const CommandContext& context, const QString& type) {
  const std::optional<double> rpm = camFeedValue(cache, state, context, type, "spindle_rpm");
  const std::optional<double> plunge = camFeedValue(cache, state, context, type, "plunge_feed");
  if (!rpm || !plunge || !(*rpm > 0.0)) {
    return std::nullopt;
  }
  return *plunge / *rpm;
}

// A drilling tool's cone (idea I7): the half of its included angle
// (radians) and its tip's diameter, and its own diameter; none when it is
// no spot drill, chamfer mill or countersink.
struct CamCone {
  double halfAngle = 0.0;
  double tip = 0.0;
  double diameter = 0.0;
};

std::optional<CamCone> camChamferCone(const CommandState& state) {
  const QJsonObject tool = cam::toolOf(toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt()),
                                       state.choice(QStringLiteral("tool")).toInt());
  const QJsonObject shape = tool.value(QStringLiteral("shape")).toObject();
  const QString kind = str(shape, "kind");
  double angle = 0.0;
  double tip = 0.0;
  if (kind == QStringLiteral("spot_drill")) {
    angle = shape.value(QStringLiteral("point_angle")).toDouble(90.0);
  } else if (kind == QStringLiteral("chamfer") || kind == QStringLiteral("countersink")) {
    angle = shape.value(QStringLiteral("angle")).toDouble(90.0);
    tip = shape.value(QStringLiteral("tip_diameter")).toDouble(0.0);
  } else {
    return std::nullopt;
  }
  if (!(angle > 1.0 && angle < 179.0)) {
    return std::nullopt;
  }
  constexpr double kPi = 3.14159265358979323846;
  return CamCone{angle / 2.0 * kPi / 180.0, tip, tool.value(QStringLiteral("diameter")).toDouble()};
}

// What is wrong with a typed Chamfer Diameter for the tool's cone; empty
// when it is fine (idea I7). Its lengths in `unit`.
QString camChamferProblem(const CommandState& state, double diameter, const QString& unit) {
  const std::optional<CamCone> cone = camChamferCone(state);
  if (!cone) {
    return {};
  }
  if (!(diameter > cone->tip + 1e-9)) {
    return cam::chamferUnderTipText(cone->tip, unit);
  }
  if (cone->diameter > 0.0 && diameter > cone->diameter + 1e-9) {
    return cam::chamferOverConeText(cone->diameter, unit);
  }
  return {};
}

// Chamfer Diameter typed on a drilling with a spot drill, chamfer mill or
// countersink (idea I7): the Bottom set so that the cone cuts a chamfer
// that wide at the Top.
void camApplyChamferDiameter(CamAutoValues& cache, CommandState& state, const CommandContext& context) {
  if (state.text(QStringLiteral("chamfer_diameter")).trimmed().isEmpty()) {
    return;
  }
  const double diameter = state.value(QStringLiteral("chamfer_diameter"));
  const std::optional<CamCone> cone = camChamferCone(state);
  if (!std::isfinite(diameter) || !cone || !camChamferProblem(state, diameter, context.lengthUnit()).isEmpty()) {
    return;
  }
  const std::optional<double> top = camHeightValue(cache, state, "top");
  if (!top) {
    return;
  }
  const double depth = (diameter - cone->tip) / 2.0 / std::tan(cone->halfAngle);
  const double bottom = std::round((*top - depth) * 10000.0) / 10000.0;
  state.setText(QStringLiteral("bottom"), cmd::lengthText(bottom, context));
  state.setExpression(QStringLiteral("bottom"), cmd::lengthText(bottom, context));
  state.setValue(QStringLiteral("bottom"), bottom);
  qInfo().noquote() << QStringLiteral("CAM chamfer diameter %1 mm: bottom %2 mm (depth %3)")
                           .arg(diameter)
                           .arg(bottom)
                           .arg(depth);
}

// Feed per Rev typed on a drilling: its Plunge Feed per Minute set from it
// and the spindle speed, rounded down to a whole mm/min as the calculator
// does; the program keeps the feed per minute (calculator S3b).
void camApplyFeedPerRev(CamAutoValues& cache, CommandState& state, const CommandContext& context,
                        const QString& type) {
  if (state.text(QStringLiteral("feed_per_rev")).trimmed().isEmpty()) {
    return;
  }
  const double perRev = state.value(QStringLiteral("feed_per_rev"));
  const std::optional<double> rpm = camFeedValue(cache, state, context, type, "spindle_rpm");
  // No drill feeds more than 5 mm a turn: such a value is a slip ("0.15 m"
  // while "0.15 mm" is being typed) and sets nothing.
  constexpr double kMostPerRev = 5.0;
  if (!std::isfinite(perRev) || !(perRev > 0.0) || perRev > kMostPerRev || !rpm || !(*rpm > 0.0)) {
    return;
  }
  const double plunge = std::max(1.0, std::floor(perRev * *rpm + 1e-9));
  state.setText(QStringLiteral("plunge_feed"), cmd::lengthText(plunge, context));
  state.setExpression(QStringLiteral("plunge_feed"), cmd::lengthText(plunge, context));
  state.setValue(QStringLiteral("plunge_feed"), plunge);
  qInfo().noquote() << QStringLiteral("CAM drill feed per rev %1 mm at %2 rpm: plunge %3 mm/min")
                           .arg(perRev)
                           .arg(*rpm)
                           .arg(plunge);
}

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
    qWarning().noquote() << QStringLiteral("CAM operation Auto values not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
  qDebug().noquote() << QStringLiteral("CAM operation panel %1 Auto values: %2")
                            .arg(type, QString::fromUtf8(compactJson(cache.values)));
  return cache.values;
}

// The places a Drill's suggested tool is not looked for in (HR1: its
// Search list's unticked places), kept for every design.
QStringList holeToolSkip() {
  return QSettings().value(QStringLiteral("cam/holeToolSkip")).toStringList();
}

// A Drill panel's tool for its holes (HR1), from cam_holes' `tool`: what
// its note row offers. Each action's id with its words.
struct HoleToolOffer {
  QString text;
  QString notice;
  QList<QPair<QString, QString>> actions; // {id, words}
};

// The diameter of the panel's tool (0: none found).
double panelToolDiameter(const CommandState& state) {
  const QJsonObject setup = setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  for (const QJsonValue& m : camData(state).value(QStringLiteral("machines")).toArray()) {
    if (str(m.toObject(), "id") != str(setup, "machine")) {
      continue;
    }
    for (const QJsonValue& t :
         m.toObject().value(QStringLiteral("tools")).toObject().value(QStringLiteral("tools")).toArray()) {
      if (QString::number(t.toObject().value(QStringLiteral("number")).toInt()) == state.choice(QStringLiteral("tool"))) {
        return t.toObject().value(QStringLiteral("diameter")).toDouble();
      }
    }
  }
  return 0.0;
}

// How far the panel's drill is over its holes (plain holes of one
// diameter; 0: not over, or not known).
double panelToolOver(const QJsonObject& answer, const CommandState& state) {
  const QJsonObject tool = answer.value(QStringLiteral("tool")).toObject();
  const QJsonArray diameters = tool.value(QStringLiteral("diameters")).toArray();
  if (diameters.size() != 1 || tool.value(QStringLiteral("threaded")).toBool()) {
    return 0.0;
  }
  const double over = panelToolDiameter(state) - diameters.at(0).toDouble();
  return over > 1e-3 ? over : 0.0;
}

// Its sizes in `unit`, the design's length unit (mitcad#6478).
HoleToolOffer holeToolOffer(const QJsonObject& answer, const CommandState& state, const QString& unit) {
  HoleToolOffer offer;
  const QJsonObject tool = answer.value(QStringLiteral("tool")).toObject();
  if (tool.isEmpty() || tool.value(QStringLiteral("holes")).toInt() == 0) {
    return offer;
  }
  const QString message = cam::camMessage(userText(str(tool, "message")), unit);
  const QJsonObject pick = tool.value(QStringLiteral("pick")).toObject();
  const QString from = str(pick, "from");
  const QString current = state.choice(QStringLiteral("tool"));
  const bool here = from == QStringLiteral("setup") || from == QStringLiteral("machine");
  const QString number = QString::number(pick.value(QStringLiteral("number")).toInt());
  const bool chosen = here && number == current;
  // The panel's own drill over plain holes, not accepted: said first.
  const double over = panelToolOver(answer, state);
  if (over > 0.0 && !state.checked(QStringLiteral("oversize_ok"))) {
    offer.notice =
        cam::drillOverText(over, tool.value(QStringLiteral("diameters")).toArray().at(0).toDouble(), unit);
  }
  // Several sizes: one Drill each (HR2).
  if (tool.value(QStringLiteral("diameters")).toArray().size() > 1) {
    offer.notice = message;
    offer.actions.append({QStringLiteral("hole_operations"),
                          QCoreApplication::translate("CamHoleTool", "Make Hole Operations…")});
    offer.actions.append({QStringLiteral("search"), QCoreApplication::translate("CamHoleTool", "Search…")});
    return offer;
  }
  if (pick.isEmpty()) {
    // Nothing fits: make it, or pick another; nothing guessed.
    offer.notice = offer.notice.isEmpty() ? message : offer.notice + QLatin1Char(' ') + message;
    if (tool.contains(QStringLiteral("make"))) {
      offer.actions.append({QStringLiteral("make"), QCoreApplication::translate("CamHoleTool", "Make This Tool")});
    }
    offer.actions.append({QStringLiteral("pick"), QCoreApplication::translate("CamHoleTool", "Pick a Tool…")});
  } else {
    if (tool.contains(QStringLiteral("oversize")) && offer.notice.isEmpty() && !chosen) {
      offer.notice = message;
    } else if (chosen) {
      offer.text = QCoreApplication::translate("CamHoleTool", "Suggested and chosen: %1").arg(message);
    } else {
      offer.text = QCoreApplication::translate("CamHoleTool", "Suggested: %1").arg(message);
    }
    if (here && !chosen) {
      offer.actions.append({QStringLiteral("use"), QCoreApplication::translate("CamHoleTool", "Use T%1").arg(number)});
    } else if (from == QStringLiteral("crib")) {
      offer.actions.append(
          {QStringLiteral("crib"), QCoreApplication::translate("CamHoleTool", "Add the Crib's T%1").arg(number)});
    } else if (!here) {
      offer.actions.append({QStringLiteral("library"),
                            QCoreApplication::translate("CamHoleTool", "Add from %1…").arg(str(pick, "place"))});
    }
  }
  offer.actions.append({QStringLiteral("search"), QCoreApplication::translate("CamHoleTool", "Search…")});
  return offer;
}

// The line under a Drill panel's Selection Mode (H1b): the holes the
// drilling drills as cam_holes tells them, asked once for each state of
// its fields; none with Selected Holes.
// Its answer is kept for the holes lit in the view (A3), with
// Selected Holes too.
struct CamHoleCount {
  QByteArray asked;
  QString text;
  QJsonObject answer;
};

QString camHoleCount(CamHoleCount& cache, const CommandState& state, const CommandContext& context,
                     const QString& type) {
  const int setup = state.choice(QStringLiteral("setup")).toInt();
  if (setupOnLathe(state) || setupOf(camData(state), setup).isEmpty()) {
    cache.answer = QJsonObject();
    return {};
  }
  const bool picked = state.choice(QStringLiteral("hole_mode")) == QStringLiteral("picked");
  QString why;
  QString input;
  const QJsonObject fields = operationFields(state, type, &why, &input, true);
  if (fields.isEmpty()) {
    cache.answer = QJsonObject();
    qDebug().noquote() << QStringLiteral("CAM Drill panel holes: fields refused at %1: %2")
                              .arg(input, logname::text(why));
    return picked ? QString() : why;
  }
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_holes")},
                    {QStringLiteral("setup"), setup},
                    {QStringLiteral("changes"), fields}};
  const QJsonObject edited = state.object(QStringLiteral("edited"));
  if (!edited.isEmpty()) {
    asked.insert(QStringLiteral("operation"), idOf(edited));
  }
  // The drill for the holes (HR1), while Suggest Tool from Holes is on.
  if (type == QStringLiteral("drill") && state.checked(QStringLiteral("suggest_tool"))) {
    QJsonObject search{{QStringLiteral("skip"), QJsonArray::fromStringList(holeToolSkip())}};
    for (const char* key : {"smaller", "larger"}) {
      const QString id = QStringLiteral("drill_") + QLatin1String(key);
      if (!state.text(id).trimmed().isEmpty() && std::isfinite(state.value(id))) {
        search.insert(QLatin1String(key), state.value(id));
      }
    }
    asked.insert(QStringLiteral("tool_search"), search);
  }
  const QByteArray key = compactJson(asked);
  if (key == cache.asked) {
    return picked ? QString() : cache.text;
  }
  cache.asked = key;
  cache.text.clear();
  cache.answer = QJsonObject();
  QString refusal;
  try {
    cache.answer = context.query(asked).toObject();
    cache.text = cam::holeSelectionWords(
        cache.answer, [&context](double mm) { return cmd::lengthText(mm, context); }, context.lengthUnit());
    refusal = cache.answer.value(QStringLiteral("drilled")).toObject().value(QStringLiteral("error")).toString();
  } catch (const std::exception& e) {
    refusal = QString::fromUtf8(e.what());
    cache.text = cam::camMessage(userText(refusal), context.lengthUnit());
    qDebug().noquote() << QStringLiteral("CAM Drill panel holes asked: %1").arg(QString::fromUtf8(key));
  }
  // The log has a refusal as the model writes it: in mm, with its place.
  qDebug().noquote() << QStringLiteral("CAM Drill panel holes: %1")
                            .arg(refusal.isEmpty() ? cache.text : logname::text(agentText(refusal)));
  return picked ? QString() : cache.text;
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
      qDebug().noquote() << QStringLiteral("CAM contour arrows: %1")
                                .arg(logname::text(answer.value(QStringLiteral("error")).toString()));
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM contour arrows not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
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
                                .arg(logname::text(answer.value(QStringLiteral("error")).toString()));
    }
    QStringList texts;
    for (const QJsonValue& number : answer.value(QStringLiteral("flipped_outlines")).toArray()) {
      texts << QString::number(number.toInt());
    }
    state.setText(QStringLiteral("flipped_outlines"), texts.join(QStringLiteral(", ")));
    qDebug().noquote() << QStringLiteral("CAM contour flipped outlines carried to the new picks: %1")
                              .arg(state.text(QStringLiteral("flipped_outlines")));
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM contour flipped outlines not carried: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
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
  if (low.isDouble() && high.isDouble() && str(entry, "source") == QStringLiteral("picks_by_hole")) {
    return MainWindow::tr("%1 to %2 by hole").arg(shown(low.toDouble()), shown(high.toDouble()));
  }
  if (low.isDouble() && high.isDouble()) {
    return MainWindow::tr("%1 to %2 by region").arg(shown(low.toDouble()), shown(high.toDouble()));
  }
  return {};
}

// A value of the calculator for the setup's stock and machine (mitcad#8008),
// with what held it.
QString camCalculatedSource(const QJsonObject& entry) {
  const QString material = shownMaterialName(str(entry, "material"), str(entry, "material_name"));
  const QString limit = str(entry, "limit");
  if (limit == QStringLiteral("power")) {
    return MainWindow::tr("Auto: calculated for %1 and the setup's machine, held to its spindle power").arg(material);
  }
  if (limit == QStringLiteral("max_rpm")) {
    return MainWindow::tr("Auto: calculated for %1, held to the machine's top spindle speed").arg(material);
  }
  if (limit == QStringLiteral("min_rpm")) {
    return MainWindow::tr("Auto: calculated for %1, raised to the machine's slowest spindle speed").arg(material);
  }
  if (limit == QStringLiteral("max_feed")) {
    return MainWindow::tr("Auto: calculated for %1, held to the machine's maximum feed").arg(material);
  }
  if (limit == QStringLiteral("max_feed_z")) {
    return MainWindow::tr("Auto: calculated for %1, held to the machine's maximum Z feed").arg(material);
  }
  if (limit == QStringLiteral("flutes")) {
    return MainWindow::tr("Auto: calculated for %1, held to the tool's flute length").arg(material);
  }
  return MainWindow::tr("Auto: calculated for %1 and the setup's machine").arg(material);
}

// A value the tool gives itself.
QString camToolSource(const QJsonObject& entry) {
  const QString of = str(entry, "of");
  const double share = entry.value(QStringLiteral("share")).toDouble(1.0);
  const bool whole = std::abs(share - 1.0) < 1e-9;
  const QString percent = cam::shortNumber(share * 100.0);
  if (of == QStringLiteral("cutting_data")) {
    return MainWindow::tr("Auto: the tool's speeds for %1").arg(shownMaterialName(str(entry, "material"), str(entry, "material_name")));
  }
  if (of == QStringLiteral("cutting") && !str(entry, "missing_material").isEmpty()) {
    return MainWindow::tr("Auto: the tool's cutting values; it has none for %1 (Calculate…, or Edit Tool's "
                          "Cutting Data)")
        .arg(shownMaterialName(str(entry, "missing_material"), str(entry, "missing_material_name")));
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
  if (of == QStringLiteral("tip")) {
    return whole ? MainWindow::tr("Auto: the diameter of the tool's ball tip")
                 : MainWindow::tr("Auto: %1 % of the diameter of the tool's ball tip").arg(percent);
  }
  return whole ? MainWindow::tr("Auto: the tool's diameter")
               : MainWindow::tr("Auto: %1 % of the tool's diameter").arg(percent);
}

// Where an Auto value comes from, for its field's tooltip; empty for a
// value set or one without a source of its own.
QString camAutoSource(const QJsonObject& entry, const CommandContext& context) {
  const QString source = str(entry, "source");
  if (source == QStringLiteral("calculator")) {
    return camCalculatedSource(entry);
  }
  if (source == QStringLiteral("tool")) {
    // Why the calculator did not work it out.
    const QString why = str(entry, "uncalculated");
    if (why == QStringLiteral("no_material")) {
      return MainWindow::tr("%1. Choose the setup's Stock Material to have it calculated").arg(camToolSource(entry));
    }
    if (why == QStringLiteral("no_cutting_values")) {
      return MainWindow::tr("%1. The stock's material has no cutting values to calculate with").arg(camToolSource(entry));
    }
    if (why == QStringLiteral("not_calculated")) {
      return MainWindow::tr("%1. The calculator cannot work out this cut with this tool").arg(camToolSource(entry));
    }
    return camToolSource(entry);
  }
  if (source == QStringLiteral("stock_top")) {
    return MainWindow::tr("Auto: the stock's top");
  }
  // The Ramp Feed per Minute (RF1): a share of the feed, or in an
  // operation from before it the plunge feed.
  if (source == QStringLiteral("feed")) {
    return MainWindow::tr("Auto: %1 % of the feed")
        .arg(cam::shortNumber(entry.value(QStringLiteral("share")).toDouble(0.7) * 100.0));
  }
  if (source == QStringLiteral("ramp_angle")) {
    return MainWindow::tr("Auto: goes down as fast as the plunge feed at this angle");
  }
  if (source == QStringLiteral("plunge_feed")) {
    return MainWindow::tr("Auto: the plunge feed (an operation made before the Ramp Feed per Minute)");
  }
  if (source == QStringLiteral("safe_height")) {
    return MainWindow::tr("Auto: the setup's safe height");
  }
  if (source == QStringLiteral("clamp")) {
    return MainWindow::tr("Raised to the setup's Clamp Height");
  }
  // Adaptive Clearing's No-Engagement Feedrate.
  if (source == QStringLiteral("machine_max_feed")) {
    return MainWindow::tr("Auto: the machine's maximum feed");
  }
  if (source == QStringLiteral("cutting_feed")) {
    return MainWindow::tr("Auto: the cutting feed (more than the machine's maximum feed)");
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
  // A Trace's.
  if (source == QStringLiteral("lines")) {
    return MainWindow::tr("Auto: from the lines' height");
  }
  // A Thread Milling's Bottom.
  if (source == QStringLiteral("thread")) {
    return MainWindow::tr("Auto: from the hole's thread or the picked wall");
  }
  if (source == QStringLiteral("lines_by_line")) {
    return MainWindow::tr("Auto: each line to its own depth");
  }
  // A Helical Bore's values (mitcad#6014).
  if (source == QStringLiteral("picks_by_hole")) {
    return MainWindow::tr("Auto: each hole to its own bottom");
  }
  if (source == QStringLiteral("angle")) {
    return MainWindow::tr("Auto: from the Ramping Angle, in the widest hole");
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

QPlainTextEdit* linesEdit(const QString& name, const QJsonValue& lines, const QString& tooltip, int rows = 4) {
  auto* edit = new QPlainTextEdit(linesText(lines));
  edit->setObjectName(name);
  edit->setFont(QFontDatabase::systemFont(QFontDatabase::FixedFont));
  edit->setTabChangesFocus(true);
  edit->setLineWrapMode(QPlainTextEdit::NoWrap);
  edit->setFixedHeight(edit->fontMetrics().lineSpacing() * rows + 12);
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

// What a new post may start from (Save as My Post's *Start from*): names
// and ids, and the one chosen. `again` asks to show the dialog with it.
struct PostStart {
  std::vector<std::pair<QString, QString>> choices;
  QString chosen;
  bool again = false;
};

// Save as My Post's editor: the post's name, its lines and its options.
// `save` keeps the post and answers what is wrong with it in words (empty
// when it is kept); the dialog stays open until it is kept or cancelled.
// `origin`: what a new milling post may start from; null: no choice.
bool editMyPost(QWidget* parent, const QJsonObject& post, const std::function<QString(const QJsonObject&)>& save,
                PostStart* origin) {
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
  // A milling post's rows for its other data: each puts what it shows back
  // into the post when it is saved (GitHub #1977).
  std::vector<std::function<void(QJsonObject&)>> keepers;
  // Lines, `key` of the post or of its `group`.
  const auto addLines = [&](const QString& label, const char* name, const char* group, const char* key,
                            const QString& tip, int rows) {
    const QString groupKey = QString::fromLatin1(group);
    const QString lineKey = QString::fromLatin1(key);
    const QJsonObject from = groupKey.isEmpty() ? body : body.value(groupKey).toObject();
    auto* edit = linesEdit(QString::fromLatin1(name), from.value(lineKey), tip, rows);
    form->addRow(label, edit);
    keepers.push_back([edit, groupKey, lineKey](QJsonObject& b) {
      const QJsonArray lines = linesOf(edit->toPlainText());
      if (groupKey.isEmpty()) {
        b.insert(lineKey, lines);
        return;
      }
      QJsonObject object = b.value(groupKey).toObject();
      if (lines.isEmpty()) {
        object.remove(lineKey);
      } else {
        object.insert(lineKey, lines);
      }
      b.insert(groupKey, object);
    });
    return edit;
  };
  const auto addBox = [&](const char* key, const char* name, const QString& label, const QString& tip) {
    const QString boxKey = QString::fromLatin1(key);
    auto* box = new QCheckBox(label);
    box->setObjectName(QString::fromLatin1(name));
    box->setChecked(body.value(boxKey).toBool());
    box->setToolTip(tip);
    form->addRow(QString(), box);
    keepers.push_back([box, boxKey](QJsonObject& b) { b.insert(boxKey, box->isChecked()); });
  };
  const auto addChoice = [&](const char* key, const char* name, const QString& label, const QString& tip,
                             const std::vector<std::pair<QString, QJsonValue>>& choices) {
    const QString choiceKey = QString::fromLatin1(key);
    auto* combo = new QComboBox;
    combo->setObjectName(QString::fromLatin1(name));
    for (const auto& [text, value] : choices) {
      combo->addItem(text, value.toVariant());
      if (value == body.value(choiceKey)) {
        combo->setCurrentIndex(combo->count() - 1);
      }
    }
    combo->setToolTip(tip);
    form->addRow(label, combo);
    keepers.push_back(
        [combo, choiceKey](QJsonObject& b) { b.insert(choiceKey, QJsonValue::fromVariant(combo->currentData())); });
    return combo;
  };
  // What a new post starts from: the controller's own or the plain one.
  if (origin && origin->choices.size() > 1) {
    auto* from = new QComboBox;
    from->setObjectName(QStringLiteral("camMyPostStartFrom"));
    for (const auto& [label, id] : origin->choices) {
      from->addItem(label, id);
    }
    from->setCurrentIndex(std::max(0, from->findData(origin->chosen)));
    from->setToolTip(MainWindow::tr("The post the lines below are copied from; choosing another fills them in again"));
    form->addRow(MainWindow::tr("Start from"), from);
    QObject::connect(from, &QComboBox::activated, &dialog, [&dialog, from, origin] {
      if (from->currentData().toString() != origin->chosen) {
        origin->chosen = from->currentData().toString();
        origin->again = true;
        dialog.reject();
      }
    });
  }
  auto* extension = lineEdit(QStringLiteral("camMyPostExtension"), str(body, "extension"),
                             MainWindow::tr("The program file's extension, without the dot"));
  form->addRow(MainWindow::tr("File extension"), extension);
  if (!lathe) {
    addChoice("comment_style", "camMyPostCommentStyle", MainWindow::tr("Comment style"),
              MainWindow::tr("How the program's comments are written: in parentheses or after a semicolon"),
              {{QStringLiteral("( )"), QStringLiteral("parentheses")}, {QStringLiteral(";"), QStringLiteral("semicolon")}});
    addBox("realtime_commands", "camMyPostRealtime", MainWindow::tr("Keep ?, ~ and ! out of comments and names"),
           MainWindow::tr("For a controller that acts on these characters wherever they are in the program"));
    auto* arcs = addChoice("arcs", "camMyPostArcs", MainWindow::tr("Arcs"),
                           MainWindow::tr("Arcs as G2 and G3, or as short lines within the setup's arc tolerance"),
                           {{MainWindow::tr("G2 and G3"), true}, {MainWindow::tr("Short lines"), false}});
    auto* circles = addChoice("full_circles", "camMyPostFullCircles", MainWindow::tr("Full circles"),
                              MainWindow::tr("A whole turn as one arc, or as two for a controller that takes no full circle"),
                              {{MainWindow::tr("One arc"), true}, {MainWindow::tr("Two half circles"), false}});
    const auto enableCircles = [arcs, circles] { circles->setEnabled(arcs->currentData().toBool()); };
    enableCircles();
    QObject::connect(arcs, &QComboBox::currentIndexChanged, &dialog, enableCircles);
    addLines(MainWindow::tr("Start"), "camMyPostStart", "", "start",
             MainWindow::tr("The lines before everything else, like the tape mark %"), 2);
  }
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
                             MainWindow::tr("Before the first tool change, like G53 G0 Z0 or G53 G0 Z{change_z}; "
                                            "empty: the safe height"));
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
    addLines(MainWindow::tr("First manual tool"), "camMyPostManualFirst", "", "manual_first",
             MainWindow::tr("For the tool in the spindle when a program with changes by hand starts: {tool}, {name}"), 4);
    addLines(MainWindow::tr("Pause"), "camMyPostPause", "", "pause",
             MainWindow::tr("A stop for the operator to put in a tool the rack has no slot for: {message}"), 4);
    // The next tool selected ahead of its change (mitcad#3014).
    preload = linesEdit(QStringLiteral("camMyPostPreload"), body.value(QStringLiteral("preload")),
                        MainWindow::tr("The next tool selected after a change by the changer: {tool}; empty: none"));
    form->addRow(MainWindow::tr("Next tool"), preload);
    // The length offset and the height it goes to (mitcad#4319).
    lengthOffset = linesEdit(QStringLiteral("camMyPostLengthOffset"), body.value(QStringLiteral("length_offset")),
                             MainWindow::tr("The tool length offset after a change: {tool}, {length}, {clearance}"));
    form->addRow(MainWindow::tr("Tool length offset"), lengthOffset);
    addBox("tool_length_offset", "camMyPostToolLengthOffset", MainWindow::tr("Length offset after every tool change"),
           MainWindow::tr("Unless the setup's Tool Length Offset says otherwise"));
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
  QLineEdit* dwellLimits = nullptr;
  QSpinBox* toolFrom = nullptr;
  QSpinBox* toolTo = nullptr;
  QPlainTextEdit* toolTable = nullptr;
  QPlainTextEdit* probe = nullptr;
  QPlainTextEdit* noticesMm = nullptr;
  QPlainTextEdit* noticesInch = nullptr;
  QCheckBox* oneWorkZero = nullptr;
  // What the controller does not take (mitcad#6457): key and check box.
  std::vector<std::pair<QString, QCheckBox*>> limits;
  if (!lathe) {
    dwell = lineEdit(QStringLiteral("camMyPostDwell"), str(body, "dwell"),
                     MainWindow::tr("A pause of {seconds} or {milliseconds} for the spindle's spin-up; empty: no dwell"));
    form->addRow(MainWindow::tr("Dwell"), dwell);
    QStringList limitTexts;
    for (const QJsonValue& v : body.value(QStringLiteral("dwell_limits")).toArray()) {
      limitTexts << QString::number(v.toDouble(), 'g', 10);
    }
    dwellLimits = lineEdit(QStringLiteral("camMyPostDwellLimits"), limitTexts.join(QLatin1Char(' ')),
                           MainWindow::tr("The shortest and the longest dwell in seconds; empty: no limits"));
    form->addRow(MainWindow::tr("Dwell limits"), dwellLimits);
    const QString operationTip = MainWindow::tr("%1: {operation}, {rpm}, {tool}, {name}, {length}, {diameter}. May "
                                                "not move the tool in X, Y or Z");
    addLines(MainWindow::tr("Operation start"), "camMyPostOperationStart", "", "operation_start",
             operationTip.arg(MainWindow::tr("Before each operation's first move")), 4);
    addLines(MainWindow::tr("Operation end"), "camMyPostOperationEnd", "", "operation_end",
             operationTip.arg(MainWindow::tr("After each operation's last move")), 4);
    // The drilling cycles and their lines, then the tapping cycles'.
    auto* cycles =
        addChoice("canned_cycles", "camMyPostDrillingCycles", MainWindow::tr("Drilling cycles"),
                  MainWindow::tr("None: moves. Modal: one cycle for all holes, ended by G80. Per hole: a whole line "
                                 "at each hole"),
                  {{MainWindow::tr("None"), QStringLiteral("none")},
                   {MainWindow::tr("Modal"), QStringLiteral("modal")},
                   {MainWindow::tr("Per hole"), QStringLiteral("per_hole")}});
    const QString cycleTip = MainWindow::tr("%1; empty: written as moves. Second line: what a modal cycle writes at "
                                            "later holes, else X and Y");
    const QString holeValues = QStringLiteral("{x}, {y}, {z}, {retract}, {feed}");
    const QString dwellValues = holeValues + QStringLiteral(", {dwell}");
    const QString peckValues = holeValues + QStringLiteral(", {peck}");
    const std::vector<QPlainTextEdit*> cycleLines = {
        addLines(MainWindow::tr("Drill (G81)"), "camMyPostDrill", "drilling", "drill", cycleTip.arg(holeValues), 2),
        addLines(MainWindow::tr("Drill with dwell (G82)"), "camMyPostDrillDwell", "drilling", "dwell",
                 cycleTip.arg(dwellValues), 2),
        addLines(MainWindow::tr("Peck drill (G83)"), "camMyPostDrillPeck", "drilling", "peck", cycleTip.arg(peckValues), 2),
        addLines(MainWindow::tr("Chip breaking (G73)"), "camMyPostDrillChipBreak", "drilling", "chip_break",
                 cycleTip.arg(peckValues), 2),
        addLines(MainWindow::tr("Ream (G85)"), "camMyPostReam", "drilling", "ream", cycleTip.arg(holeValues), 2),
        addLines(MainWindow::tr("Bore with dwell (G89)"), "camMyPostBore", "drilling", "bore", cycleTip.arg(dwellValues),
                 2)};
    const auto enableCycles = [cycles, cycleLines] {
      for (QPlainTextEdit* edit : cycleLines) {
        edit->setEnabled(cycles->currentData().toString() != QStringLiteral("none"));
      }
    };
    enableCycles();
    QObject::connect(cycles, &QComboBox::currentIndexChanged, &dialog, enableCycles);
    const QString tapTip = MainWindow::tr("%1: {x}, {y}, {depth}, {retract}, {pitch}, {dwell}, {feed}, {rpm}; empty: "
                                          "refuses such a tap");
    addLines(MainWindow::tr("Tap (G84)"), "camMyPostTapRight", "tapping", "right",
             tapTip.arg(MainWindow::tr("A right-hand tap in a floating holder")), 2);
    addLines(MainWindow::tr("Left-hand tap (G74)"), "camMyPostTapLeft", "tapping", "left",
             tapTip.arg(MainWindow::tr("A left-hand tap in a floating holder")), 2);
    auto* rigidRight = addLines(MainWindow::tr("Rigid tap (G84)"), "camMyPostRigidTapRight", "tapping", "rigid_right",
                                tapTip.arg(MainWindow::tr("A right-hand tap with Rigid Tapping")), 2);
    auto* rigidLeft = addLines(MainWindow::tr("Rigid left-hand tap (G74)"), "camMyPostRigidTapLeft", "tapping",
                               "rigid_left", tapTip.arg(MainWindow::tr("A left-hand tap with Rigid Tapping")), 2);
    auto* synchronised = new QCheckBox(MainWindow::tr("Rigid tapping by G33.1"));
    synchronised->setObjectName(QStringLiteral("camMyPostRigidTapG33"));
    synchronised->setChecked(
        body.value(QStringLiteral("tapping")).toObject().value(QStringLiteral("synchronised")).toBool());
    synchronised->setToolTip(MainWindow::tr("LinuxCNC's tapping in step with the spindle, in place of the rigid tap's lines"));
    form->addRow(QString(), synchronised);
    const auto enableRigid = [synchronised, rigidRight, rigidLeft] {
      rigidRight->setEnabled(!synchronised->isChecked());
      rigidLeft->setEnabled(!synchronised->isChecked());
    };
    enableRigid();
    QObject::connect(synchronised, &QCheckBox::toggled, &dialog, enableRigid);
    keepers.push_back([synchronised](QJsonObject& b) {
      QJsonObject tapping = b.value(QStringLiteral("tapping")).toObject();
      tapping.remove(QStringLiteral("synchronised"));
      if (synchronised->isChecked()) {
        tapping.insert(QStringLiteral("synchronised"), true);
        tapping.remove(QStringLiteral("rigid_right"));
        tapping.remove(QStringLiteral("rigid_left"));
      }
      b.insert(QStringLiteral("tapping"), tapping);
    });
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
    const auto addLimit = [&](const char* key, const char* name, const QString& label, const QString& tip) {
      auto* box = new QCheckBox(label);
      box->setObjectName(QString::fromLatin1(name));
      box->setChecked(body.value(QString::fromLatin1(key)).toBool());
      box->setToolTip(tip);
      form->addRow(QString(), box);
      limits.emplace_back(QString::fromLatin1(key), box);
    };
    addLimit("millimeters_only", "camMyPostMillimetersOnly", MainWindow::tr("Programs in millimeters only"),
             MainWindow::tr("Refuses a program in inches"));
    addLimit("no_manual_change", "camMyPostNoManualChange", MainWindow::tr("No stop for a tool change by hand"),
             MainWindow::tr("Refuses a program that needs another tool put in by hand"));
    addLimit("flat_arcs", "camMyPostFlatArcs", MainWindow::tr("Helix turns as short lines"),
             MainWindow::tr("Writes an arc that also moves Z as lines within the arc tolerance"));
    addLimit("no_tool_changer", "camMyPostNoToolChanger", MainWindow::tr("No tool changer"),
             MainWindow::tr("Refuses a machine with a tool changer"));
    addLimit("no_dwell", "camMyPostNoDwell", MainWindow::tr("No dwell"),
             MainWindow::tr("Writes no wait for the spindle and refuses an operation that waits"));
    addLimit("work_zero_end", "camMyPostWorkZeroEnd", MainWindow::tr("End above the work zero"),
             MainWindow::tr("Goes to X0 Y0 at the safe height before the program's end"));
    addLimit("offset_in_tool_numbers", "camMyPostOffsetInToolNumbers",
             MainWindow::tr("Length offset within the tool numbers"),
             MainWindow::tr("Refuses a length offset for a tool outside the tool numbers"));
    addLimit("work_offset_per_copy", "camMyPostWorkOffsetPerCopy", MainWindow::tr("Work offset per copy"),
             MainWindow::tr("Writes each copy of a pattern in its own work offset; off: refuses such a pattern"));
  }
  if (!lathe) {
    addLines(MainWindow::tr("Park"), "camMyPostPark", "", "park",
             MainWindow::tr("To the machine's park position at the end: {x}, {y}, {z}; empty: not written"), 4);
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
  QSpinBox* feedDigitsMm = nullptr;
  QSpinBox* feedDigitsInch = nullptr;
  if (!lathe) {
    feedDigitsMm = digitsBox(QStringLiteral("camMyPostFeedDecimalsMm"), numbers.value(QStringLiteral("feed_mm")).toInt(1),
                             MainWindow::tr("The decimals of feeds in a program in millimeters"));
    form->addRow(MainWindow::tr("Feed decimals in mm"), feedDigitsMm);
    feedDigitsInch =
        digitsBox(QStringLiteral("camMyPostFeedDecimalsInch"), numbers.value(QStringLiteral("feed_inch")).toInt(2),
                  MainWindow::tr("The decimals of feeds in a program in inches"));
    form->addRow(MainWindow::tr("Feed decimals in inches"), feedDigitsInch);
  }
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
    b.insert(QStringLiteral("extension"), extension->text().trimmed());
    for (const auto& keep : keepers) {
      keep(b);
    }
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
      const QStringList limitWords =
          dwellLimits->text().split(QRegularExpression(QStringLiteral("[\\s,;]+")), Qt::SkipEmptyParts);
      if (limitWords.isEmpty()) {
        b.remove(QStringLiteral("dwell_limits"));
      } else {
        QJsonArray seconds;
        for (const QString& word : limitWords) {
          bool ok = false;
          const double v = word.toDouble(&ok);
          if (ok && std::isfinite(v)) {
            seconds.append(v);
          }
        }
        if (seconds.size() != 2 || limitWords.size() != 2) {
          error->setText(MainWindow::tr("Type the dwell limits as two numbers in seconds: the shortest and the longest."));
          error->show();
          return;
        }
        b.insert(QStringLiteral("dwell_limits"), seconds);
      }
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
      for (const auto& [key, box] : limits) {
        if (box->isChecked()) {
          b.insert(key, true);
        } else {
          b.remove(key);
        }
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
      digits.insert(QStringLiteral("feed_mm"), feedDigitsMm->value());
      digits.insert(QStringLiteral("feed_inch"), feedDigitsInch->value());
    }
    b.insert(QStringLiteral("numbers"), digits);
    edited.insert(part, b);
    const QString problem = save(edited);
    if (!problem.isEmpty()) {
      error->setText(problem);
      error->show();
      qInfo().noquote() << QStringLiteral("CAM my post refused: %1").arg(logname::text(problem));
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

// What the user chose when the post gate (H8) held a program.
enum class HeldProgram { Cancel, Show, WriteAnyway };

// A rack changer's own moves that the check before Post Process could not
// check (mitcad#6620), in words after a message; empty when it did.
QString uncheckedToolChanges(const QJsonObject& posted) {
  const QString why = cam::toolChangesNotChecked(posted);
  return why.isEmpty() ? QString() : QLatin1Char(' ') + why;
}

// The post gate (hole-making plan H8): the program of the setup was not
// written, as Simulate finds problems in it. The problems in words, then
// Show in Simulate, Write Anyway (asked a second time) or Cancel. The
// problems' lengths in `unit`, the design's, as Simulate says them.
HeldProgram askHeldProgram(QWidget* parent, const QString& setupName, const QJsonObject& posted, const QString& unit) {
  const QJsonArray checks = posted.value(QStringLiteral("checks")).toArray();
  const QString unchecked = uncheckedToolChanges(posted);
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("camPostHeld"));
  dialog.setWindowTitle(MainWindow::tr("Post Process"));
  auto* notice = new QLabel(noticeLevelText(
      NoticeLevel::Warning,
      MainWindow::tr("Did not write the program of %1: Simulate finds %n problem(s) in it. Fix them, or write "
                     "it anyway with the problems listed at its start.",
                     nullptr, static_cast<int>(checks.size()))
          .arg(setupName) +
      unchecked));
  notice->setObjectName(QStringLiteral("camPostHeldNotice"));
  notice->setWordWrap(true);
  notice->setMargin(8);
  notice->setAutoFillBackground(true);
  QPalette palette = notice->palette();
  palette.setColor(QPalette::Window, noticeFill(NoticeLevel::Warning, palette));
  notice->setPalette(palette);
  QStringList rows;
  QStringList logged; // the log has them in mm
  for (const QJsonValue& check : checks) {
    const QString message = str(check.toObject(), "message");
    rows << cam::camMessage(message, unit);
    logged << modelMessage(message);
  }
  auto* list = new QPlainTextEdit(rows.join(QLatin1Char('\n')));
  list->setObjectName(QStringLiteral("camPostHeldProblems"));
  list->setReadOnly(true);
  list->setMinimumSize(520, 160);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  auto* show = buttons->addButton(MainWindow::tr("Show in Simulate"), QDialogButtonBox::AcceptRole);
  show->setObjectName(QStringLiteral("camPostHeldShow"));
  show->setToolTip(MainWindow::tr("Simulate the program at its first problem"));
  show->setDefault(true);
  auto* anyway = buttons->addButton(MainWindow::tr("Write Anyway…"), QDialogButtonBox::DestructiveRole);
  anyway->setObjectName(QStringLiteral("camPostHeldWrite"));
  anyway->setToolTip(MainWindow::tr("Write the program with its problems listed at its start"));
  HeldProgram choice = HeldProgram::Cancel;
  QObject::connect(show, &QPushButton::clicked, &dialog, [&dialog, &choice] {
    choice = HeldProgram::Show;
    dialog.accept();
  });
  QObject::connect(anyway, &QPushButton::clicked, &dialog, [&dialog, &choice, &setupName, &checks] {
    // A second, deliberate yes.
    if (sheetQuestion(&dialog, MainWindow::tr("Write Anyway"),
                      MainWindow::tr("Write the program of %1 with %n problem(s)? Check each in Simulate before "
                                     "it runs.",
                                     nullptr, static_cast<int>(checks.size()))
                          .arg(setupName),
                      QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) == QMessageBox::Yes) {
      choice = HeldProgram::WriteAnyway;
      dialog.accept();
    }
  });
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  auto* layout = new QVBoxLayout(&dialog);
  layout->addWidget(notice);
  layout->addWidget(list, 1);
  layout->addWidget(buttons);
  qInfo().noquote() << QStringLiteral("CAM post held: %1, %2 problem(s): %3")
                           .arg(setupName)
                           .arg(checks.size())
                           .arg(logname::text(logged.join(QStringLiteral(" | "))));
  prepareModal(&dialog);
  execDialog(&dialog);
  qInfo().noquote() << QStringLiteral("CAM post held: %1")
                           .arg(choice == HeldProgram::Show          ? QStringLiteral("show in simulate")
                                : choice == HeldProgram::WriteAnyway ? QStringLiteral("written anyway")
                                                                     : QStringLiteral("cancelled"));
  return choice;
}

// The design's post `id` in a library too, for other designs: the window's
// library, else the user's when there is one.
void keepPostInLibrary(const CamMachinesDialog::Host& host, const QString& id) {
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
  if (library.isEmpty()) {
    return;
  }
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

} // namespace

// Save as My Post (mitcad#2838; from Edit Machine's Controller too,
// mitcad#2880): declared in CamMachinesDialog.hpp.
QString saveAsMyPost(QWidget* parent, const CamMachinesDialog::Host& host, const QString& from,
                     const QString& fromLabel) {
  // A new milling post starts from the controller's or from the plain one
  // that is no controller's (GitHub #1977).
  PostStart origin;
  origin.chosen = from;
  if (!from.startsWith(QStringLiteral("my:"))) {
    origin.choices = {{fromLabel, from}, {MainWindow::tr("Generic G-code"), QStringLiteral("generic")}};
  }
  QString id;
  QString controller;
  bool kept = false;
  do {
    origin.again = false;
    QJsonObject answer;
    try {
      answer = host.query({{QStringLiteral("query"), QStringLiteral("cam_my_post_template")},
                           {QStringLiteral("dialect"), origin.chosen}})
                   .toObject();
    } catch (const std::exception& e) {
      const QString error = QString::fromUtf8(e.what());
      qInfo().noquote() << QStringLiteral("CAM my post not copied: %1: %2").arg(from, logname::text(error));
      sheetWarning(parent, MainWindow::tr("Save as My Post"),
                   MainWindow::tr("Could not copy the post of %1:\n%2").arg(fromLabel, modelMessage(userText(error))));
      return {};
    }
    id = str(answer, "id");
    controller = str(answer, "controller");
    const bool lathe = answer.value(QStringLiteral("lathe")).toBool();
    kept = editMyPost(
        parent, answer.value(QStringLiteral("post")).toObject(),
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
        },
        lathe ? nullptr : &origin);
  } while (!kept && origin.again);
  if (!kept) {
    return {};
  }
  keepPostInLibrary(host, id);
  return controller;
}

QString importPost(QWidget* parent, const CamMachinesDialog::Host& host, bool lathe) {
  const QString title = MainWindow::tr("Import Post");
  const QString path =
      dialogOpenFileName(parent, title, QString(), MainWindow::tr("MitCad post (*.json);;All files (*)"));
  if (path.isEmpty()) {
    return {};
  }
  const auto refused = [&](const QString& why) {
    qInfo().noquote() << QStringLiteral("CAM my post not imported: %1: %2")
                             .arg(logname::file(QFileInfo(path).fileName()), logname::text(why));
    sheetWarning(parent, title,
                 MainWindow::tr("Could not import %1:\n%2")
                     .arg(QDir::toNativeSeparators(path), modelMessage(userText(why))));
    return QString();
  };
  QJsonObject read;
  try {
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_my_post_read")},
                      {QStringLiteral("path"), path},
                      {QStringLiteral("lathe"), lathe}};
    if (!host.projectFolder.isEmpty()) {
      asked.insert(QStringLiteral("project"), host.projectFolder);
    }
    read = host.query(asked).toObject();
  } catch (const std::exception& e) {
    return refused(QString::fromUtf8(e.what()));
  }
  const QString id = str(read, "id");
  QJsonObject result;
  if (!host.run({{QStringLiteral("cmd"), QStringLiteral("cam_my_post_put")},
                 {QStringLiteral("id"), id},
                 {QStringLiteral("post"), read.value(QStringLiteral("post"))}},
                &result)) {
    return refused(host.lastError());
  }
  const QString controller = str(result, "controller");
  qInfo().noquote() << QStringLiteral("CAM my post imported: %1, version %2")
                           .arg(controller)
                           .arg(result.value(QStringLiteral("version")).toInt());
  keepPostInLibrary(host, id);
  return controller;
}

void exportPost(QWidget* parent, const CamMachinesDialog::Host& host, const QString& controller) {
  const QString title = MainWindow::tr("Export Post");
  QJsonObject answer;
  try {
    answer = host.query({{QStringLiteral("query"), QStringLiteral("cam_my_post_export")},
                         {QStringLiteral("dialect"), controller}})
                 .toObject();
  } catch (const std::exception& e) {
    const QString why = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM my post not exported: %1: %2").arg(controller, logname::text(why));
    sheetInformation(parent, title, modelMessage(userText(why)));
    return;
  }
  QString path = dialogSaveFileName(parent, title, str(answer, "file"), MainWindow::tr("MitCad post (*.json)"));
  if (path.isEmpty()) {
    return;
  }
  if (!path.endsWith(QStringLiteral(".json"), Qt::CaseInsensitive)) {
    path += QStringLiteral(".json");
  }
  const QByteArray bytes = str(answer, "text").toUtf8();
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(bytes) != bytes.size() || !file.commit()) {
    const QString why = file.errorString();
    qInfo().noquote() << QStringLiteral("CAM my post not exported: %1: %2").arg(controller, logname::text(why));
    sheetCritical(parent, title, MainWindow::tr("Could not write %1:\n%2").arg(QDir::toNativeSeparators(path), why));
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM my post exported: %1 to %2").arg(controller, path);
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
    qInfo().noquote() << QStringLiteral("Save as Holder refused: %1").arg(logname::text(why));
    sheetWarning(this, tr("Save as Holder"), why);
    return;
  }
  const QString label = cam::holderFromBodyText(seen.value(QStringLiteral("gauge_length")).toDouble(),
                                                seen.value(QStringLiteral("diameter")).toDouble(),
                                                seen.value(QStringLiteral("triangles")).toInt(), lengthUnit());
  const std::optional<cam::SavePlace> asked =
      cam::askSavePlace(this, tr("Save as Holder"), label, str(seen, "name"), !projectFolder().isEmpty());
  if (!asked) {
    return;
  }
  const QString name = asked->name;
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_holder_save")},
                      {QStringLiteral("body"), body},
                      {QStringLiteral("name"), name},
                      {QStringLiteral("library"), asked->library}};
  QJsonObject listed{{QStringLiteral("query"), QStringLiteral("cam_holders")}, {QStringLiteral("all"), true}};
  if (!projectFolder().isEmpty()) {
    command.insert(QStringLiteral("project"), projectFolder());
    listed.insert(QStringLiteral("project"), projectFolder());
  }
  try {
    const QJsonObject holders = query(listed).toObject();
    for (const QJsonValue& entry : holders.value(QStringLiteral("own")).toArray()) {
      const QJsonObject h = entry.toObject();
      if (str(h, "library") == asked->library &&
          str(h, "name").simplified().compare(name, Qt::CaseInsensitive) == 0) {
        if (sheetQuestion(this, tr("Save as Holder"),
                          tr("There is a holder named %1 %2. Replace it?")
                              .arg(str(h, "name"), cam::savedWhere(asked->library)),
                          QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
          return;
        }
        command.insert(QStringLiteral("replace"), true);
        command.insert(QStringLiteral("expected_revision"), str(h, "revision"));
      }
    }
  } catch (const std::exception&) {
  }
  QJsonObject saved;
  if (!runCommand(command, &saved)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM holder saved: %1, gauge length %2, %3")
                           .arg(str(saved, "name"),
                                QLocale().toString(saved.value(QStringLiteral("gauge_length")).toDouble(), 'f', 2),
                                str(saved, "path"));
  showStatus(tr("Holder %1 saved %2.").arg(str(saved, "name"), cam::savedWhere(asked->library)), NoticeLevel::Success);
}

// ---------------------------------------------------------------------------
// Save as Fixture (FX2): what holds the stock (a vise, clamps, a plate)
// saved as a design file of its own into the user's fixture library.

void MainWindow::saveAsFixture(const Selection& items) {
  QJsonArray bodies;
  QJsonArray occurrences;
  QString name;
  for (const SelectionItem& item : items) {
    if (item.kind == SelectKind::Component) {
      if (!occurrences.contains(item.occurrence)) {
        occurrences.append(item.occurrence);
      }
      if (name.isEmpty()) {
        for (const DocumentSnapshot::Component& c : std::as_const(m_snapshot.components)) {
          if (c.uid == item.owner) {
            name = c.name;
          }
        }
      }
      continue;
    }
    const QJsonValue body =
        item.occurrence.isEmpty()
            ? QJsonValue(item.owner)
            : QJsonValue(withOccurrence(QJsonObject{{QStringLiteral("body"), item.owner}}, item.occurrence));
    if (!bodies.contains(body)) {
      bodies.append(body);
    }
    if (name.isEmpty()) {
      for (const DocumentSnapshot::Body& b : std::as_const(m_snapshot.bodies)) {
        if (b.uid == item.owner) {
          name = b.name;
        }
      }
    }
  }
  const std::optional<cam::SavePlace> asked = cam::askSavePlace(
      this, tr("Save as Fixture"),
      tr("Saved as a design of its own: insert it into a job from a setup's Insert Fixture…, or from CNC Libraries › "
         "Fixtures.\n\nName:"),
      name, !projectFolder().isEmpty());
  if (!asked) {
    return;
  }
  name = asked->name;
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_fixture_save")},
                      {QStringLiteral("bodies"), bodies},
                      {QStringLiteral("occurrences"), occurrences},
                      {QStringLiteral("name"), name},
                      {QStringLiteral("library"), asked->library}};
  QJsonObject listed{{QStringLiteral("query"), QStringLiteral("cam_fixture_library")},
                     {QStringLiteral("library"), asked->library}};
  if (!projectFolder().isEmpty()) {
    command.insert(QStringLiteral("project"), projectFolder());
    listed.insert(QStringLiteral("project"), projectFolder());
  }
  try {
    const QJsonObject library = query(listed).toObject();
    for (const QJsonValue& entry : library.value(QStringLiteral("fixtures")).toArray()) {
      const QString has = str(entry.toObject(), "name");
      if (has.simplified().compare(name, Qt::CaseInsensitive) == 0) {
        if (sheetQuestion(this, tr("Save as Fixture"),
                          tr("There is a fixture named %1 %2. Replace it?").arg(has, cam::savedWhere(asked->library)),
                          QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
          return;
        }
        command.insert(QStringLiteral("replace"), true);
        command.insert(QStringLiteral("expected_revision"), str(entry.toObject(), "revision"));
      }
    }
  } catch (const std::exception&) {
  }
  QJsonObject saved;
  if (!runCommand(command, &saved)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM fixture saved: %1, %2 bodies, %3")
                           .arg(str(saved, "name"))
                           .arg(saved.value(QStringLiteral("bodies")).toInt())
                           .arg(str(saved, "path"));
  showStatus(tr("Fixture %1 saved %2.").arg(str(saved, "name"), cam::savedWhere(asked->library)), NoticeLevel::Success);
}

// ---------------------------------------------------------------------------
// Select Chain (mitcad#3013)

namespace {
// Whether the command `id` is a 3D operation that takes edges as its
// Boundary.
bool boundsSurfaces(const QString& id) {
  static const QString prefix = QStringLiteral("make.cam_");
  const QString type = id.startsWith(prefix) ? id.mid(prefix.size()) : QString();
  return machinesSurfaces(type) && type != QStringLiteral("horizontal_finish");
}
} // namespace

bool MainWindow::camChainOffered(const SelectionItem& item) const {
  // The picks that take chains of edges as outlines: Contour's Outlines,
  // 2D Chamfer's and Deburr's Edges, Pocket's and Adaptive Clearing's Areas
  // (a floor edge gives the floor's outline at its height). Not the setup's
  // axes, not Drill's round edges (points), not Rest Machining (faces and
  // profiles only), not another command's edges.
  if (!m_session || item.kind != SelectKind::Edge || item.owner.isEmpty() || item.name.isEmpty()) {
    return false;
  }
  const QString& id = m_session->def().id;
  return (id == QStringLiteral("make.cam_contour") || id == QStringLiteral("make.cam_chamfer_2d") ||
          id == QStringLiteral("make.cam_deburr") || id == QStringLiteral("make.cam_pocket") ||
          id == QStringLiteral("make.cam_adaptive") || boundsSurfaces(id)) &&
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
  // Round a 3D operation's Boundary the edges rise and fall.
  if (boundsSurfaces(m_session->def().id)) {
    request.insert(QStringLiteral("any_height"), true);
  }
  QJsonObject answer;
  try {
    answer = query(request).toObject();
  } catch (const std::exception& e) {
    // Refused (a vertical edge, a boundary that does not say which loop):
    // the reason in the status bar, the picks as they were.
    const QString why = QString::fromUtf8(e.what());
    qDebug().noquote() << QStringLiteral("Select Chain refused: %1").arg(logname::text(why));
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

bool MainWindow::camPathOffered(const SelectionItem& item) const {
  if (!camChainOffered(item)) {
    return false;
  }
  const Selection& picks = m_session->state().items(QStringLiteral("geometry"));
  return std::any_of(picks.cbegin(), picks.cend(), [&item](const SelectionItem& pick) {
    return pick.kind == SelectKind::Edge && pick.owner == item.owner && pick.occurrence == item.occurrence &&
           pick.name != item.name;
  });
}

void MainWindow::selectCamEdgePath(const SelectionItem& item) {
  if (camPathOffered(item)) {
    addCamEdges(QStringLiteral("Select Path to Here"), [this, &item] {
      return cam::edgesTo(item, m_session->state(), *camEdgeFill(), boundsSurfaces(m_session->def().id));
    });
  }
}

const std::shared_ptr<cam::EdgeFill>& MainWindow::camEdgeFill() {
  if (!m_camEdgeFill) {
    m_camEdgeFill = std::make_shared<cam::EdgeFill>();
    m_camEdgeFill->ask = [this](const QJsonObject& request) {
      QJsonObject answer;
      if (!queryWithProgress(tr("Boundary Edges"), tr("Looking for the edges between the picks"), request, answer)) {
        throw ComputationCancelled();
      }
      return answer;
    };
  }
  return m_camEdgeFill;
}

void MainWindow::addCamEdges(const QString& what, const std::function<Selection()>& find) {
  if (!m_session) {
    return;
  }
  Selection edges;
  try {
    edges = find();
  } catch (const ComputationCancelled&) {
    qDebug().noquote() << QStringLiteral("%1 canceled").arg(what);
    return;
  } catch (const std::exception& e) {
    const QString why = QString::fromUtf8(e.what());
    qDebug().noquote() << QStringLiteral("%1 refused: %2").arg(what, logname::text(why));
    showHint(modelMessage(userText(why)));
    return;
  }
  qDebug().noquote() << QStringLiteral("%1: %2 edges").arg(what).arg(edges.size());
  m_session->picked(edges, Qt::NoModifier, true);
}

// ---------------------------------------------------------------------------
// Registration

void MainWindow::registerCamCommands() {
  m_registry->add(camSetupCommand());
  for (const OperationKind& kind : kOperationKinds) {
    m_registry->add(camOperationCommand(QString::fromLatin1(kind.type)));
  }
  m_registry->add(camAdaptive3dCommand());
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
                               [this] {
                                 if (const std::optional<int> setup = camSimulateSetup()) {
                                   simulateCam(*setup);
                                 }
                               });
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
                               tr("The CNC Libraries window on the design's machines and their tools"),
                               [this] { openCamMachines(); });
  machines.keywords = {QStringLiteral("cam"),  QStringLiteral("cnc"),     QStringLiteral("machine"),
                       QStringLiteral("tool"), QStringLiteral("library"), QStringLiteral("end mill"),
                       QStringLiteral("router")};
  m_registry->add(machines);
  // Your machine library edited in place, from Tools › Libraries, also with
  // no design open (mitcad#2839).
  CommandDef library = action("tools.cam_machine_library", tr("Machine Library…"), "cnc-machines",
                              tr("The CNC Libraries window on your own machines and their tools"),
                              [this] { openCamMachineLibrary(); });
  library.mode = CommandDef::Mode::Any;
  library.keywords = {QStringLiteral("cam"),     QStringLiteral("cnc"),        QStringLiteral("machine"),
                      QStringLiteral("tool"),    QStringLiteral("my library"), QStringLiteral("library"),
                      QStringLiteral("end mill"), QStringLiteral("tool library")};
  m_registry->add(library);
  // Standard tool libraries and tool cribs (docs/cam.md), from CNC ›
  // Libraries and Tools › Libraries, also with no design open.
  CommandDef toolLibrary = action("tools.cam_tool_library", tr("Tool Library…"), "cnc-tool-library",
                                  tr("Edits tools, machines, holders, fixtures, templates and cutting data"),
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
                                    {QStringLiteral("inputs"), op.value(QStringLiteral("inputs"))},
                                    // Its tool: the panels' Tool list puts
                                    // the setup's tools first (idea C7).
                                    {QStringLiteral("tool"), op.value(QStringLiteral("tool"))},
                                    // Its kind: the V-Carves and their
                                    // clearances (mitcad#5844).
                                    {QStringLiteral("kind"), op.value(QStringLiteral("kind"))}});
    }
    setups.append(QJsonObject{{QStringLiteral("id"), idOf(setup)},
                              {QStringLiteral("name"), str(setup, "name")},
                              {QStringLiteral("machine"), str(setup, "machine")},
                              {QStringLiteral("lathe"), setup.value(QStringLiteral("lathe"))},
                              {QStringLiteral("stock_material_now"), setup.value(QStringLiteral("stock_material_now"))},
                              // Its frame and stock box: the operation
                              // panels' height planes and handles.
                              {QStringLiteral("work"), setup.value(QStringLiteral("work"))},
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
    qWarning().noquote() << QStringLiteral("CAM machines not read: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  // The shop's material lists (calculator C1): what the Stock Material
  // pickers offer first on a mill and on a router.
  QJsonObject cuttingData;
  try {
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_cutting_data")}};
    if (!projectFolder().isEmpty()) {
      asked.insert(QStringLiteral("project"), projectFolder());
    }
    // `used`: the project's lists, else the user's, else MitCad's;
    // `materials`: the design material shown for each group (mitcad#7215).
    const QJsonObject answer = query(asked).toObject();
    const QJsonObject materialLists = answer.value(QStringLiteral("used")).toObject();
    cuttingData = {{QStringLiteral("mill_materials"), materialLists.value(QStringLiteral("mill_materials"))},
                   {QStringLiteral("router_materials"), materialLists.value(QStringLiteral("router_materials"))},
                   {QStringLiteral("materials"), answer.value(QStringLiteral("materials"))}};
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("CAM cutting data not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {{QStringLiteral("setups"), setups},
          {QStringLiteral("machines"), machines},
          {QStringLiteral("dialects"), dialects},
          {QStringLiteral("cutting_data"), cuttingData},
          // The design's and the libraries' materials that are machined
          // (mitcad#7215), as the Material tool lists them.
          {QStringLiteral("stock_materials"),
           cam::stockMaterialsJson(
               cam::stockMaterials(queryLibraryItems(model(), QStringLiteral("material"), projectFolder())))},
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
  // Margins around the bodies: not with a stock body, nor with a mill's
  // fixed-size box (idea I6a) or round bar; a lathe takes the margins.
  const auto around = [](const CommandState& state) {
    const QString stock = state.choice(QStringLiteral("stock"));
    return stock != QStringLiteral("body") &&
           ((stock != QStringLiteral("fixed") && stock != QStringLiteral("round")) || onLatheMachine(state));
  };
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
  // Work zero on a mill: a point of the stock's box or of the bodies' own
  // (the model box), clicked as a dot in the view, or a point picked.
  const Choices origins = {
      {QStringLiteral("box"), QStringLiteral("Box point")},
      {QStringLiteral("point"), QStringLiteral("A point picked")},
  };
  // The dots: both boxes' (or one's) corners and the middles of their edges
  // and faces, from the work the panel's fields give (cam_setup_work), in
  // the design's coordinates; elements 0-25 the stock's, 26-51 the model's.
  const auto boxDots = [](const CommandState& state, const CommandContext& context, const QJsonObject&) {
    std::vector<Manipulator> dots;
    if (onLatheMachine(state) || state.choice(QStringLiteral("origin")) != QStringLiteral("box")) {
      return dots;
    }
    QString why;
    QString input;
    const QJsonObject fields = setupFields(state, &why, &input);
    if (fields.isEmpty()) {
      return dots;
    }
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_setup_work")}, {QStringLiteral("changes"), fields}};
    const QJsonObject edited = state.object(QStringLiteral("edited"));
    if (!edited.isEmpty()) {
      asked.insert(QStringLiteral("setup"), idOf(edited));
    }
    const QJsonObject work = context.query(asked).toObject().value(QStringLiteral("work")).toObject();
    const auto vec = [&work](const char* key) {
      const QJsonArray a = work.value(QLatin1String(key)).toArray();
      return a.size() == 3 ? std::array<double, 3>{a[0].toDouble(), a[1].toDouble(), a[2].toDouble()}
                           : std::array<double, 3>{0, 0, 0};
    };
    const auto o = vec("origin");
    const auto ax = vec("x");
    const auto ay = vec("y");
    const auto az = vec("z");
    const QString shown = state.choice(QStringLiteral("box_dots"));
    const QString chosen = state.text(QStringLiteral("box_point"));
    for (const bool model : {false, true}) {
      if (shown == (model ? QStringLiteral("stock") : QStringLiteral("model"))) {
        continue;
      }
      const QJsonArray lo = work.value(model ? QStringLiteral("model_min") : QStringLiteral("stock_min")).toArray();
      const QJsonArray hi = work.value(model ? QStringLiteral("model_max") : QStringLiteral("stock_max")).toArray();
      if (lo.size() != 3 || hi.size() != 3) {
        continue;
      }
      const QStringList& points = boxPointNames();
      for (int i = 0; i < points.size(); ++i) {
        const QStringList words = points[i].split(QLatin1Char('_'));
        const auto along = [&](int k, const QString& low, const QString& high) {
          const double a = lo[k].toDouble();
          const double b = hi[k].toDouble();
          return words.contains(low) ? a : words.contains(high) ? b : (a + b) / 2.0;
        };
        const double x = along(0, QStringLiteral("left"), QStringLiteral("right"));
        const double y = along(1, QStringLiteral("front"), QStringLiteral("back"));
        const double z = along(2, QStringLiteral("bottom"), QStringLiteral("top"));
        Manipulator dot;
        dot.kind = Manipulator::Kind::Toggle;
        dot.origin = gp_Pnt(o[0] + x * ax[0] + y * ay[0] + z * az[0], o[1] + x * ax[1] + y * ay[1] + z * az[1],
                            o[2] + x * ax[2] + y * ay[2] + z * az[2]);
        dot.element = (model ? points.size() : 0) + i;
        dot.on = chosen == (model ? QStringLiteral("model:") : QStringLiteral("stock:")) + points[i];
        dots.push_back(dot);
      }
    }
    return dots;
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
  // The Stock Material (mitcad#7215): what the fields give the stock, a new
  // setup's start (From Body; for bodies without a material an earlier
  // setup's of the same bodies, else the made default) while it is not
  // picked by hand, and the materials' swatches.
  const auto stockAnswer = std::make_shared<StockAnswer>();
  const auto stockNow = [this, stockAnswer](const CommandState& state) {
    const QJsonObject asked = stockQuestion(state, projectFolder(), false);
    const QByteArray key = QJsonDocument(asked).toJson(QJsonDocument::Compact);
    if (key != stockAnswer->asked) {
      stockAnswer->asked = key;
      stockAnswer->answer = {};
      try {
        stockAnswer->answer =
            query(asked).toObject().value(QStringLiteral("stock_material_now")).toObject();
      } catch (const std::exception& e) {
        qWarning().noquote()
            << QStringLiteral("CAM stock material not read: %1").arg(logname::text(QString::fromUtf8(e.what())));
      }
    }
    return stockAnswer->answer;
  };
  const auto startStock = [this, id = def.id](CommandState& state) {
    if (editing(state) || onLatheMachine(state) || !state.text(kStockPicked).isEmpty()) {
      return;
    }
    QJsonObject start;
    try {
      start = query(stockQuestion(state, projectFolder(), true)).toObject();
    } catch (const std::exception& e) {
      qWarning().noquote()
          << QStringLiteral("CAM stock material not read: %1").arg(logname::text(QString::fromUtf8(e.what())));
    }
    const QVector<cam::StockMaterial> materials = stockMaterials(camData(state));
    QString value = cam::stockValue(start.value(QStringLiteral("stock_material")), materials);
    const QJsonObject now = start.value(QStringLiteral("stock_material_now")).toObject();
    if (value == cam::stockFromBody() && str(now, "missing") == QStringLiteral("no_material") && panelDefaultsUsed()) {
      value = cam::madeStockValue(madeDefault(id, QStringLiteral("stock_material")), materials,
                                  camData(state).value(QStringLiteral("cutting_data")).toObject());
    }
    if (value.isEmpty()) {
      value = cam::stockFromBody();
    }
    if (value != state.choice(QStringLiteral("stock_material"))) {
      state.setChoice(QStringLiteral("stock_material"), value);
    }
    qInfo().noquote() << QStringLiteral("CAM setup panel: stock material %1").arg(value);
  };
  const auto swatches = std::make_shared<QHash<QString, QColor>>();
  // The Clamp Height's plane while it is ticked, over
  // the edited setup's stock.
  def.viewZones = [](const CommandState& state, const CommandContext& context) {
    std::vector<ViewZone> zones;
    if (onLatheMachine(state) || !state.checked(kUseClampHeight) ||
        state.text(QStringLiteral("clamp_height")).trimmed().isEmpty()) {
      return zones;
    }
    const double z = state.value(QStringLiteral("clamp_height"));
    const QJsonObject edited = state.object(QStringLiteral("edited"));
    const std::optional<CamWork> work = edited.isEmpty() ? std::nullopt : camWorkOf(setupOf(camData(state), idOf(edited)));
    if (!std::isfinite(z) || !work) {
      return zones;
    }
    zones.push_back(camHeightPlane(*work, z, ColorRole::WarningBorder,
                                   state.focusedValue() == QLatin1String("clamp_height") ? 0.30F : 0.10F,
                                   MainWindow::tr("Clamp Height"), context));
    return zones;
  };
  // Round bar (GitHub #2061) starts as the smallest bar that holds the
  // bodies' box along its Axis, and follows the Axis until a size is typed.
  const auto fillBar = [](CommandState& state, const CommandContext& context) {
    const QString shown = barFields(state);
    const bool untouched = state.text(QStringLiteral("bar_diameter")).trimmed().isEmpty() &&
                           state.text(QStringLiteral("bar_length")).trimmed().isEmpty();
    if (!roundBarStock(state) || (!untouched && shown != state.text(kBarFilled))) {
      return;
    }
    state.setChoice(QStringLiteral("stock"), QStringLiteral("around"));
    QString why;
    QString input;
    const QJsonObject fields = setupFields(state, &why, &input);
    state.setChoice(QStringLiteral("stock"), QStringLiteral("round"));
    if (fields.isEmpty()) {
      return;
    }
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_setup_work")}, {QStringLiteral("changes"), fields}};
    const QJsonObject edited = state.object(QStringLiteral("edited"));
    if (!edited.isEmpty()) {
      asked.insert(QStringLiteral("setup"), idOf(edited));
    }
    const QJsonObject work = context.query(asked).toObject().value(QStringLiteral("work")).toObject();
    const QJsonArray lo = work.value(QStringLiteral("model_min")).toArray();
    const QJsonArray hi = work.value(QStringLiteral("model_max")).toArray();
    if (lo.size() != 3 || hi.size() != 3) {
      return;
    }
    std::array<double, 3> size{};
    for (int k = 0; k < 3; ++k) {
      size[static_cast<std::size_t>(k)] = hi[k].toDouble() - lo[k].toDouble();
    }
    const QString axis = state.choice(QStringLiteral("bar_axis"));
    const cam::RoundBar bar = cam::smallestRoundBar(size, axis);
    // In the design's length unit (mitcad#6478); the log in mm.
    const QString unit = context.lengthUnit();
    fillValue(state, QStringLiteral("bar_diameter"), cam::heightFieldText(bar.diameter, unit));
    fillValue(state, QStringLiteral("bar_length"), cam::heightFieldText(bar.length, unit));
    fillValue(state, QStringLiteral("bar_top_offset"), cam::heightFieldText(bar.topOffset, unit));
    state.setText(kBarFilled, barFields(state));
    const QString mm = QStringLiteral("mm");
    qInfo().noquote() << QStringLiteral("CAM round bar stock from the bodies: %1 x %2 along %3, top offset %4")
                             .arg(cam::heightFieldText(bar.diameter, mm), cam::heightFieldText(bar.length, mm), axis,
                                  cam::heightFieldText(bar.topOffset, mm));
  };
  def.inputs = {
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: Setup and a number")),
      selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
          .withTooltip(tr("The bodies it machines; none: every body"))
          .withOnChange([startStock](CommandState& state, const CommandContext&) { startStock(state); }),
      selectionInput(QStringLiteral("fixtures"), tr("Fixtures"), SelectKind::Body, 0, 0)
          .withTooltip(tr("Bodies that hold the stock: a vise, clamps, a plate; never cut, checked for crashes"))
          .withOnChange([startStock](CommandState& state, const CommandContext&) { startStock(state); })
          .withVisible(onMill),
      choiceInput(QStringLiteral("stock"), tr("Stock"),
                  {{QStringLiteral("around"), QStringLiteral("Around the bodies")},
                   {QStringLiteral("fixed"), QStringLiteral("Fixed size")},
                   {QStringLiteral("round"), QStringLiteral("Round bar")},
                   {QStringLiteral("body"), QStringLiteral("A body")}},
                  QStringLiteral("around"))
          .withChoices([](const CommandState& state) {
            // A fixed-size box (idea I6a) and Round bar are a mill's: a
            // lathe's stock is a bar with its own fields.
            Choices choices{qMakePair(QStringLiteral("around"), QStringLiteral("Around the bodies"))};
            if (!onLatheMachine(state)) {
              choices.append(qMakePair(QStringLiteral("fixed"), QStringLiteral("Fixed size")));
              choices.append(qMakePair(QStringLiteral("round"), QStringLiteral("Round bar")));
            }
            choices.append(qMakePair(QStringLiteral("body"), QStringLiteral("A body")));
            return choices;
          })
          // Fixed size starts from the box Around the bodies gives now: its
          // size and top margin, centred.
          .withOnChange([startStock, fillBar](CommandState& state, const CommandContext& context) {
            startStock(state);
            fillBar(state, context);
            if (state.choice(QStringLiteral("stock")) != QStringLiteral("fixed") ||
                !state.text(QStringLiteral("stock_x")).trimmed().isEmpty()) {
              return;
            }
            state.setChoice(QStringLiteral("stock"), QStringLiteral("around"));
            QString why;
            QString input;
            const QJsonObject fields = setupFields(state, &why, &input);
            state.setChoice(QStringLiteral("stock"), QStringLiteral("fixed"));
            if (fields.isEmpty()) {
              return;
            }
            QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_setup_work")},
                              {QStringLiteral("changes"), fields}};
            const QJsonObject edited = state.object(QStringLiteral("edited"));
            if (!edited.isEmpty()) {
              asked.insert(QStringLiteral("setup"), idOf(edited));
            }
            const QJsonObject work = context.query(asked).toObject().value(QStringLiteral("work")).toObject();
            const QJsonArray lo = work.value(QStringLiteral("stock_min")).toArray();
            const QJsonArray hi = work.value(QStringLiteral("stock_max")).toArray();
            const QJsonArray top = work.value(QStringLiteral("model_max")).toArray();
            if (lo.size() != 3 || hi.size() != 3 || top.size() != 3) {
              return;
            }
            // In the design's length unit (mitcad#6478); the log in mm.
            const QString unit = context.lengthUnit();
            const char* ids[] = {"stock_x", "stock_y", "stock_z"};
            QStringList logged;
            for (int k = 0; k < 3; ++k) {
              const double size = hi[k].toDouble() - lo[k].toDouble();
              fillValue(state, QLatin1String(ids[k]), cam::stockSizeText(size, unit));
              logged << cam::stockSizeText(size, QStringLiteral("mm"));
            }
            fillValue(state, QStringLiteral("stock_top_offset"),
                      cam::stockSizeText(hi[2].toDouble() - top[2].toDouble(), unit));
            qInfo().noquote() << QStringLiteral("CAM fixed stock from around the bodies: %1")
                                     .arg(logged.join(QStringLiteral(" x ")));
          })
          .withHeading(tr("Stock"))
          .withTooltip(tr("Around the bodies: their box and margins. Fixed size, Round bar: sized below. A body: a "
                          "design body")),
      // A fixed-size box (idea I6a): the bought size along the work axes,
      // the bodies centred across, their top the Top Offset under its top.
      valueInput(QStringLiteral("stock_x"), tr("Size X"), ValueKind::Length, QString())
          .withTooltip(tr("The stock's size along the work X"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("stock")) == QStringLiteral("fixed") && !onLatheMachine(state);
          }),
      valueInput(QStringLiteral("stock_y"), tr("Size Y"), ValueKind::Length, QString())
          .withTooltip(tr("The stock's size along the work Y"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("stock")) == QStringLiteral("fixed") && !onLatheMachine(state);
          }),
      valueInput(QStringLiteral("stock_z"), tr("Size Z"), ValueKind::Length, QString())
          .withTooltip(tr("The stock's thickness along the work Z"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("stock")) == QStringLiteral("fixed") && !onLatheMachine(state);
          }),
      valueInput(QStringLiteral("stock_top_offset"), tr("Top Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("How far the bodies' top is under the stock's top"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("stock")) == QStringLiteral("fixed") && !onLatheMachine(state);
          }),
      // The box moved off the bodies' centre.
      valueInput(QStringLiteral("stock_x_offset"), tr("X Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("How far the stock's center is from the bodies' center along X"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("stock")) == QStringLiteral("fixed") && !onLatheMachine(state);
          }),
      valueInput(QStringLiteral("stock_y_offset"), tr("Y Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("How far the stock's center is from the bodies' center along Y"))
          .withVisible([](const CommandState& state) {
            return state.choice(QStringLiteral("stock")) == QStringLiteral("fixed") && !onLatheMachine(state);
          }),
      // A round bar (GitHub #2061): the bodies centred on its axis.
      valueInput(QStringLiteral("bar_diameter"), tr("Diameter"), ValueKind::Length, QString())
          .withTooltip(tr("The round bar's diameter"))
          .withVisible(roundBarStock),
      valueInput(QStringLiteral("bar_length"), tr("Length"), ValueKind::Length, QString())
          .withTooltip(tr("The round bar's length along its axis"))
          .withVisible(roundBarStock),
      choiceInput(QStringLiteral("bar_axis"), tr("Axis"),
                  {{QStringLiteral("x"), QStringLiteral("Along X")},
                   {QStringLiteral("y"), QStringLiteral("Along Y")},
                   {QStringLiteral("z"), QStringLiteral("Along Z (upright)")}},
                  QStringLiteral("x"))
          .withTooltip(tr("How the round bar is clamped: lying along the work X or Y, or upright"))
          .withOnChange(fillBar)
          .withVisible(roundBarStock),
      valueInput(QStringLiteral("bar_top_offset"), tr("Top Offset"), ValueKind::Length, QStringLiteral("0 mm"))
          .withTooltip(tr("How far the bodies' top is under the top of the round bar"))
          .withVisible(roundBarStock),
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
          .withOnChange([startStock](CommandState& state, const CommandContext&) { startStock(state); })
          .withVisible(onBody),
      choiceInput(QStringLiteral("stock_material"), tr("Stock Material"), {}, cam::stockFromBody())
          .withChoices([stockNow, swatches](const CommandState& state) {
            const QJsonObject now = stockNow(state);
            const QString chosen = state.choice(QStringLiteral("stock_material"));
            const QVector<cam::StockMaterial> materials =
                stockMaterialsFor(camData(state), state.choice(QStringLiteral("machine")));
            *swatches = stockColors(materials);
            Choices choices = stockChoices(materials, chosen, cam::stockName(now));
            choices.prepend(qMakePair(cam::stockFromBody(), cam::fromBodyText(now)));
            // Always offered: it clears the setup's material.
            choices.prepend(qMakePair(QString(), QStringLiteral("Not given")));
            return choices;
          })
          .withChoicePicker([](const CommandState& state) {
            return stockPickerRows(stockMaterialsFor(camData(state), state.choice(QStringLiteral("machine"))));
          })
          .withChoiceImages([swatches](const QString& value) { return stockSwatch(*swatches, value); })
          .withTooltip(tr("What the stock is made of: the operations take their tool's speeds for it"))
          .withOnChange([](CommandState& state, const CommandContext&) {
            state.setText(kStockPicked, QStringLiteral("yes"));
            const QString picked = state.choice(QStringLiteral("stock_material"));
            qInfo().noquote() << QStringLiteral("CAM setup panel: stock material %1 picked")
                                     .arg(picked.isEmpty() ? QStringLiteral("not_given") : picked);
          })
          .withVisible(onMill),
      // Whose material it is and what it cuts like, and what to see to.
      noteInput(
          QStringLiteral("stock_material_note"),
          [this, stockNow](const CommandState& state) {
            InputNote note;
            if (state.choice(QStringLiteral("stock_material")).isEmpty()) {
              return note;
            }
            const QJsonObject now = stockNow(state);
            note.text = cam::stockLine(now);
            const QString warning = str(now, "warning");
            if (!warning.isEmpty()) {
              note.notice = cam::camMessage(userText(warning), lengthUnit());
              note.noticeLevel = NoticeLevel::Warning;
              const QString help = str(now, "help");
              if (help == QStringLiteral("from_body")) {
                note.actions = {tr("From Body")};
              } else if (help == QStringLiteral("set_values")) {
                note.actions = {tr("Set Cutting Values…")};
              }
            }
            return note;
          },
          [](int, const CommandState&, const CommandContext&) {})
          .withNoteEdit([this, stockNow, stockAnswer](int, CommandState& state, const CommandContext&) {
            const QJsonObject now = stockNow(state);
            if (str(now, "help") == QStringLiteral("from_body")) {
              state.setChoice(QStringLiteral("stock_material"), cam::stockFromBody());
              state.setText(kStockPicked, QStringLiteral("yes"));
              qInfo().noquote() << QStringLiteral("CAM setup panel: stock material from_body picked");
              return;
            }
            // Its cutting values, in Material Library; read again when that
            // closes.
            const QString chosen = state.choice(QStringLiteral("stock_material"));
            const QString value =
                chosen.contains(QLatin1Char('/'))
                    ? chosen
                    : cam::stockValue(QJsonObject{{QStringLiteral("material"), str(now, "id")}},
                                      stockMaterials(camData(state)));
            editMaterialsOn(value, [this, stockAnswer] {
              stockAnswer->asked.clear();
              commandInputsChanged();
            });
          })
          .withFieldColumn()
          .withVisible(onMill),
      // A lathe's stock bore (mitcad#1869), a tube or a drilled hole in
      // either kind of stock.
      valueInput(QStringLiteral("stock_bore"), tr("Stock Bore"), ValueKind::Length, QString())
          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Solid bar"); })
          .withTooltip(tr("The diameter of the stock's hole: a tube or a drilled hole"))
          .withVisible(onLathe),
      [&] {
        InputDef origin =
            choiceInput(QStringLiteral("origin"), tr("Work Zero"), origins, QStringLiteral("box"))
                .withHeading(tr("Work zero"))
                .withTooltip(tr("Where the program's zero is: click a dot on the stock's or the model's box, or pick a point"))
                .withVisible(onMill)
                .withToggles(boxDots)
                .withOnToggle([](int element, CommandState& state) {
                  const QStringList& points = boxPointNames();
                  if (element >= 0 && element < 2 * points.size()) {
                    const bool model = element >= points.size();
                    state.setText(QStringLiteral("box_point"),
                                  (model ? QStringLiteral("model:") : QStringLiteral("stock:")) +
                                      points[element % points.size()]);
                  }
                });
        origin.togglesUnpreviewed = true; // the setup panel shows no preview
        return origin;
      }(),
      choiceInput(QStringLiteral("box_dots"), tr("Show Points"),
                  {{QStringLiteral("both"), QStringLiteral("Stock and model")},
                   {QStringLiteral("stock"), QStringLiteral("Stock only")},
                   {QStringLiteral("model"), QStringLiteral("Model only")}},
                  QStringLiteral("both"))
          .withTooltip(tr("The dots shown: the stock's box with its margins, the model's own box, or both"))
          .withVisible([onMill](const CommandState& state) {
            return onMill(state) && state.choice(QStringLiteral("origin")) == QStringLiteral("box");
          }),
      textInput(QStringLiteral("box_point"), tr("Box Point"), QStringLiteral("stock:top_front_left"))
          .withVisible([](const CommandState&) { return false; }),
      noteInput(
          QStringLiteral("box_point_note"),
          [](const CommandState& state) {
            InputNote note;
            const QStringList parts = state.text(QStringLiteral("box_point")).split(QLatin1Char(':'));
            if (parts.size() == 2) {
              QString where = parts[1];
              where.replace(QLatin1Char('_'), QLatin1Char(' '));
              note.text = (parts[0] == QStringLiteral("model") ? MainWindow::tr("Model box: %1")
                                                                 : MainWindow::tr("Stock box: %1"))
                              .arg(where);
            }
            note.oneLine = true;
            return note;
          },
          nullptr)
          .withVisible([onMill](const CommandState& state) {
            return onMill(state) && state.choice(QStringLiteral("origin")) == QStringLiteral("box");
          }),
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
          .withTooltip(cam::originZTooltip(QStringLiteral("mm")))
          .withTooltipFor([this](const CommandState&) { return cam::originZTooltip(lengthUnit()); })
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
      // The Clamp Height: for quick jobs with clamps or
      // screws that are not modelled.
      checkInput(kUseClampHeight, tr("Clamp Height"))
          .withTooltip(tr("Moves across that don't cut stay at or above this height, clear of clamps and screws"))
          .withVisible(onMill),
      valueInput(QStringLiteral("clamp_height"), tr("Clamp Height Z"), ValueKind::Length, QString())
          .withTooltip(tr("A work Z above the highest clamp, screw or anything else on the table"))
          .withVisible([](const CommandState& state) {
            return !onLatheMachine(state) && state.checked(kUseClampHeight);
          }),
      // The default machine for new setups is Machines and Tools' own
      // (mitcad#2805): no Make Default beside it (mitcad#6328).
      choiceInput(QStringLiteral("machine"), tr("Machine"), {}, kNoMachine).withoutMakeDefault()
          .withChoices([](const CommandState& state) { return machineChoices(camData(state)); })
          .withHeading(tr("Machine"))
          .withTooltip(tr("The machine with the tools; From Machine Library… copies one of your library into the "
                          "design"))
          // From Machine Library… (ML3): picked, copied into the design and
          // chosen; cancelled, the machine before stays.
          .withOnChange([this, startStock](CommandState& state, const CommandContext&) {
            const QString chosen = state.choice(QStringLiteral("machine"));
            if (chosen != kFromMachineLibrary) {
              state.setText(QStringLiteral("machine_kept"), chosen);
              startStock(state);
              return;
            }
            const QString kept = state.text(QStringLiteral("machine_kept"));
            state.setChoice(QStringLiteral("machine"), kept.isEmpty() ? kNoMachine : kept);
            const QString added = pickCamLibraryMachine();
            state.setObject(QStringLiteral("cam"), camPanelData());
            if (!added.isEmpty()) {
              state.setChoice(QStringLiteral("machine"), added);
              state.setText(QStringLiteral("machine_kept"), added);
              startStock(state);
              qInfo().noquote() << QStringLiteral("CAM setup panel: machine %1").arg(added);
            }
          })
          // The design's machine in the Libraries window (ML3).
          .withButtonEdit(tr("Edit Machine…"), tr("Opens the machine of this design in CNC Libraries › Machines"),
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
          .withWrappedTextBeside()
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
      // The setup's notes for the operator (setup sheets SS2): on the setup
      // sheet and as comments at the start of a milling program. Folded
      // while empty, with their start as its line.
      textInput(QStringLiteral("notes"), tr("Setup Notes"))
          .withMultiLine()
          .withHeading(
              tr("Notes"),
              [](const CommandState& state) { return state.text(QStringLiteral("notes")).trimmed().isEmpty(); },
              [](const CommandState& state, const CommandContext&) {
                const QString notes = state.text(QStringLiteral("notes")).simplified();
                return notes.size() > 40 ? notes.left(40) + QStringLiteral("\u2026") : notes;
              })
          .withTooltip(tr("For the operator: on the setup sheet, and as comments at the start of a milling program")),
      // Sanity Check (mitcad#8011) of a setup there is: the one in the
      // design, which the panel's changes reach with OK.
      noteInput(
          QStringLiteral("sanity_check"),
          [](const CommandState&) {
            InputNote note;
            note.text = tr("Checks the setup without the changes made here: OK keeps them first.");
            note.actions = {tr("Sanity Check")};
            return note;
          },
          [this](int, const CommandState& state, const CommandContext&) {
            checkCamSetup(idOf(state.object(QStringLiteral("edited"))));
          })
          .withHeading(tr("Before Posting"))
          .withVisible([](const CommandState& state) { return editing(state); }),
  };
  def.init = [this, defaultMachineNotice, startStock, stockAnswer, id = def.id](CommandState& state,
                                                                                const CommandContext& context) {
    state.setObject(QStringLiteral("cam"), camPanelData());
    stockAnswer->asked.clear();
    state.setText(kStockPicked, QString());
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
    // A made default is ahead of the design's unit (mitcad#6328).
    const QString unit = context.lengthUnit();
    const QString madeUnits = madeProgramUnits(id);
    state.setChoice(QStringLiteral("units"), madeUnits.isEmpty() ? cam::programUnitsFor(unit) : madeUnits);
    qInfo().noquote() << QStringLiteral("CAM setup panel: program units %1 (%2)")
                             .arg(state.choice(QStringLiteral("units")),
                                  madeUnits.isEmpty() ? QStringLiteral("the design in %1").arg(unit)
                                                      : QStringLiteral("the made default"));
    // Like the last setup (idea C5): its machine, stock margins,
    // work zero box point and orientation, safe height,
    // program units, controller and probing; not what belongs to the part
    // or the station (bodies, fixtures, picks, the machine position, the
    // work offset, manual G-code), nor a lathe's own settings.
    QString lastDialect;
    if (!m_snapshot.camSetups.isEmpty()) {
      const QJsonObject last = m_snapshot.camSetup(idOf(m_snapshot.camSetups.last().toObject()));
      const QString lastMachine = str(last, "machine");
      const bool known = std::any_of(machinesNow.begin(), machinesNow.end(),
                                     [&lastMachine](const auto& m) { return m.first == lastMachine; });
      if (!lastMachine.isEmpty() && known) {
        state.setChoice(QStringLiteral("machine"), lastMachine);
        state.setText(QStringLiteral("machine_kept"), lastMachine);
      }
      const bool lathe = !last.value(QStringLiteral("lathe")).isNull() && last.contains(QStringLiteral("lathe"));
      if (!lathe) {
        const QJsonObject stock = last.value(QStringLiteral("stock")).toObject();
        if (str(stock, "kind") == QStringLiteral("fixed")) {
          // The same bought size (idea I6a).
          state.setChoice(QStringLiteral("stock"), QStringLiteral("fixed"));
          const std::pair<const char*, const char*> sizes[] = {
              {"stock_x", "x"},
              {"stock_y", "y"},
              {"stock_z", "z"},
              {"stock_top_offset", "top"},
              {"stock_x_offset", "x_offset"},
              {"stock_y_offset", "y_offset"}};
          for (const auto& [inputId, key] : sizes) {
            loadCamValue(state, QString::fromLatin1(inputId), stock.value(QLatin1String(key)), ValueKind::Length,
                         context);
          }
        } else if (str(stock, "kind") == QStringLiteral("round")) {
          loadRoundBar(state, stock, context);
        } else if (str(stock, "kind") != QStringLiteral("body")) {
          for (const char* key : {"side", "top", "bottom"}) {
            loadCamValue(state, QString::fromLatin1(key), stock.value(QLatin1String(key)), ValueKind::Length,
                         context);
          }
        }
        const QJsonObject wcs = last.value(QStringLiteral("wcs")).toObject();
        const QJsonObject origin = wcs.value(QStringLiteral("origin")).toObject();
        const QString kind = str(origin, "kind");
        if (kind != QStringLiteral("point") && !kind.isEmpty()) {
          const QString corner = str(origin, "corner");
          state.setChoice(QStringLiteral("origin"), QStringLiteral("box"));
          state.setText(QStringLiteral("box_point"),
                        (kind == QStringLiteral("model") ? QStringLiteral("model:") : QStringLiteral("stock:")) +
                            (corner.isEmpty() ? QStringLiteral("top_front_left") : corner));
        }
        const QString orientation = str(wcs, "orientation");
        if (!orientation.isEmpty()) {
          state.setChoice(QStringLiteral("orientation"), orientation);
        }
        for (const char* axis : {"z", "x", "y"}) {
          const QString flip = QStringLiteral("flip_") + QString::fromLatin1(axis);
          state.setChecked(flip, wcs.value(flip).toBool());
        }
        loadCamValue(state, QStringLiteral("safe_height"), last.value(QStringLiteral("safe_height")),
                     ValueKind::Length, context);
        state.setChecked(QStringLiteral("probe"), last.value(QStringLiteral("probe_work_zero")).toBool());
      }
      // Its controller when it chose one; else the made default (below).
      lastDialect = str(last, "dialect");
      if (!lastDialect.isEmpty()) {
        state.setChoice(QStringLiteral("dialect"), lastDialect);
      }
      // The last setup's program units when it chose them, Millimeters or
      // Inches (mitcad#5152); a setup that never chose them (the query
      // reports no post.units) leaves the made default or the design's
      // unit chosen above (mitcad#3314).
      const QString lastUnits = str(last.value(QStringLiteral("post")).toObject(), "units");
      if (!lastUnits.isEmpty()) {
        state.setChoice(QStringLiteral("units"), lastUnits == QStringLiteral("inches")
                                                     ? QStringLiteral("inches")
                                                     : QStringLiteral("millimetres"));
      }
      qInfo().noquote() << QStringLiteral("CAM setup panel: like %1 (machine %2, units %3, %4)")
                               .arg(str(last, "name"), state.choice(QStringLiteral("machine")),
                                    state.choice(QStringLiteral("units")),
                                    !lastUnits.isEmpty()   ? QStringLiteral("the setup's")
                                    : madeUnits.isEmpty() ? QStringLiteral("the design's")
                                                          : QStringLiteral("the made default"));
    }
    // The made default Controller, for the machine chosen by now
    // (mitcad#6328).
    if (lastDialect.isEmpty()) {
      if (const QString made = madeDialect(state, id); !made.isEmpty()) {
        state.setChoice(QStringLiteral("dialect"), made);
        qInfo().noquote() << QStringLiteral("CAM setup panel: controller %1 (the made default)").arg(made);
      }
    }
    startStock(state);
  };
  def.modelChanged = [this, startStock, stockAnswer](CommandState& state, const CommandContext&) {
    state.setObject(QStringLiteral("cam"), camPanelData());
    stockAnswer->asked.clear();
    startStock(state);
  };
  def.load = [this, stockAnswer](const QJsonObject& setup, CommandState& state, const CommandContext& context) {
    state.setObject(QStringLiteral("edited"), setup);
    stockAnswer->asked.clear();
    m_camPanelSetup = idOf(setup); // an edit: load without init
    m_camPanelOpen = true;
    state.setObject(QStringLiteral("cam"), camPanelData());
    state.setObject(QStringLiteral("post"), setup.value(QStringLiteral("post")).toObject());
    state.setText(QStringLiteral("name"), str(setup, "name"));
    // Each body in its occurrence: the id alone, or {body, occurrence}.
    for (const QString& id : {QStringLiteral("bodies"), QStringLiteral("fixtures")}) {
      Selection bodies;
      for (const QJsonValue& body : setup.value(id).toArray()) {
        const QJsonObject placed = body.toObject();
        bodies.append(body.isString() ? SelectionItem{SelectKind::Body, body.toString(), QString(), QString()}
                                      : SelectionItem{SelectKind::Body, str(placed, "body"), QString(), QString(),
                                                      str(placed, "occurrence")});
      }
      state.setItems(id, bodies);
    }
    const QJsonObject stock = setup.value(QStringLiteral("stock")).toObject();
    if (str(stock, "kind") == QStringLiteral("body")) {
      state.setChoice(QStringLiteral("stock"), QStringLiteral("body"));
      state.setItems(QStringLiteral("stock_body"), {SelectionItem{SelectKind::Body, str(stock, "body"), QString(),
                                                                  QString(), str(stock, "occurrence")}});
    } else if (str(stock, "kind") == QStringLiteral("fixed")) {
      state.setChoice(QStringLiteral("stock"), QStringLiteral("fixed"));
      const std::pair<const char*, const char*> sizes[] = {
          {"stock_x", "x"},
              {"stock_y", "y"},
              {"stock_z", "z"},
              {"stock_top_offset", "top"},
              {"stock_x_offset", "x_offset"},
              {"stock_y_offset", "y_offset"}};
      for (const auto& [id, key] : sizes) {
        loadCamValue(state, QString::fromLatin1(id), stock.value(QLatin1String(key)), ValueKind::Length, context);
      }
    } else if (str(stock, "kind") == QStringLiteral("round")) {
      loadRoundBar(state, stock, context);
    } else {
      state.setChoice(QStringLiteral("stock"), QStringLiteral("around"));
      for (const char* key : {"side", "top", "bottom"}) {
        loadCamValue(state, QString::fromLatin1(key), stock.value(QLatin1String(key)), ValueKind::Length, context);
      }
    }
    state.setChoice(QStringLiteral("stock_material"),
                    cam::stockValue(setup.value(QStringLiteral("stock_material")), stockMaterials(camData(state))));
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
      state.setChoice(QStringLiteral("origin"), QStringLiteral("box"));
      state.setText(QStringLiteral("box_point"),
                    (kind == QStringLiteral("model") ? QStringLiteral("model:") : QStringLiteral("stock:")) +
                        (corner.isEmpty() ? QStringLiteral("top_front_left") : corner));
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
    state.setChecked(kUseClampHeight, setup.contains(QStringLiteral("clamp_height")));
    if (setup.contains(QStringLiteral("clamp_height"))) {
      loadCamValue(state, QStringLiteral("clamp_height"), setup.value(QStringLiteral("clamp_height")),
                   ValueKind::Length, context);
    }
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
        // In the design's unit (mitcad#6495); left as shown, setupFields
        // keeps the exact stored position.
        const QString shown = cam::machinePositionText(position.at(index++).toDouble(), context.lengthUnit());
        state.setText(axis, shown);
        state.setText(axis + kShownPosition, shown);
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
    state.setText(QStringLiteral("notes"), str(setup, "notes"));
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
               : tr("This setup cannot be machined yet: %1")
                     .arg(cam::camMessage(userText(m_camPanelSetupProblem), lengthUnit()));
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
  cam::tabSetupPanel(def);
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
    qWarning().noquote() << QStringLiteral("CAM default machine not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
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
    qInfo().noquote() << QStringLiteral("CAM default machine not added: %1: %2")
                             .arg(wanted, logname::text(m_lastError));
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
  QJsonObject command =
      edited.isEmpty()
          ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_setup_add")}, {QStringLiteral("setup"), fields}}
          : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_setup_edit")},
                        {QStringLiteral("setup"), idOf(edited)},
                        {QStringLiteral("changes"), fields}};
  // A library's material is copied into the design by the same undo step.
  if (fields.contains(QStringLiteral("stock_material"))) {
    QString library;
    cam::stockField(state.choice(QStringLiteral("stock_material")), stockMaterials(camData(state)), &library);
    nameStockLibrary(command, library, projectFolder());
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    qInfo().noquote() << QStringLiteral("CAM setup refused: %1").arg(logname::text(m_lastError));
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
    qInfo().noquote() << QStringLiteral("CAM setup problem: %1: %2").arg(name, logname::text(problem));
    m_commandEndWarning =
        tr("%1 cannot be machined yet: %2").arg(name, cam::camMessage(userText(problem), lengthUnit()));
  }
  return true;
}

// ---------------------------------------------------------------------------
// The operations' panels

CommandDef MainWindow::camOperationCommand(const QString& type) {
  const bool drill = type == QStringLiteral("drill");
  const bool bore = type == QStringLiteral("helical_bore");
  const bool contour = type == QStringLiteral("contour");
  const bool chamfer = type == QStringLiteral("chamfer_2d");
  // An Inlay (mitcad#8015) is a V-Carve but for its lengths and walls.
  const bool inlay = type == QStringLiteral("inlay");
  const bool vcarve = inlay || type == QStringLiteral("v_carve");
  // V-Carve Clearance (mitcad#5844): added and kept by the V-Carve panel's
  // Clearance Tools; its own panel edits one opened from the Browser.
  const bool vclear = type == QStringLiteral("v_carve_clearance");
  const bool trace = type == QStringLiteral("trace");
  const bool texture = type == QStringLiteral("texture");
  const bool thread = type == QStringLiteral("thread_mill");
  const bool deburr = type == QStringLiteral("deburr");
  const bool pocket = type == QStringLiteral("pocket");
  const bool facing = type == QStringLiteral("facing");
  const bool clearing = clears(type);
  const bool surface = machinesSurfaces(type);
  const bool roughing = type == QStringLiteral("roughing_3d");
  const bool raster = type == QStringLiteral("raster_finish");
  const bool horizontal = type == QStringLiteral("horizontal_finish");
  const bool roundFinish = type == QStringLiteral("round_finish");
  const bool slopeFinish = type == QStringLiteral("slope_finish");
  CommandDef def;
  def.id = commandOf(type);
  // (The operation is a Texture 1, its command asks for more first.)
  def.name = texture ? tr("Texture…") : operationName(type);
  // Not offered on its own: the V-Carve panel adds it (CommandDef::hiddenInUi;
  // `unplaced` in the layout file).
  def.hiddenInUi = vclear;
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
  } else if (bore) {
    def.keywords << QStringLiteral("hole") << QStringLiteral("helix") << QStringLiteral("spiral")
                 << QStringLiteral("round pocket");
  } else if (thread) {
    def.keywords << QStringLiteral("hole") << QStringLiteral("helix") << QStringLiteral("tap")
                 << QStringLiteral("screw") << QStringLiteral("threading") << QStringLiteral("boss");
  } else if (contour) {
    def.keywords << QStringLiteral("profile") << QStringLiteral("outline") << QStringLiteral("cut out");
  } else if (chamfer) {
    def.keywords << QStringLiteral("chamfer") << QStringLiteral("bevel") << QStringLiteral("deburr")
                 << QStringLiteral("edge") << QStringLiteral("v-bit");
  } else if (inlay) {
    def.keywords << QStringLiteral("v-carve") << QStringLiteral("v-bit") << QStringLiteral("pocket")
                 << QStringLiteral("piece") << QStringLiteral("plug") << QStringLiteral("marquetry")
                 << QStringLiteral("text") << QStringLiteral("sign");
  } else if (vcarve) {
    def.keywords << QStringLiteral("v-carve") << QStringLiteral("engrave") << QStringLiteral("v-bit")
                 << QStringLiteral("text") << QStringLiteral("lettering") << QStringLiteral("logo")
                 << QStringLiteral("sign");
  } else if (trace) {
    def.keywords << QStringLiteral("engrave") << QStringLiteral("line") << QStringLiteral("text")
                 << QStringLiteral("single line") << QStringLiteral("marking") << QStringLiteral("slot")
                 << QStringLiteral("path") << QStringLiteral("v-bit");
  } else if (texture) {
    def.keywords << QStringLiteral("scoop") << QStringLiteral("gouge") << QStringLiteral("hammered")
                 << QStringLiteral("carved") << QStringLiteral("flute") << QStringLiteral("fluting")
                 << QStringLiteral("random") << QStringLiteral("ball") << QStringLiteral("v-bit");
  } else if (deburr) {
    def.keywords << QStringLiteral("deburr") << QStringLiteral("burr") << QStringLiteral("edge")
                 << QStringLiteral("break") << QStringLiteral("chamfer") << QStringLiteral("3d");
  } else if (facing) {
    def.keywords << QStringLiteral("face") << QStringLiteral("surface");
  } else if (surface) {
    def.keywords << QStringLiteral("3d") << QStringLiteral("3-axis") << QStringLiteral("surface")
                 << QStringLiteral("z-level");
    if (roughing) {
      def.keywords << QStringLiteral("rough") << QStringLiteral("clear");
    } else if (horizontal) {
      def.keywords << QStringLiteral("finish") << QStringLiteral("flat") << QStringLiteral("floor")
                   << QStringLiteral("level");
    } else if (slopeFinish) {
      def.keywords << QStringLiteral("finish") << QStringLiteral("ball") << QStringLiteral("steep")
                   << QStringLiteral("shallow") << QStringLiteral("parallel") << QStringLiteral("contour");
    } else if (roundFinish) {
      def.keywords << QStringLiteral("finish") << QStringLiteral("ball") << QStringLiteral("spiral")
                   << QStringLiteral("radial") << QStringLiteral("dome");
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
  } else if (vcarve) {
    // A sketch text picked whole: every letter it has, through edits of
    // its words, font and height (mitcad#5828).
    // A sketch picked in the Browser: all its closed areas; none with a
    // typed text (mitcad#5836).
    picks = picks | SelectKind::SketchCurve | SelectKind::Sketch;
    pickTip = tr("Planar faces, sketch profiles, a whole sketch text, or a sketch in the Browser: all its "
                 "areas");
    least = 0;
  } else if (trace) {
    picks = picks | SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Sketch;
    pickLabel = tr("Lines");
    pickTip = tr("Sketch curves, edges, faces, profiles, a whole text, or a sketch in the Browser");
    least = 0;
  } else if (texture) {
    picks = picks | SelectKind::Edge | SelectKind::SketchCurve | SelectKind::Sketch;
    pickTip = tr("Faces, profiles, closed curves or a sketch to fill, or curves to cut; none: the stock's outline");
    least = 0;
  } else if (deburr) {
    picks = SelectKind::Edge;
    pickLabel = tr("Edges");
    pickTip = tr("Edges to break, or to leave sharp; none: every sharp edge the tool reaches from above");
    least = 0;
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
  } else if (horizontal) {
    // A face names a floor to finish, a profile bounds the tool's center
    // (mitcad#6015).
    pickTip = tr("Level faces to finish, or sketch profiles the tool's center stays within; none: every level area");
    least = 0;
  } else if (bore) {
    picks = SelectKind::Face | SelectKind::Edge | SelectKind::SketchCurve;
    pickLabel = tr("Holes");
    pickTip = tr("Holes' faces, round edges or sketch circles; each hole is cut as wide as its pick");
    least = 0; // as Drill's
  } else if (thread) {
    picks = SelectKind::Face | SelectKind::Edge | SelectKind::SketchCurve;
    pickLabel = tr("Holes");
    pickTip = tr("Holes' faces or round bosses' faces, round edges or sketch circles, all of one thread");
    least = 0; // as Drill's
  } else if (surface) {
    pickLabel = tr("Boundary");
    // Faces of any shape (mitcad#5415): a curved or sloped one bounds by
    // the area it covers seen from above. Edges bound by the area they
    // close seen from above, whatever their heights.
    picks = picks | SelectKind::Edge;
    pickTip = tr("Edges round an area, faces or profiles the tool stays within, seen from above; none: the stock");
    least = 0;
  }
  // Planar faces, and on a lathe's diameter the faces round the spindle
  // axis (cylinders) a live tool mills there (mitcad#2067, the pick rule
  // below takes the ones of the place chosen); a 3-axis operation's
  // Boundary takes faces of any shape (mitcad#5415).
  // (Thread Milling's picks are a Helical Bore's.)
  const auto accepts = [drill, bore = bore || thread, surface = surface || texture, horizontal,
                        lines = vcarve || trace || texture](const SelectionItem& item) {
    // A whole sketch text is no outline (mitcad#2588): the hint below. A
    // V-Carve carves its letters (mitcad#5828), and the closed outlines
    // of picked sketch curves; the model leaves out crossing outlines and
    // open chains in words (mitcad#5917).
    if (isSketchText(item)) {
      return lines;
    }
    // A whole sketch, picked in the Browser: every closed area of it
    // (mitcad#5836).
    if (item.kind == SelectKind::Sketch) {
      return lines;
    }
    if (item.kind == SelectKind::Face) {
      if (horizontal) {
        return item.geometry == QStringLiteral("plane");
      }
      if (surface) {
        return true;
      }
      return drill || bore ? item.geometry == QStringLiteral("cylinder")
                   : item.geometry == QStringLiteral("plane") || item.geometry == QStringLiteral("cylinder");
    }
    if (drill && item.kind == SelectKind::Edge) {
      return item.geometry == QStringLiteral("circle") || item.geometry == QStringLiteral("arc");
    }
    // A Helical Bore's are whole circles.
    if (bore) {
      return item.geometry == QStringLiteral("circle");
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
                                                          type, cutterSide(state, type)));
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
          // Another setup: a V-Carve's Clearance Tools as the V-Carve has
          // them there, a clearance's V-Carve one of that setup's
          // (mitcad#5844).
          .withOnChange([recheckTool, vcarve, vclear](CommandState& state, const CommandContext& context) {
            recheckTool(state, context);
            if (vcarve) {
              loadClearanceTicks(state);
            } else if (vclear) {
              recheckVCarveOf(state);
            }
          })
          .withTooltip(tr("The setup the operation belongs to")),
      textInput(QStringLiteral("name"), tr("Name")).withTooltip(tr("Empty: the kind and a number")),
  };
  // A V-Carve Clearance's V-Carve (mitcad#5844): it cuts its areas from its
  // Start Depth down to its Flat Depth.
  if (vclear) {
    def.inputs.append(choiceInput(QStringLiteral("vcarve_of"), tr("V-Carve"), {}, QString())
                          .withoutMakeDefault()
                          .withChoices([](const CommandState& state) { return vcarveChoices(state); })
                          .withTooltip(tr("The V-Carve whose flat floors this end mill clears before its V-bit")));
  }
  if (surface) {
    def.inputs.append(selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
                          .withTooltip(tr("The bodies whose surfaces are machined; none: the setup's bodies")));
  }
  if (deburr) {
    def.inputs.append(selectionInput(QStringLiteral("bodies"), tr("Bodies"), SelectKind::Body, 0, 0)
                          .withTooltip(tr("The bodies whose edges are broken; none: the setup's bodies")));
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
                          // Outlines (Contour, 2D Chamfer, Pocket, Adaptive
                          // Clearing): edges win near the pointer (AF3b P3).
                          .withEdgesFirst(picks.testFlag(SelectKind::Edge) && !drill)
                          // Sketch profiles and curves too, wrapped onto the
                          // diameter (mitcad#2319).
                          .withPickRule(
                              [picks](const CommandState&) -> SelectFilter { return picks; },
                              [drill, bore = bore || thread, surface, texture](const SelectionItem& item,
                                                                               const CommandState& state) {
                                // (A Texture on the bodies' surfaces takes curved faces.)
                                if (drill || bore || surface || item.kind != SelectKind::Face ||
                                    (texture && cam::texturesSurface(state))) {
                                  return true;
                                }
                                return item.geometry == (liveOnDiameter(state) ? QStringLiteral("cylinder")
                                                                               : QStringLiteral("plane"));
                              })
                          .withTooltip(pickTip);
  if (drill) {
    // A new drilling takes the drill its holes call for (HR1).
    geometry.withOnChange([this, type](CommandState& state, const CommandContext& context) {
      autoHoleTool(state, context, type);
    });
  }
  if (texture) {
    geometry.withLabel([](const CommandState& state) {
      return cam::texturesRows(state) ? MainWindow::tr("Areas") : MainWindow::tr("Curves");
    });
    geometry.emptyShows = [](const CommandState& state) {
      return std::make_pair(cam::texturesRows(state) ? MainWindow::tr("The stock's outline")
                                                     : MainWindow::tr("Pick the curves"),
                            QColor());
    };
  }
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
  // The small edges between the picked ones come by themselves where the
  // picks must close.
  const bool bounds = surface && !horizontal;
  if (bounds || type == QStringLiteral("pocket") || type == QStringLiteral("adaptive")) {
    cam::fillEdges(geometry, bounds, camEdgeFill());
  }
  // A V-Carve Clearance has no picks of its own (mitcad#5844).
  if (!vclear) {
    def.inputs.append(geometry);
  }
  if (bounds) {
    def.inputs.append(cam::openBoundaryNote([this] {
      addCamEdges(QStringLiteral("Close Boundary"),
                  [this] { return cam::closingEdges(m_session->state(), *camEdgeFill()); });
    }));
  }
  // A drilling's holes (cam_holes): the line under Selection Mode and the
  // holes lit in the view (A3).
  const auto holeCount = std::make_shared<CamHoleCount>();
  if (drill || bore || thread) {
    // Hole Selection (H1b): more holes of the setup's bodies by a rule,
    // with a line under it saying what it finds (cam_holes).
    // A mill's setup only: a lathe drills the points picked.
    const auto byRule = [](const CommandState& state) {
      return !setupOnLathe(state) && state.choice(QStringLiteral("hole_mode")) != QStringLiteral("picked");
    };
    InputDef holeMode =
        choiceInput(QStringLiteral("hole_mode"), tr("Selection Mode"),
                    {{QStringLiteral("picked"), QStringLiteral("Selected Holes")},
                     {QStringLiteral("same_diameter"), QStringLiteral("Same Diameter")},
                     {QStringLiteral("diameter_range"), QStringLiteral("Diameter Range")},
                     {QStringLiteral("same_thread"), QStringLiteral("Same Thread")}},
                    QStringLiteral("picked"))
            .withVisible([](const CommandState& state) { return !setupOnLathe(state); })
            .withTooltip(tr("Which holes: the picks, or like a picked hole by diameter, a diameter range or thread"))
            .withRowNote([holeCount, type](const CommandState& state, const CommandContext& context) {
              return camHoleCount(*holeCount, state, context, type);
            });
    // Read from the model while it is idle, as the Auto values are.
    holeMode.autoFromModel = true;
    holeMode.withOnChange([this, type](CommandState& state, const CommandContext& context) {
      autoHoleTool(state, context, type);
    });
    def.inputs.append(holeMode);
    // The refusal's fix as a button (idea A1): a found blind
    // hole too shallow for the Bottom offers the deepest Bottom it takes;
    // nothing changes until it is clicked.
    const auto bottomFix = [holeCount]() -> std::optional<double> {
      const QJsonValue v = holeCount->answer.value(QStringLiteral("drilled"))
                               .toObject()
                               .value(QStringLiteral("fix"))
                               .toObject()
                               .value(QStringLiteral("bottom"));
      return v.isDouble() ? std::optional<double>(v.toDouble()) : std::nullopt;
    };
    def.inputs.append(
        noteInput(
            QStringLiteral("hole_fix"),
            [this, bottomFix, byRule](const CommandState& state) {
              InputNote note;
              const std::optional<double> fix = bottomFix();
              if (byRule(state) && fix) {
                note.actions << cam::useBottomText(*fix, lengthUnit());
              }
              return note;
            },
            nullptr)
            .withNoteEdit([bottomFix](int, CommandState& state, const CommandContext& context) {
              const std::optional<double> fix = bottomFix();
              if (!fix) {
                return;
              }
              state.setText(QStringLiteral("bottom"), cam::bottomFieldText(*fix, context.lengthUnit()));
              state.setExpression(QStringLiteral("bottom"), state.text(QStringLiteral("bottom")));
              state.setValue(QStringLiteral("bottom"), *fix);
              qInfo().noquote() << QStringLiteral("CAM Drill fix: Bottom %1 mm").arg(*fix);
            })
            .withVisible(byRule));
    // A Same Thread saved before the design's threads were read as they are
    // now finds other holes (mitcad#7221): told until it is generated.
    def.inputs.append(noteInput(
                          QStringLiteral("holes_told"),
                          [](const CommandState& state) {
                            InputNote note;
                            note.notice = modelMessage(state.object(QStringLiteral("edited"))
                                                           .value(QStringLiteral("holes_notice"))
                                                           .toObject()
                                                           .value(QStringLiteral("message"))
                                                           .toString());
                            note.noticeLevel = NoticeLevel::Warning;
                            return note;
                          },
                          nullptr)
                          .withVisible([](const CommandState& state) {
                            return state.choice(QStringLiteral("hole_mode")) == QStringLiteral("same_thread") &&
                                   state.object(QStringLiteral("edited")).contains(QStringLiteral("holes_notice"));
                          }));
    const auto inRange = [](const CommandState& state) {
      return !setupOnLathe(state) && state.choice(QStringLiteral("hole_mode")) == QStringLiteral("diameter_range");
    };
    // Either end may be left empty: no limit there.
    const auto noLimit = [](const CommandState&, const CommandContext&) { return MainWindow::tr("No limit"); };
    def.inputs.append(valueInput(QStringLiteral("hole_min"), tr("Minimum Diameter"), ValueKind::Length, QString())
                          .withAutoFromModel(noLimit)
                          .withOnCommit([this, type](CommandState& state, const CommandContext& context) {
                            autoHoleTool(state, context, type);
                          })
                          .withVisible(inRange)
                          .withTooltip(tr("The smallest hole taken, by its narrowest step; empty: no smallest")));
    def.inputs.append(valueInput(QStringLiteral("hole_max"), tr("Maximum Diameter"), ValueKind::Length, QString())
                          .withAutoFromModel(noLimit)
                          .withOnCommit([this, type](CommandState& state, const CommandContext& context) {
                            autoHoleTool(state, context, type);
                          })
                          .withVisible(inRange)
                          .withTooltip(tr("The largest hole taken, by its narrowest step; empty: no largest")));
    def.inputs.append(checkInput(QStringLiteral("hole_same_depth"), tr("Only Same Hole Depth"))
                          .withVisible(byRule)
                          .withTooltip(tr("Only holes as deep as a picked one")));
    def.inputs.append(checkInput(QStringLiteral("hole_same_top"), tr("Only Same Z Top Height"))
                          .withVisible(byRule)
                          .withTooltip(tr("Only holes whose top is level with a picked one's")));
    def.inputs.append(checkInput(QStringLiteral("hole_partial"), tr("Include Partial Holes"))
                          .withVisible(byRule)
                          .withTooltip(tr("Also holes cut open at an edge")));
  }
  if (drill) {
    // Suggest Tool from Holes (HR1): the off switch, and the drills taken
    // as fitting (Make Default keeps them).
    const auto suggestOn = [](const CommandState& state) {
      return !setupOnLathe(state) && state.checked(QStringLiteral("suggest_tool"));
    };
    def.inputs.append(checkInput(QStringLiteral("suggest_tool"), tr("Suggest Tool from Holes"), true)
                          .withVisible([](const CommandState& state) { return !setupOnLathe(state); })
                          .withTooltip(tr("Which drill the holes call for, from the setup, the machine's crib and your libraries")));
    def.inputs.append(valueInput(QStringLiteral("drill_smaller"), tr("Smaller by up to"), ValueKind::Length,
                                 QStringLiteral("0.1 mm"))
                          .withVisible(suggestOn)
                          .withTooltip(tr("A drill this much smaller than the holes still fits")));
    def.inputs.append(valueInput(QStringLiteral("drill_larger"), tr("Larger by up to"), ValueKind::Length,
                                 QStringLiteral("0.5 mm"))
                          .withVisible(suggestOn)
                          .withTooltip(tr("Without a drill that fits, one this much larger is suggested and flagged; "
                                          "never for tapped holes")));
  }
  if (type == QStringLiteral("pocket") || type == QStringLiteral("adaptive")) {
    // Stock Contours: the picked area's outer outline open, the
    // ground round its islands cleared out to the stock from outside it.
    // Adaptive Clearing comes into an open pocket from outside the stock
    // without it too: there the tick adds the bosses.
    const bool adaptive = type == QStringLiteral("adaptive");
    def.inputs.append(checkInput(QStringLiteral("stock_contours"), tr("Stock Contours"))
                          .withTooltip(adaptive ? tr("Also clears round bosses out to the stock; open pockets are always cleared from "
                                                     "outside it")
                                                : tr("Clears the area out to the stock round bosses and into open "
                                                     "pockets, from outside the stock")));
    def.inputs.append(choiceInput(QStringLiteral("extension_method"), tr("Extension Method"),
                                  {{QStringLiteral("tangent"), QStringLiteral("Tangent")},
                                   {QStringLiteral("closest_boundary"), QStringLiteral("Closest boundary")},
                                   {QStringLiteral("parallel"), QStringLiteral("Parallel")}},
                                  QStringLiteral("tangent"))
                          .withTooltip(tr("How an open side runs out past the stock: along the walls, to the nearest side, "
                                          "or square to it"))
                          // Always on Adaptive Clearing.
                          .withVisible([adaptive](const CommandState& state) {
                            return adaptive || state.checked(QStringLiteral("stock_contours"));
                          }));
    def.inputs.append(valueInput(QStringLiteral("stock_offset"), tr("Stock Offset"), ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("How much farther outside the stock the tool comes down and the cuts start"))
                          // Always on Adaptive Clearing: its open pockets keep to it.
                          .withVisible([adaptive](const CommandState& state) {
                            return adaptive || state.checked(QStringLiteral("stock_contours"));
                          }));
  }
  if (roughing) {
    // Stock Contours in 3D: each level's open areas from the air beside the
    // stock in; shown with Adaptive Clearing.
    def.inputs.append(checkInput(QStringLiteral("stock_contours"), tr("Stock Contours"))
                          .withTooltip(tr("Starts outside the stock and cuts inwards; only closed areas are entered by a ramp "
                                          "or a helix")));
    def.inputs.append(valueInput(QStringLiteral("stock_offset"), tr("Stock Offset"), ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("How much farther outside the stock the tool comes down and the cuts start"))
                          .withVisible([](const CommandState& state) {
                            return state.checked(QStringLiteral("stock_contours"));
                          }));
  }
  // Where the tool goes at a 3D operation's Boundary.
  if (surface && !horizontal) {
    const auto bounded = [](const CommandState& state) {
      return !state.items(QStringLiteral("geometry")).isEmpty();
    };
    def.inputs.append(choiceInput(QStringLiteral("tool_containment"), tr("Tool Containment"),
                                  {{QStringLiteral("inside"), QStringLiteral("Tool Inside Boundary")},
                                   {QStringLiteral("center"), QStringLiteral("Tool Center on Boundary")},
                                   {QStringLiteral("outside"), QStringLiteral("Tool Outside Boundary")}},
                                  QStringLiteral("center"))
                          .withVisible(bounded)
                          .withTooltip(tr("Whether the tool stays inside the Boundary, centers on it or goes past it "
                                          "by its radius")));
    def.inputs.append(valueInput(QStringLiteral("boundary_offset"), tr("Additional Offset"), ValueKind::Length,
                                 QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withVisible(bounded)
                          .withTooltip(tr("Moves the Boundary outward, or inward with the tool inside it; a value "
                                          "below 0 the other way")));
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
                                        : type == QStringLiteral("facing")
                                            ? tr("A flat or bull nose end mill, or a face mill, for which the Area "
                                                 "must reach the stock's edges")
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
      const int added = machine.isEmpty() ? 0 : pickCamLibraryTool(machine, type, cutterSide(state, type));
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
  // The drill for the holes (HR1): what the holes call for, with what to
  // do about it; never changed unasked on a saved drilling.
  if (drill) {
    const auto suggesting = [](const CommandState& state) {
      return !setupOnLathe(state) && state.checked(QStringLiteral("suggest_tool"));
    };
    def.inputs.append(
        noteInput(
            QStringLiteral("tool_from_holes"),
            [this, holeCount](const CommandState& state) {
              const HoleToolOffer offer = holeToolOffer(holeCount->answer, state, lengthUnit());
              InputNote note;
              note.text = offer.text;
              if (!offer.notice.isEmpty()) {
                note.notice = offer.notice;
                note.noticeLevel = NoticeLevel::Warning;
              }
              for (const auto& action : offer.actions) {
                note.actions << action.second;
              }
              return note;
            },
            nullptr)
            .withNoteEdit([this, holeCount, type](int action, CommandState& state, const CommandContext& context) {
              const HoleToolOffer offer = holeToolOffer(holeCount->answer, state, context.lengthUnit());
              if (action < 0 || action >= offer.actions.size()) {
                return;
              }
              camHoleToolAction(offer.actions.at(action).first, holeCount->answer, state, context, type);
            })
            .withVisible(suggesting));
    def.inputs.append(
        checkInput(QStringLiteral("oversize_ok"), tr("Accept Oversize"))
            .withVisible([holeCount](const CommandState& state) {
              return !setupOnLathe(state) &&
                     (state.checked(QStringLiteral("oversize_ok")) || panelToolOver(holeCount->answer, state) > 0.0);
            })
            .withTooltip(tr("The drill larger than the holes is meant, as for clearance: Post Process no longer warns "
                            "of it")));
  }
  // The setup's tools larger than the Tool, none chosen at first: the
  // panel asks for one and OK waits (mitcad#2822, GitHub mitcad/Mitcad#881).
  // Adaptive Clearing takes the same sources but the bigger tool, behind
  // its Rest Machining tick; so does 3D Roughing with Adaptive Clearing.
  const bool adaptiveRest = type == QStringLiteral("adaptive") || roughing;
  if (adaptiveRest) {
    def.inputs.append(checkInput(QStringLiteral("rest_machining"), tr("Rest Machining"))
                          .withVisible([](const CommandState& state) { return !setupOnLathe(state); })
                          .withTooltip(tr("Clears only what the operations before this one left, as with a smaller "
                                          "tool after a bigger one")));
  }
  if (type == QStringLiteral("rest") || adaptiveRest) {
    // What the rest machining works from (mitcad#2821): the material the
    // earlier operations of the setup left (a new one's default), or one
    // chosen operation's, as the stock simulation cuts it; or a bigger
    // tool assumed to have cleared all it could reach (saved ones without
    // a source).
    const auto sourceIs = [adaptiveRest](const char* source) {
      return [source, adaptiveRest](const CommandState& state) {
        return (!adaptiveRest || restMachining(state)) &&
               state.choice(QStringLiteral("rest_source")) == QLatin1String(source);
      };
    };
    // A chosen operation's areas are the rest's to start with, when it
    // has none picked yet.
    const auto takeAreas = [roughing](CommandState& state, const CommandContext& context) {
      if (state.choice(QStringLiteral("rest_source")) != QStringLiteral("operation")) {
        return;
      }
      if (state.choice(QStringLiteral("rest_operation")).isEmpty()) {
        const Choices earlier = restOperationChoices(state);
        if (!earlier.isEmpty()) {
          state.setChoice(QStringLiteral("rest_operation"), earlier.last().first);
        }
      }
      // (3D Roughing's are its boundary, not what it cuts.)
      if (roughing || !state.items(QStringLiteral("geometry")).isEmpty()) {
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
    Choices sources{{QStringLiteral("previous_operations"), QStringLiteral("Previous Operations")},
                    {QStringLiteral("operation"), QStringLiteral("Chosen Operation")}};
    if (!adaptiveRest) {
      sources.append({QStringLiteral("bigger_tool"), QStringLiteral("Bigger Tool")});
    }
    def.inputs.append(choiceInput(QStringLiteral("rest_source"), tr("Rest From"), sources,
                                  QStringLiteral("previous_operations"))
                          .withOnChange(takeAreas)
                          .withVisible([adaptiveRest](const CommandState& state) {
                            return !adaptiveRest || restMachining(state);
                          })
                          .withTooltip(tr("What left the material to clean up")));
    // An operation of this setup and a tool of its machine: no Make Default
    // (mitcad#6332).
    def.inputs.append(choiceInput(QStringLiteral("rest_operation"), tr("Operation"), {}, QString())
                          .withoutMakeDefault()
                          .withChoices([](const CommandState& state) { return restOperationChoices(state); })
                          .withOnChange(takeAreas)
                          .withVisible(sourceIs("operation"))
                          .withTooltip(tr("The earlier operation of the setup whose cut is cleaned up")));
    if (!adaptiveRest) {
      def.inputs.append(choiceInput(QStringLiteral("from_tool"), tr("Bigger Tool"), {}, QString())
                            .withoutMakeDefault()
                            .withChoices([](const CommandState& state) { return biggerToolChoices(state); })
                            .withVisible(sourceIs("bigger_tool"))
                            .withTooltip(tr("The larger tool that cleared the area before this one")));
    }
  }
  if (roughing) {
    def.inputs.append(checkInput(QStringLiteral("adaptive"), tr("Adaptive Clearing"))
                          .withTooltip(tr("Clears each level keeping the tool's engagement even")));
    def.inputs.append(checkInput(QStringLiteral("fine_steps"), tr("Fine Stepdown"))
                          .withTooltip(tr("After each deep cut, back up the slopes in small steps; off: a 3D Adaptive stops at "
                                          "the floors")));
    // What tells a 3D Adaptive Clearing from a 3D Roughing, never shown.
    def.inputs.append(checkInput(QStringLiteral("deep_first"), QString()).withVisible([](const CommandState&) {
      return false;
    }));
    def.inputs.append(valueInput(QStringLiteral("fine_step_down"), tr("Fine Step"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("fine_step_down"))
                          .withAutoSource(source("fine_step_down"))
                          .withTooltip(tr("The height of the small steps; empty: a quarter of the step down"))
                          .withVisible([](const CommandState& state) {
                            return state.checked(QStringLiteral("fine_steps"));
                          }));
    def.inputs.append(checkInput(QStringLiteral("wide_where_shallow"), tr("Wide Where Shallow"))
                          .withTooltip(tr("Half the tool wide instead of the Optimal Load where a level is under a tenth of "
                                          "the tool deep")));
  } else if (surface && !horizontal) {
    const auto everySlope = [](const CommandState&, const CommandContext&) { return MainWindow::tr("Every slope"); };
    if (raster) {
      def.inputs.append(valueInput(QStringLiteral("angle"), tr("Pass Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
                            .withHeading(tr("Surfaces"))
                            .withTooltip(tr("The passes' direction from the work's X axis")));
      def.inputs.append(valueInput(QStringLiteral("slope"), tr("Steepest Slope"), ValueKind::Angle, QString())
                            .withAuto(everySlope)
                            .withTooltip(tr("Cuts only where the surface is at most this steep; empty: every slope")));
    } else if (roundFinish) {
      // Round Finishing (mitcad#6017): the pattern, the center it runs
      // round and which end it starts from.
      const auto radial = [](const CommandState& state) {
        return state.choice(QStringLiteral("round_pattern")) == QStringLiteral("radial");
      };
      def.inputs.append(choiceInput(QStringLiteral("round_pattern"), tr("Pattern"),
                                    {{QStringLiteral("spiral"), QStringLiteral("Spiral")},
                                     {QStringLiteral("radial"), QStringLiteral("Radial")}},
                                    QStringLiteral("spiral"))
                            .withHeading(tr("Surfaces"))
                            .withTooltip(tr("One continuous spiral, or passes along radii that thin out near the "
                                            "center")));
      def.inputs.append(selectionInput(QStringLiteral("round_center"), tr("Center"),
                                       SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point |
                                           SelectKind::Edge,
                                       0, 1)
                            .withAccepts([](const SelectionItem& item) {
                              return item.kind != SelectKind::Edge || item.geometry == QStringLiteral("circle") ||
                                     item.geometry == QStringLiteral("arc");
                            })
                            .withEmptyText(tr("The boundary's center"))
                            .withTooltip(tr("A point, a vertex or a round edge the passes run round; none: the "
                                            "boundary's center")));
      def.inputs.append(choiceInput(QStringLiteral("round_order"), tr("Pass Order"),
                                    {{QStringLiteral("inside_out"), QStringLiteral("Inside Out")},
                                     {QStringLiteral("outside_in"), QStringLiteral("Outside In")}},
                                    QStringLiteral("inside_out"))
                            .withTooltip(tr("Whether the passes run from the center to the edge or back in")));
      def.inputs.append(valueInput(QStringLiteral("stepover_radius"), tr("Stepover Radius"), ValueKind::Length,
                                   QString())
                            .withAuto([](const CommandState&, const CommandContext&) {
                              return MainWindow::tr("Outer edge");
                            })
                            .withVisible(radial)
                            .withTooltip(tr("How far from the center the passes are the Stepover apart; empty: at the "
                                            "outer edge")));
      def.inputs.append(valueInput(QStringLiteral("slope"), tr("Steepest Slope"), ValueKind::Angle, QString())
                            .withAuto(everySlope)
                            .withTooltip(tr("Cuts only where the surface is at most this steep; empty: every slope")));
    } else if (slopeFinish) {
      const auto areasNot = [](const char* only) {
        return [only](const CommandState& state) {
          return state.choice(QStringLiteral("slope_areas")) != QLatin1String(only);
        };
      };
      const auto shallowIs = [](const char* kind) {
        return [kind](const CommandState& state) {
          return state.choice(QStringLiteral("slope_areas")) != QStringLiteral("steep") &&
                 state.choice(QStringLiteral("slope_shallow")) == QLatin1String(kind);
        };
      };
      const auto always = [](const QString& text) {
        return [text](const CommandState&, const CommandContext&) { return text; };
      };
      def.inputs.append(choiceInput(QStringLiteral("slope_areas"), tr("Surfaces to Cut"),
                                    {{QStringLiteral("both"), QStringLiteral("Steep and Shallow")},
                                     {QStringLiteral("steep"), QStringLiteral("Steep Only")},
                                     {QStringLiteral("shallow"), QStringLiteral("Shallow Only")}},
                                    QStringLiteral("both"))
                            .withHeading(tr("Surfaces"))
                            .withTooltip(tr("Steep surfaces get level passes, shallow ones loops or parallel passes")));
      def.inputs.append(valueInput(QStringLiteral("slope"), tr("Split Angle"), ValueKind::Angle, QString())
                            .withAutoFromModel(always(tr("30°")))
                            .withTooltip(tr("Surfaces steeper than this from the horizontal are steep, the rest "
                                            "shallow; empty: 30°")));
      def.inputs.append(valueInput(QStringLiteral("overlap"), tr("Overlap"), ValueKind::Length, QString())
                            .withAutoFromModel(worked("overlap"))
                            .withTooltip(tr("How far passes run on past the border; at a wall's top only shallow ones do. "
                                            "Empty: 3 stepovers")));
      def.inputs.append(checkInput(QStringLiteral("slope_exclude_flats"), tr("Exclude Flat Areas"))
                            .withTooltip(tr("Leaves out the level floors, for Horizontal Finishing or a flat end mill; "
                                            "off: they are cut too")));
      def.inputs.append(checkInput(QStringLiteral("slope_contact_only"), tr("Contact Only"), true)
                            .withTooltip(tr("Leaves out the passes that would only roll over a sharp edge with nothing to cut "
                                            "behind it")));
      def.inputs.append(valueInput(QStringLiteral("slope_from"), tr("Slope From"), ValueKind::Angle, QString())
                            .withAutoFromModel(always(tr("0°")))
                            .withTooltip(tr("Leaves out the surfaces shallower than this; empty: none")));
      def.inputs.append(valueInput(QStringLiteral("slope_to"), tr("Slope To"), ValueKind::Angle, QString())
                            .withAutoFromModel(always(tr("90°")))
                            .withTooltip(tr("Leaves out the surfaces steeper than this; empty: none")));
      def.inputs.append(selectionInput(QStringLiteral("avoid_faces"), tr("Avoid Faces"), SelectKind::Face, 0, 0)
                            .withEmptyText(tr("None"))
                            .withTooltip(tr("Faces the tool keeps away from: nothing is cut nearer to them than the "
                                            "Avoid Clearance")));
      def.inputs.append(valueInput(QStringLiteral("avoid_clearance"), tr("Avoid Clearance"), ValueKind::Length,
                                   QString())
                            .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                              return cmd::lengthText(0.0, context);
                            })
                            .withVisible([](const CommandState& state) {
                              return !state.items(QStringLiteral("avoid_faces")).isEmpty();
                            })
                            .withTooltip(tr("How far the tool stays from the faces to avoid, at least the stock to "
                                            "leave")));
      def.inputs.append(valueInput(QStringLiteral("cusp"), tr("Cusp Height"), ValueKind::Length, QString())
                            .withAutoFromModel(worked("cusp"))
                            .withTooltip(tr("How high the ridges between the passes may be; it gives the Stepover and "
                                            "the Step Down")));
      def.inputs.append(choiceInput(QStringLiteral("slope_order"), tr("Priority"),
                                    {{QStringLiteral("top_first"), QStringLiteral("Top First")},
                                     {QStringLiteral("steep_first"), QStringLiteral("Steep First")},
                                     {QStringLiteral("shallow_first"), QStringLiteral("Shallow First")}},
                                    QStringLiteral("top_first"))
                            .withVisible([](const CommandState& state) {
                              return state.choice(QStringLiteral("slope_areas")) == QStringLiteral("both");
                            })
                            .withTooltip(tr("What is cut first: the highest areas, the steep or the shallow ones")));
      def.inputs.append(checkInput(QStringLiteral("slope_by_depth"), tr("Order by Depth"))
                            .withVisible(areasNot("shallow"))
                            .withTooltip(tr("Cuts all the walls level by level; off: each wall to its bottom before "
                                            "the next")));
      def.inputs.append(checkInput(QStringLiteral("slope_spiral_steep"), tr("Steep: Spiral"), true)
                            .withVisible(areasNot("shallow"))
                            .withTooltip(tr("Goes down round closed walls in one spiral; off: a short step down between "
                                            "the levels")));
      def.inputs.append(choiceInput(QStringLiteral("slope_shallow"), tr("Shallow Passes"),
                                    {{QStringLiteral("scallop"), QStringLiteral("Scallop")},
                                     {QStringLiteral("parallel"), QStringLiteral("Parallel")}},
                                    QStringLiteral("scallop"))
                            .withVisible(areasNot("steep"))
                            .withTooltip(tr("Loops that follow the area's outline, evenly apart on the surface, or "
                                            "straight passes side by side")));
      def.inputs.append(checkInput(QStringLiteral("slope_spiral_shallow"), tr("Shallow: Spiral"))
                            .withVisible(shallowIs("scallop"))
                            .withTooltip(tr("Goes from loop to loop in one spiral; off: a short step over between the "
                                            "loops")));
      def.inputs.append(valueInput(QStringLiteral("angle"), tr("Pass Angle"), ValueKind::Angle, QStringLiteral("0 deg"))
                            .withVisible(shallowIs("parallel"))
                            .withTooltip(tr("The parallel passes' direction from the work's X axis")));
      def.inputs.append(
          valueInput(QStringLiteral("no_engagement_feed"), tr("No-Engagement Feedrate"), ValueKind::Length, QString())
              .withAutoFromModel([](const CommandState&, const CommandContext&) {
                return MainWindow::tr("cutting feed");
              })
              .withTooltip(tr("The feed back over a pass just cut, where that is quicker than lifting")));
    } else {
      def.inputs.append(valueInput(QStringLiteral("slope"), tr("Shallowest Slope"), ValueKind::Angle, QString())
                            .withHeading(tr("Surfaces"))
                            .withAuto(everySlope)
                            .withTooltip(tr("Cuts only where the surface is at least this steep; empty: every slope")));
    }
  }
  // A 2D Chamfer's size (in place of the depths: it goes as deep as its
  // width asks, at each edge's own height).
  if (deburr) {
    cam::appendDeburrRows(def.inputs, [autoCache, type](const char* key, const CommandState& state,
                                                        const CommandContext& context) {
      return camAutoValues(*autoCache, state, context, type).value(QLatin1String(key)).toObject();
    });
    def.inputs.append(valueInput(QStringLiteral("bottom"), tr("Bottom"), ValueKind::Length, QString())
                          .withHeading(tr("Depths"))
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("None"); })
                          .withTooltip(tr("The tool's tip goes no lower than this, in the work's Z; empty: as low as "
                                          "the edges need")));
  }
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
  // A pointed V-bit's flat floor (mitcad#5844): the note about its ridges
  // under Flat Depth (an Inlay's under Pocket Depth) with the end mill the
  // model offers for it (`cam_operation_auto`'s `vcarve_clearance_tool`),
  // while no Clearance Tool is ticked; the button beside it ticks that end
  // mill.
  const auto offer = std::make_shared<VCarveClearanceOffer>();
  const auto ridgeNote = [autoCache, offer, type](const CommandState& state, const CommandContext& context) {
    *offer = VCarveClearanceOffer();
    if (!tickedClearanceTools(state).isEmpty()) {
      return QString();
    }
    const QJsonValue offered = camAutoValues(*autoCache, state, context, type)
                                   .value(QStringLiteral("vcarve_clearance_tool"))
                                   .toObject()
                                   .value(QStringLiteral("value"));
    if (!offered.isDouble()) {
      return QString();
    }
    const QJsonArray mills = clearanceMillsOf(state);
    for (int i = 0; i < kClearanceRows && i < mills.size(); ++i) {
      const QJsonObject mill = mills.at(i).toObject();
      if (mill.value(QStringLiteral("number")).toInt() == offered.toInt()) {
        offer->tool = offered.toInt();
        offer->row = i;
        offer->label = toolLabel(mill);
      }
    }
    if (offer->tool == 0) {
      return QString();
    }
    return MainWindow::tr("A pointed V-bit leaves ridges on a flat floor: %1 can clear it flat first.")
        .arg(offer->label);
  };
  // An Inlay's halves and lengths (mitcad#8015), the same picks and values
  // for the pocket and the piece, each in a setup of its own.
  if (inlay) {
    const auto piece = [](const CommandState& state) {
      return state.choice(QStringLiteral("inlay_half")) == QStringLiteral("piece");
    };
    def.inputs.append(choiceInput(QStringLiteral("inlay_half"), tr("Half"),
                                  {{QStringLiteral("pocket"), QStringLiteral("Pocket")},
                                   {QStringLiteral("piece"), QStringLiteral("Piece")}},
                                  QStringLiteral("pocket"))
                          .withoutMakeDefault()
                          .withTooltip(tr("The pocket in the base, or the piece turned over into it: cut each in its "
                                          "own setup, the same areas")));
    def.inputs.append(valueInput(QStringLiteral("inlay_pocket_depth"), tr("Pocket Depth"), ValueKind::Length, QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Needed"); })
                          .withTooltip(tr("How deep the pocket is, the same for both halves"))
                          .withRowNote(ridgeNote));
    def.inputs.last().autoFromModel = true; // its note read while the model is idle
    def.inputs.append(valueInput(QStringLiteral("inlay_bottom_gap"), tr("Bottom Gap"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("inlay_bottom_gap"))
                          .withAutoSource(source("inlay_bottom_gap"))
                          .withTooltip(tr("The room for glue between the piece and the pocket's floor, the same for both "
                                          "halves")));
    def.inputs.append(valueInput(QStringLiteral("inlay_surface_gap"), tr("Surface Gap"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("inlay_surface_gap"))
                          .withAutoSource(source("inlay_surface_gap"))
                          .withVisible(piece)
                          .withTooltip(tr("The room between the two surfaces for sawing or planing the backing off")));
    def.inputs.append(valueInput(QStringLiteral("inlay_border_width"), tr("Border Width"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("inlay_border_width"))
                          .withAutoSource(source("inlay_border_width"))
                          .withVisible(piece)
                          .withTooltip(tr("How far round the areas the piece's surroundings are cleared")));
    // Another kind of walls takes another cutter.
    def.inputs.append(choiceInput(QStringLiteral("inlay_walls"), tr("Walls"),
                                  {{QStringLiteral("sloping"), QStringLiteral("Sloping")},
                                   {QStringLiteral("straight"), QStringLiteral("Straight")}},
                                  QStringLiteral("sloping"))
                          .withoutMakeDefault()
                          .withOnChange(recheckTool)
                          .withTooltip(tr("Sloping: a V-bit's, which wedge together. Straight: a flat end mill's, "
                                          "with rounded corners")));
    def.inputs.append(valueInput(QStringLiteral("inlay_side_clearance"), tr("Side Clearance"), ValueKind::Length,
                                 QString())
                          .withAutoFromModel(worked("inlay_side_clearance"))
                          .withAutoSource(source("inlay_side_clearance"))
                          .withVisible(straightInlay)
                          .withTooltip(tr("How much smaller than the pocket the piece is on each side")));
  }
  // A V-Carve's depth comes from the outlines' width (mitcad#5828): Start
  // Depth, Flat Depth, Sharp Corner Angle, Tolerance, Flat Stepover and
  // Preserve Order; its Depths below have Top and Maximum Stepdown.
  if (vcarve && !inlay) {
    def.inputs.append(valueInput(QStringLiteral("vcarve_start_depth"), tr("Start Depth"), ValueKind::Length, QString())
                          .withHeading(tr("V-Carve"))
                          .withAutoFromModel(worked("vcarve_start_depth"))
                          .withAutoSource(source("vcarve_start_depth"))
                          .withTooltip(tr("How far below the outlines' top the carving starts")));
    def.inputs.append(valueInput(QStringLiteral("vcarve_flat_depth"), tr("Flat Depth"), ValueKind::Length, QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("Off"); })
                          .withTooltip(tr("The deepest the V-bit goes; wider parts get a flat floor. Empty: no limit"))
                          .withRowNote(ridgeNote));
    def.inputs.last().autoFromModel = true; // its note read while the model is idle
  }
  if (vcarve) {
    def.inputs.append(
        noteInput(
            QStringLiteral("vcarve_clearance_offer"),
            [offer](const CommandState&) {
              InputNote note;
              if (offer->tool != 0) {
                note.actions << MainWindow::tr("Use %1").arg(offer->label);
              }
              return note;
            },
            nullptr)
            .withNoteEdit([offer](int, CommandState& state, const CommandContext&) {
              if (offer->tool == 0) {
                return;
              }
              state.setChecked(clearanceRow(offer->row), true);
              qInfo().noquote() << QStringLiteral("CAM V-Carve clearance tool offered and ticked: %1").arg(offer->label);
            })
            .withVisible([offer](const CommandState& state) {
              return offer->tool != 0 && tickedClearanceTools(state).isEmpty();
            })
            .withTooltip(tr("Ticks this end mill in the Clearance Tools: it clears the floor before the V-bit")));
    def.inputs.append(valueInput(QStringLiteral("vcarve_flat_stepover"), tr("Flat Stepover"), ValueKind::Length,
                                 QString())
                          .withAutoFromModel(worked("vcarve_flat_stepover"))
                          .withAutoSource(source("vcarve_flat_stepover"))
                          .withTooltip(tr("How far apart the passes clearing a flat floor run"))
                          .withVisible([inlay](const CommandState& state) {
                            return inlay ? !straightInlay(state)
                                         : !state.text(QStringLiteral("vcarve_flat_depth")).trimmed().isEmpty();
                          }));
    // What follows is the V-bit's: none of it with an Inlay's straight walls.
    const auto byVBit = [](const CommandState& state) { return !straightInlay(state); };
    def.inputs.append(valueInput(QStringLiteral("vcarve_sharp_corner_angle"), tr("Sharp Corner Angle"),
                                 ValueKind::Angle, QString())
                          .withAutoFromModel(worked("vcarve_sharp_corner_angle", ValueKind::Angle))
                          .withAutoSource(source("vcarve_sharp_corner_angle"))
                          .withVisible(byVBit)
                          .withTooltip(tr("Corners at least this open are not carved into")));
    def.inputs.append(valueInput(QStringLiteral("vcarve_tolerance"), tr("Tolerance"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("vcarve_tolerance"))
                          .withAutoSource(source("vcarve_tolerance"))
                          .withVisible(byVBit)
                          .withTooltip(tr("How far the fitted path may stray from the exact one, across and in depth")));
    def.inputs.append(checkInput(QStringLiteral("vcarve_preserve_order"), tr("Preserve Order"))
                          .withVisible(byVBit)
                          .withTooltip(tr("Carves the areas in the order picked; off: nearest first")));
    // Corner Sharpen (VC5, mitcad#5834): with V-Carve Clearances before it.
    // An Inlay's V-bit follows its corners as they are.
    if (!inlay) {
      def.inputs.append(checkInput(QStringLiteral("vcarve_corner_sharpen"), tr("Corner Sharpen"))
                            .withTooltip(tr("Runs the V-bit into the corners the clearance tools leave round")));
    }
    // Clearance Tools (VC4, mitcad#5844): the flat end mills of the setup's
    // machine, largest first, one row each; Finish adds, keeps or deletes
    // the V-Carve Clearances before the V-Carve to match.
    def.inputs.append(noteInput(
                          QStringLiteral("vcarve_clearance_tools"),
                          [](const CommandState& state) {
                            InputNote note;
                            const auto count = clearanceMillsOf(state).size();
                            if (count == 0) {
                              note.text = MainWindow::tr("The setup's machine has no flat end mill.");
                            } else {
                              note.text = MainWindow::tr("Each one ticked clears the flat floor first, largest first.");
                            }
                            if (count > kClearanceRows) {
                              note.text += QLatin1Char(' ') +
                                           MainWindow::tr("The %n largest are listed.", nullptr, kClearanceRows);
                            }
                            return note;
                          },
                          nullptr, tr("Clearance Tools"))
                          .withTooltip(tr("End mills that clear the flat floor before the V-bit, each an operation of "
                                          "its own")));
    for (int i = 0; i < kClearanceRows; ++i) {
      def.inputs.append(checkInput(clearanceRow(i), tr("Clearance Tool"))
                            .withoutMakeDefault()
                            .withLabel([i](const CommandState& state) {
                              const QJsonArray mills = clearanceMillsOf(state);
                              return i < mills.size() ? toolLabel(mills.at(i).toObject())
                                                      : MainWindow::tr("Clearance Tool");
                            })
                            .withVisible([i](const CommandState& state) { return i < clearanceMillsOf(state).size(); })
                            .withTooltip(inlay ? tr("Ticked: a V-Carve Clearance with this end mill runs before the Inlay")
                                               : tr("Ticked: a V-Carve Clearance with this end mill runs before the "
                                                    "V-Carve")));
    }
  }
  if (trace) {
    cam::appendTraceRows(def.inputs, [worked](const char* key) { return worked(key); }, source);
  }
  if (vcarve || trace) {
    // A text typed here (mitcad#5836): its words, look and place, kept
    // with the operation; Edit as Sketch makes it a sketch of its own.
    const QString textRow = textPrefix(type);
    const auto typing = [textRow](const CommandState& state) {
      return !state.text(textRow + QStringLiteral("text")).trimmed().isEmpty();
    };
    def.inputs.append(
        textInput(textRow + QStringLiteral("text"), tr("Text"))
            .withTooltip(trace ? tr("Words to trace at the place picked below; empty: only what is picked above")
                               : tr("Words to carve at the place picked below; empty: only what is picked above"))
            .withButton(tr("Edit as Sketch"),
                        trace ? tr("Makes the saved typed text a sketch of its own, which the Trace then follows")
                        : inlay
                            ? tr("Makes the saved typed text a sketch of its own, which the Inlay then follows")
                            : tr("Makes the saved typed text a sketch of its own, which the V-Carve then carves"),
                        [this, trace](const CommandState& state, const CommandContext&) {
                          const int operation = idOf(state.object(QStringLiteral("edited")));
                          if (operation <= 0) {
                            return;
                          }
                          // After the panel is closed: the sketch opens in
                          // sketch mode.
                          QTimer::singleShot(0, this, [this, operation, trace] {
                            cancelCommands();
                            QJsonObject result;
                            if (!runModelCommand(
                                    QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_operation_text_to_sketch")},
                                                {QStringLiteral("operation"), operation}},
                                    &result)) {
                              return;
                            }
                            const QString sketch = result.value(QStringLiteral("sketch")).toString();
                            qInfo().noquote() << QStringLiteral("%1 text edited as a sketch: %2")
                                                     .arg(trace ? QStringLiteral("Trace") : QStringLiteral("V-Carve"),
                                                          sketch);
                            editSketch(sketch);
                          });
                        })
            .withButtonEnabled([this](const CommandState& state) {
              const QJsonObject op = m_snapshot.camOperation(idOf(state.object(QStringLiteral("edited"))));
              const QJsonArray inputs = op.value(QStringLiteral("inputs")).toArray();
              return std::any_of(inputs.begin(), inputs.end(), [](const QJsonValue& input) {
                return str(input.toObject(), "kind") == QStringLiteral("text");
              });
            }));
    // The sketch's Edit Text's chooser (mitcad#6177). A Trace's words start
    // in the bundled single-line font: one cut a stroke.
    def.inputs.append(cmd::fontInput(def.id, trace ? QStringLiteral("Trace") : QStringLiteral("V-Carve"),
                                     textRow + QStringLiteral("font"),
                                     [this]() -> DocumentHost* { return this; },
                                     trace ? sketch::singleLineFontFamily() : QString())
                          .withVisible(typing));
    def.inputs.append(valueInput(textRow + QStringLiteral("text_height"), tr("Text Height"), ValueKind::Length,
                                 QStringLiteral("10 mm"))
                          .withVisible(typing)
                          .withTooltip(tr("How high the text is: its font size")));
    // A value row without Auto needs a value: 0° unless turned.
    def.inputs.append(valueInput(textRow + QStringLiteral("text_angle"), tr("Text Angle"), ValueKind::Angle,
                                 QStringLiteral("0 deg"))
                          .withVisible(typing)
                          .withTooltip(tr("Turns the text from the work's X. Along an edge it follows the edge")));
    def.inputs.append(choiceInput(textRow + QStringLiteral("text_align"), tr("Alignment"),
                                  {{QStringLiteral("left"), QStringLiteral("Left")},
                                   {QStringLiteral("center"), QStringLiteral("Center")},
                                   {QStringLiteral("right"), QStringLiteral("Right")}},
                                  QStringLiteral("left"))
                          .withVisible(typing)
                          .withTooltip(tr("Which end of the text is at the place picked, or where along the edge "
                                          "it goes")));
    def.inputs.append(choiceInput(textRow + QStringLiteral("text_valign"), tr("Vertical Alignment"),
                                  {{QStringLiteral("baseline"), QStringLiteral("Baseline")},
                                   {QStringLiteral("bottom"), QStringLiteral("Bottom")},
                                   {QStringLiteral("middle"), QStringLiteral("Middle")},
                                   {QStringLiteral("top"), QStringLiteral("Top")}},
                                  QStringLiteral("baseline"))
                          .withVisible(typing)
                          .withTooltip(tr("Which height of the text is at the place picked or on the edge")));
    def.inputs.append(
        selectionInput(textRow + QStringLiteral("text_at"), tr("Place At"),
                       SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point | SelectKind::Edge |
                           SelectKind::SketchCurve | SelectKind::Face,
                       0, 1)
            .withAccepts([](const SelectionItem& item) {
              if (isSketchText(item)) {
                return false;
              }
              return item.kind != SelectKind::Face || item.geometry == QStringLiteral("plane");
            })
            .withVisible(typing)
            .withTooltip(tr("A point, an edge or sketch curve the text runs along, or a planar face: its middle")));
  }
  // What an empty field of a ramp takes from another field: as typed there
  // or as worked out.
  const auto typedOrWorked = [worked](const char* key) {
    const auto fromModel = worked(key);
    return [key, fromModel](const CommandState& state, const CommandContext& context) {
      const QString typed = state.text(QLatin1String(key)).trimmed();
      return typed.isEmpty() ? fromModel(state, context) : typed;
    };
  };
  if (!chamfer && !deburr) {
  if (vcarve) {
    // A V-Carve's areas start at their own heights unless Top is set; it
    // has no Bottom (mitcad#5828).
    def.inputs.append(valueInput(QStringLiteral("top"), tr("Top"), ValueKind::Length, QString())
                          .withHeading(tr("Depths"))
                          .withAuto([](const CommandState&, const CommandContext&) {
                            return MainWindow::tr("Each area's own");
                          })
                          .withTooltip(tr("Where the carving starts, in the work's Z; empty: each area's own height")));
  } else if (!vclear) {
  // (A V-Carve Clearance cuts from its V-Carve's Start Depth down to its
  // Flat Depth: no Top or Bottom, mitcad#5844.)
  def.inputs.append(valueInput(QStringLiteral("top"), tr("Top"), ValueKind::Length, QString())
                        .withHeading(tr("Depths"))
                        .withAutoFromModel(worked("top"))
                        .withAutoSource(source("top"))
                        .withTooltip(tr("Where the cut starts, in work Z or on the live-tool diameter; empty: the "
                                        "stock's top")));
  if (texture) {
    // On the bodies' surfaces the strokes go down from those.
    def.inputs.last().withVisible([](const CommandState& state) { return !cam::texturesSurface(state); });
  }
  QString bottomTip = tr("Cut depth in work Z or on the live-tool diameter, with Auto from the picks");
  if (contour) {
    bottomTip = tr("On a mill, Auto uses the picked floor or the stock bottom for an outside cutout");
  } else if (drill) {
    bottomTip = tr("On a mill, Auto needs a blind hole with a clear depth");
  } else if (horizontal) {
    bottomTip = tr("Level areas below it are not cut; empty: the stock's bottom");
  } else if (bore) {
    bottomTip = tr("Where the cut ends, in the work's Z; empty: each hole's own bottom");
  } else if (thread) {
    bottomTip = tr("Where the thread ends, in the work's Z; empty: with the hole's own thread or wall");
  } else if (trace) {
    bottomTip = tr("One depth for every line, in the work's Z; empty: from each line's own height");
  }
  // (A Texture's Cut Depths say how deep it goes.)
  if (!texture) {
  def.inputs.append(valueInput(QStringLiteral("bottom"), tr("Bottom"), ValueKind::Length, QString())
                        // A saved Contour or Drill that keeps the stock's
                        // bottom shows it, as Generate cuts it; its picks'
                        // once Use Picks to Resolve Bottom is on.
                        .withAutoFromModel(worked("bottom"))
                        .withAutoSource(source("bottom"))
                        .withTooltip(bottomTip));
  }
  } // !vcarve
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
  // Raster finishing has no levels, horizontal finishing the areas' own, a
  // Helical Bore its turns; Round Finishing has none either.
  if (!raster && !horizontal && !bore && !thread && !roundFinish) {
    QString stepTip = tr("The deepest pass; empty: calculated for the stock material, without one from the flutes or "
                         "diameter");
    if (drill) {
      stepTip = tr("The depth of each peck; empty: from the tool");
    } else if (type == QStringLiteral("waterline_finish")) {
      stepTip = tr("The height between levels; empty: a tenth of the diameter");
    } else if (slopeFinish) {
      stepTip = tr("The height between the level passes; empty: from the Cusp Height");
    }
    if (inlay) {
      // A piece is cut from solid material: no one pass (mitcad#8015).
      def.inputs.append(
          valueInput(QStringLiteral("step_down"), tr("Maximum Stepdown"), ValueKind::Length, QString())
              .withAutoFromModel([taken = worked("step_down")](const CommandState& state, const CommandContext& context) {
                if (straightInlay(state)) {
                  return taken(state, context);
                }
                return state.choice(QStringLiteral("inlay_half")) == QStringLiteral("piece") ? MainWindow::tr("Needed")
                                                                                          : MainWindow::tr("One pass");
              })
              .withAutoSource(source("step_down"))
              .withTooltip(tr("The deepest pass from the material's surface")));
    } else if (vcarve) {
      // One pass when empty (mitcad#5828).
      def.inputs.append(valueInput(QStringLiteral("step_down"), tr("Maximum Stepdown"), ValueKind::Length, QString())
                            .withAuto([](const CommandState&, const CommandContext&) {
                              return MainWindow::tr("One pass");
                            })
                            .withTooltip(tr("The deepest pass from Start Depth; empty: one pass")));
    } else {
    // A V-Carve Clearance's: its Maximum Stepdown (mitcad#5844).
    def.inputs.append(valueInput(QStringLiteral("step_down"), vclear ? tr("Maximum Stepdown") : tr("Step Down"),
                                 ValueKind::Length, QString())
                          .withAutoFromModel(worked("step_down"))
                          .withAutoSource(source("step_down"))
                          .withTooltip(stepTip));
    }
  }
  // Waterline Finishing level by level or in one ramp down each wall
  // (mitcad#6016), the ramp's values as a Contour's.
  if (type == QStringLiteral("waterline_finish")) {
    const auto descentRamps = [](const CommandState& state) {
      return state.choice(QStringLiteral("descent")) == QStringLiteral("ramp");
    };
    def.inputs.append(choiceInput(QStringLiteral("descent"), tr("Descent"),
                                  {{QStringLiteral("constant_z"), QStringLiteral("Constant Z")},
                                   {QStringLiteral("ramp"), QStringLiteral("Ramp")}},
                                  QStringLiteral("constant_z"))
                          .withTooltip(tr("Constant Z cuts level by level; Ramp goes round each wall going down all the way")));
    def.inputs.append(valueInput(QStringLiteral("descent_angle"), tr("Ramping Angle"), ValueKind::Angle,
                                 QStringLiteral("2 deg"))
                          .withTooltip(tr("How steeply the tool goes down round the walls, at most"))
                          .withVisible(descentRamps));
    def.inputs.append(valueInput(QStringLiteral("descent_stepdown"), tr("Maximum Ramp Stepdown"), ValueKind::Length,
                                 QString())
                          .withAutoFromModel(typedOrWorked("step_down"))
                          .withTooltip(tr("The most it goes down in one lap; empty: the Step Down"))
                          .withVisible(descentRamps));
    def.inputs.append(valueInput(QStringLiteral("descent_feed"), tr("Ramp Feedrate"), ValueKind::Length, QString())
                          .withAutoFromModel(typedOrWorked("feed"))
                          .withTooltip(tr("The feed of the laps going down; empty: the cutting feed"))
                          .withVisible(descentRamps));
  }
  } // !chamfer && !deburr
  // A Helical Bore's turns and its finishing pass (mitcad#6014).
  if (bore) {
    def.inputs.append(valueInput(QStringLiteral("bore_pitch"), tr("Pitch"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("bore_pitch"))
                          .withAutoSource(source("bore_pitch"))
                          .withTooltip(tr("The most each turn goes down, at most the tool's flutes; empty: from the "
                                          "Ramping Angle")));
    def.inputs.append(valueInput(QStringLiteral("bore_angle"), tr("Ramping Angle"), ValueKind::Angle, QString())
                          .withAutoFromModel([autoCache, type](const CommandState& state, const CommandContext& context) {
                            const QJsonObject angle = camAutoValues(*autoCache, state, context, type)
                                                          .value(QStringLiteral("bore_angle"))
                                                          .toObject();
                            const QJsonValue degrees = angle.value(QStringLiteral("value"));
                            if (degrees.isDouble()) {
                              return QStringLiteral("%1°").arg(cam::shortNumber(degrees.toDouble()));
                            }
                            return str(angle, "source") == QStringLiteral("none") ? MainWindow::tr("none") : QString();
                          })
                          .withTooltip(tr("The steepest the tool goes down along the helix; empty: 3°, or none with a "
                                          "Pitch")));
    const auto finishing = [](const CommandState& state) { return state.checked(QStringLiteral("bore_finish")); };
    def.inputs.append(checkInput(QStringLiteral("bore_finish"), tr("Finishing Pass"), true)
                          .withTooltip(tr("One more helix at the wall after the roughing")));
    def.inputs.append(valueInput(QStringLiteral("bore_finish_stock"), tr("Finishing Stock"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("bore_finish_stock"))
                          .withAutoSource(source("bore_finish_stock"))
                          .withTooltip(tr("What the roughing leaves on the wall for the finishing pass"))
                          .withVisible(finishing));
    def.inputs.append(valueInput(QStringLiteral("bore_finish_feed"), tr("Finish Feedrate"), ValueKind::Length, QString())
                          .withAutoFromModel([worked](const CommandState& state, const CommandContext& context) {
                            const QString typed = state.text(QStringLiteral("feed")).trimmed();
                            return typed.isEmpty() ? worked("feed")(state, context) : typed;
                          })
                          .withTooltip(tr("The feed of the finishing pass, a length per minute; empty: the cutting feed"))
                          .withVisible(finishing));
  }
  // Thread Milling's thread, depth and passes (cam/CamThreadMillPanel).
  if (thread) {
    const auto threadAuto = [autoCache, type](const char* key, const CommandState& state, const CommandContext& context) {
      return camAutoValues(*autoCache, state, context, type).value(QLatin1String(key)).toObject();
    };
    // (A read while the model is busy waits: what was said last stays.)
    const auto differs = [this, autoCache, type](const CommandState& state) {
      const QJsonObject values = modelBusy() ? autoCache->values : camAutoValues(*autoCache, state, *this, type);
      return values.value(QStringLiteral("thread_notice")).toObject();
    };
    cam::appendThreadRows(def.inputs, threadAuto, differs, [this] { return lengthUnit(); });
    cam::appendThreadDepthRows(def.inputs, threadAuto);
    def.inputs.append(valueInput(QStringLiteral("stock_to_leave"), tr("Allowance"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("stock_to_leave"))
                          .withTooltip(tr("Left on the thread's depth; less than 0 cuts deeper, for a looser thread")));
  }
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
                        .withTooltip(tr("Where the tool lifts between cuts, and rapids end without a Feed Height; "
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
  // A Contour's Width and Height of Cut, for
  // Calculate… only: a full slot and the step down unless given, as a
  // share of the tool's diameter or a distance.
  if (contour) {
    for (const auto& [id, label, plain, plainTip] :
         {std::tuple{"width_of_cut", tr("Width of Cut"), QStringLiteral("Full Slot"),
                     tr("How wide the cut on the tool is expected to be, for Calculate…; Full Slot: the whole tool")},
          std::tuple{"height_of_cut", tr("Height of Cut"), QStringLiteral("Step Down"),
                     tr("How tall the cut on the tool is expected to be, for Calculate…; Step Down: the step down")}}) {
      const QString mode = QString::fromLatin1(id);
      def.inputs.append(choiceInput(mode, label,
                                    {{QString(), plain},
                                     {QStringLiteral("percent"), QStringLiteral("% of Tool Diameter")},
                                     {QStringLiteral("length"), QStringLiteral("Distance")}},
                                    QString())
                            .withTooltip(plainTip));
      def.inputs.append(valueInput(mode + QStringLiteral("_percent"), tr("%1 (%)").arg(label), ValueKind::Unitless,
                                   QString())
                            .withTooltip(tr("A share of the tool's diameter, in percent"))
                            .withVisible([mode](const CommandState& state) {
                              return state.choice(mode) == QStringLiteral("percent");
                            }));
      def.inputs.append(valueInput(mode + QStringLiteral("_length"), tr("%1 Distance").arg(label), ValueKind::Length,
                                   QString())
                            .withTooltip(tr("The distance across the cut"))
                            .withVisible([mode](const CommandState& state) {
                              return state.choice(mode) == QStringLiteral("length");
                            }));
    }
  }
  // The speeds and feeds calculator: the stock material it works out for
  // (the setup's when none is chosen) and Calculate…, which fills in the
  // speeds below and the stepover and step down.
  const auto calcSwatches = std::make_shared<QHash<QString, QColor>>();
  def.inputs.append(choiceInput(QStringLiteral("calc_material"), tr("Stock Material"), {}, QString())
                        .withHeading(tr("Feeds and speeds"))
                        .withChoices([calcSwatches](const CommandState& state) {
                          const QVector<cam::StockMaterial> materials = calcMaterials(state);
                          *calcSwatches = stockColors(materials);
                          Choices choices = stockChoices(materials, state.choice(QStringLiteral("calc_material")), QString());
                          const QString name = cam::stockName(
                              setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt())
                                  .value(QStringLiteral("stock_material_now"))
                                  .toObject());
                          choices.prepend(qMakePair(QString(), name.isEmpty() ? MainWindow::tr("The setup's (not given)")
                                                                              : MainWindow::tr("The setup's (%1)").arg(name)));
                          return choices;
                        })
                        .withChoicePicker([](const CommandState& state) { return stockPickerRows(calcMaterials(state)); })
                        .withChoiceImages([calcSwatches](const QString& value) { return stockSwatch(*calcSwatches, value); })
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
                        .withTooltip(tr("A length per minute: 1200 mm or 40 in; empty: the tool's"))
                        // A drilling drills at its plunge feed: this one plays
                        // no part there (kept as it is; calculator S3b).
                        .withVisible([drill](const CommandState& state) { return !drill || setupOnLathe(state); }));
  if (contour || pocket) {
    // Slot Feedrate (mitcad#8014); empty: the cutting feed, as typed or the
    // tool's.
    def.inputs.append(valueInput(QStringLiteral("slot_feedrate"), tr("Slot Feedrate"), ValueKind::Length, QString())
                          .withAutoFromModel([feedWorked = worked("feed")](const CommandState& state,
                                                                           const CommandContext& context) {
                            const QString typed = state.text(QStringLiteral("feed")).trimmed();
                            return typed.isEmpty() ? feedWorked(state, context) : typed;
                          })
                          .withTooltip(tr("The feed per minute where the tool cuts at its full width; empty: the "
                                          "cutting feed everywhere")));
    def.inputs.append(choiceInput(QStringLiteral("feed_reduction"), tr("Feed Reduction"),
                                  {{QStringLiteral("slots_only"), QStringLiteral("Slots only")},
                                   {QStringLiteral("by_engagement"), QStringLiteral("By engagement")}},
                                  QStringLiteral("slots_only"))
                          .withTooltip(tr("Slots only slows full-width cuts; By engagement also corners, the more the "
                                          "deeper the tool cuts"))
                          .withVisible([](const CommandState& state) {
                            return !state.text(QStringLiteral("slot_feedrate")).trimmed().isEmpty();
                          }));
  }
  def.inputs.append(valueInput(QStringLiteral("plunge_feed"), tr("Plunge Feed per Minute"), ValueKind::Length, QString())
                        .withAutoFromModel(worked("plunge_feed"))
                        .withAutoSource(source("plunge_feed"))
                        .withTooltip(drill ? tr("A length per minute the drill goes in at; empty: the tool's")
                                           : tr("A length per minute for going down; empty: the tool's")));
  // Ramp Feed per Minute (RF1): the feed of ramps and helixes going down,
  // where the entry is one (a Contour's Ramp has its own Ramp Feedrate).
  if (contour || clearing || roughing || trace) {
    def.inputs.append(
        valueInput(QStringLiteral("ramp_feed"), tr("Ramp Feed per Minute"), ValueKind::Length, QString())
            .withAutoFromModel(worked("ramp_feed"))
            .withAutoSource(source("ramp_feed"))
            .withTooltip(tr("A length per minute for ramps and helixes going down into the material; empty: 70 % "
                            "of the feed"))
            .withVisible([](const CommandState& state) {
              const QString entry = state.choice(QStringLiteral("entry"));
              return !state.checked(QStringLiteral("contour_ramp")) && !entry.isEmpty() &&
                     entry != QStringLiteral("plunge");
            }));
  }
  if (drill) {
    // Feed per Rev (calculator S3b): the plunge feed over the spindle
    // speed; typed, it sets the plunge feed, and a new spindle speed keeps
    // it. Only the feed per minute is stored.
    def.inputs.append(
        valueInput(QStringLiteral("feed_per_rev"), tr("Feed per Rev"), ValueKind::Length, QString())
            .withAutoFromModel([autoCache, type](const CommandState& state, const CommandContext& context) {
              const std::optional<double> perRev = camDrillFeedPerRev(*autoCache, state, context, type);
              return perRev ? cmd::lengthText(*perRev, context) : QString();
            })
            .withTooltip(tr("How far the drill goes in one turn: typed, it sets the Plunge Feed per Minute from the "
                            "spindle speed"))
            .withVisible([](const CommandState& state) { return !setupOnLathe(state); })
            // Once typed in full (Tab, Enter), never at each key: "0.15 mm"
            // passes through "0.15 m".
            .withOnCommit([autoCache, type](CommandState& state, const CommandContext& context) {
              camApplyFeedPerRev(*autoCache, state, context, type);
            }));
    for (InputDef& input : def.inputs) {
      if (input.id == QStringLiteral("spindle_rpm")) {
        input.withOnChange([autoCache, type](CommandState& state, const CommandContext& context) {
          camApplyFeedPerRev(*autoCache, state, context, type);
        });
      }
    }
    // Chamfer Diameter (idea I7): with a spot drill, chamfer mill or
    // countersink, the chamfer's diameter at the top sets the Bottom from
    // the tool's cone; refused in words when the cone cannot cut it.
    def.inputs.append(
        valueInput(QStringLiteral("chamfer_diameter"), tr("Chamfer Diameter"), ValueKind::Length, QString())
            .withTooltip(tr("How wide the chamfer is at the top: sets the Bottom from the tool's angle and tip"))
            // Empty (a saved drilling keeps only its Bottom): the
            // diameter the Bottom cuts now, and nothing changes
            // (an empty field refused Finish).
            .withAuto([autoCache](const CommandState& state, const CommandContext& context) {
              const std::optional<CamCone> cone = camChamferCone(state);
              const std::optional<double> top = camHeightValue(*autoCache, state, "top");
              const std::optional<double> bottom = camHeightValue(*autoCache, state, "bottom");
              if (!cone || !top || !bottom || !(*top > *bottom)) {
                return MainWindow::tr("From Bottom");
              }
              const double diameter =
                  std::min(cone->tip + 2.0 * (*top - *bottom) * std::tan(cone->halfAngle),
                           cone->diameter > 0.0 ? cone->diameter : std::numeric_limits<double>::infinity());
              return cmd::lengthText(std::round(diameter * 1000.0) / 1000.0, context);
            })
            .withVisible([](const CommandState& state) {
              return !setupOnLathe(state) && camChamferCone(state).has_value();
            })
            .withRowNote([](const CommandState& state, const CommandContext& context) {
              if (state.text(QStringLiteral("chamfer_diameter")).trimmed().isEmpty()) {
                return QString();
              }
              return camChamferProblem(state, state.value(QStringLiteral("chamfer_diameter")), context.lengthUnit());
            })
            // Once typed in full (Tab, Enter), never at each key: "12" passes
            // through "1".
            .withOnCommit([autoCache](CommandState& state, const CommandContext& context) {
              camApplyChamferDiameter(*autoCache, state, context);
            }));
    def.inputs.last().autoFromModel = true; // its note read while the model is idle
  }
  // Adaptive Clearing spaces its cuts by the tool's engagement and Rest
  // Machining follows the walls: neither has a stepover (mitcad#2824).
  if (facing || type == QStringLiteral("pocket") || bore || roughing || raster || horizontal || vclear ||
      roundFinish || slopeFinish || texture) {
    def.inputs.append(valueInput(QStringLiteral("stepover"), tr("Stepover"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("stepover"))
                          .withAutoSource(source("stepover"))
                          .withTooltip(bore ? tr("How much wider each next helix is in a wide hole; empty: a share of "
                                                 "the diameter")
                                       : slopeFinish
                                            ? tr("The distance between the parallel passes; empty: from the Cusp Height")
                                            : tr("The distance between rows or loops; empty: a share of the diameter")));
  }
  if (texture) {
    def.inputs.last().withVisible(cam::texturesRows);
    cam::appendTextureRows(def.inputs, [worked](const char* key, ValueKind kind) { return worked(key, kind); }, source);
  }
  if (facing) {
    // Facing options (idea I2): which way the rows run, and every row cut
    // the same way. Defaults: today's rows along X, back and forth.
    def.inputs.append(choiceInput(QStringLiteral("facing_rows"), tr("Rows"),
                                  {{QStringLiteral("along_x"), QStringLiteral("Along X")},
                                   {QStringLiteral("along_y"), QStringLiteral("Along Y")},
                                   {QStringLiteral("long_side"), QStringLiteral("Along the Long Side")}},
                                  QStringLiteral("along_x"))
                          .withTooltip(tr("Which way the rows run; along the long side: fewer turns")));
    def.inputs.append(checkInput(QStringLiteral("one_way"), tr("One Way"))
                          .withTooltip(tr("Every row cut the same way: the tool goes back above the retract "
                                          "height")));
  }
  if (type == QStringLiteral("adaptive") || roughing) {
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
    // No-Engagement Feedrate; empty: the machine's maximum feed.
    def.inputs.append(
        valueInput(QStringLiteral("no_engagement_feed"), tr("No-Engagement Feedrate"), ValueKind::Length, QString())
            .withAutoFromModel(worked("no_engagement_feed"))
            .withAutoSource(source("no_engagement_feed"))
            .withTooltip(tr("The feed of the moves between cuts that cut nothing; empty: the machine's maximum feed")));
    // Lift Height; empty: stays at the floor.
    def.inputs.append(valueInput(QStringLiteral("lift_height"), tr("Lift Height"), ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("How far the tool lifts off the floor on the moves between cuts that cut "
                                          "nothing")));
  }
  if (contour || clearing || bore || surface) {
    def.inputs.append(valueInput(QStringLiteral("stock_to_leave"),
                                 leavesFloors(type) ? tr("Radial (wall) Stock to Leave") : tr("Stock to Leave"),
                                 ValueKind::Length, QString())
                          .withAutoFromModel(worked("stock_to_leave"))
                          .withTooltip(tr("Material left on the walls for a finishing pass")));
  }
  // A V-Carve Clearance's Allowance (its Stock to Leave, mitcad#5844): kept
  // off the V-bit's walls, for the V-bit's rings to finish.
  if (vclear) {
    def.inputs.append(valueInput(QStringLiteral("stock_to_leave"), tr("Allowance"), ValueKind::Length, QString())
                          .withAutoFromModel(worked("stock_to_leave"))
                          .withTooltip(tr("How far the end mill keeps inside the V-bit's walls; the V-bit cuts the "
                                          "rest")));
  }
  if (roughing) {
    // Empty: the floors keep what the walls do (mitcad#6015).
    const auto walls = worked("stock_to_leave");
    def.inputs.append(valueInput(QStringLiteral("axial_stock_to_leave"), tr("Axial (floor) Stock to Leave"),
                                 ValueKind::Length, QString())
                          .withAutoFromModel(walls)
                          .withTooltip(tr("Material left on the floors; empty: as much as on the walls")));
  } else if (horizontal) {
    def.inputs.append(valueInput(QStringLiteral("axial_stock_to_leave"), tr("Axial (floor) Stock to Leave"),
                                 ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("Material left on the floors; empty: none")));
  } else if (contour || clearing || bore) {
    def.inputs.append(valueInput(QStringLiteral("axial_stock_to_leave"), tr("Axial (floor) Stock to Leave"),
                                 ValueKind::Length, QString())
                          .withAutoFromModel([](const CommandState&, const CommandContext& context) {
                            return cmd::lengthText(0.0, context);
                          })
                          .withTooltip(tr("Material left on the floor: the bottom is cut this much higher; empty: none")));
  }
  if (type == QStringLiteral("adaptive") || roughing) {
    // Adaptive Clearing's Direction also offers Both Ways (GitHub #1254),
    // saved as climb with the kind's both_ways.
    def.inputs.append(choiceInput(QStringLiteral("direction"), tr("Direction"),
                                  {{QStringLiteral("climb"), QStringLiteral("Climb")},
                                   {QStringLiteral("conventional"), QStringLiteral("Conventional")},
                                   {QStringLiteral("both_ways"), QStringLiteral("Both Ways")}},
                                  QStringLiteral("climb"))
                          .withTooltip(tr("Climb or conventional milling; Both Ways also cuts back where that saves "
                                          "travel")));
  } else if (slopeFinish) {
    def.inputs.append(choiceInput(QStringLiteral("direction"), tr("Direction"),
                                  {{QStringLiteral("climb"), QStringLiteral("Climb")},
                                   {QStringLiteral("conventional"), QStringLiteral("Conventional")},
                                   {QStringLiteral("both_ways"), QStringLiteral("Both Ways")}},
                                  QStringLiteral("climb"))
                          .withTooltip(tr("Climb or conventional milling along the walls; Both Ways cuts open passes to "
                                          "and fro")));
  } else if (!drill && !raster && !trace && !texture) {
    def.inputs.append(choiceInput(QStringLiteral("direction"), tr("Direction"),
                                  {{QStringLiteral("climb"), QStringLiteral("Climb")},
                                   {QStringLiteral("conventional"), QStringLiteral("Conventional")}},
                                  QStringLiteral("climb"))
                          .withTooltip(tr("Climb or conventional milling")));
  }
  def.inputs.append(choiceInput(QStringLiteral("spindle"), tr("Spindle"),
                                {{QStringLiteral("cw"), QStringLiteral("Clockwise")}, {QStringLiteral("ccw"), QStringLiteral("Counterclockwise")}},
                                QStringLiteral("cw"))
                        .withTooltip(tr("Which way the spindle turns while the operation cuts")));
  def.inputs.append(choiceInput(QStringLiteral("coolant"), tr("Coolant"),
                                {{QStringLiteral("off"), QStringLiteral("Off")},
                                 {QStringLiteral("flood"), QStringLiteral("Flood")},
                                 {QStringLiteral("mist"), QStringLiteral("Mist")},
                                 {QStringLiteral("air"), QStringLiteral("Air Blast")}},
                                // A new operation floods:
                                // the calculator's speeds then hold. Saved
                                // ones keep theirs; Make Default overrides.
                                QStringLiteral("flood"))
                        .withTooltip(tr("What the machine sprays on the cut: nothing, flood coolant, mist or air")));
  if (contour || clearing || roughing || vclear) {
    // A Contour's ramp down the contour (mitcad#3017) takes the entry's
    // place: first under the heading, the entry's inputs hidden (their
    // values kept) while it is on. Its empty fields show the step down and
    // the cutting feed, as typed or as worked out.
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
                          .withTooltip(tr("How steeply the tool goes down along the ramp"))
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
                          .withTooltip(tr("How steeply the tool goes down along the helix"))
                          .withVisible(entryIs("helix")));
    if (type == QStringLiteral("adaptive") || roughing) {
      // Minimum Ramp Diameter; empty: the helix shrinks to fit.
      def.inputs.append(
          valueInput(QStringLiteral("min_ramp_diameter"), tr("Minimum Ramp Diameter"), ValueKind::Length, QString())
              .withAuto([text = worked("min_ramp_diameter")](const CommandState& state, const CommandContext& context) {
                const QString value = text(state, context);
                return value.isEmpty() ? MainWindow::tr("None") : value;
              })
              .withAutoSource(source("min_ramp_diameter"))
              .withTooltip(tr("The smallest helix allowed; an area too tight for it is left uncut, never plunged"))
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
    if (type == QStringLiteral("adaptive")) {
      // Predrill Positions: picked points, holes by their edge.
      def.inputs.append(selectionInput(QStringLiteral("predrill_positions"), tr("Predrill Positions"),
                                       SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point |
                                           SelectKind::Edge,
                                       0, 0)
                            .withTooltip(tr("Drilled holes or points: a closed area with one is entered there, straight down, "
                                            "with no ramp"))
                            .withVisible([](const CommandState& state) { return !setupOnLathe(state); }));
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
                          .withTooltip(tr("The radius of the lead's arc into the wall"))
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
                          .withTooltip(tr("Arc: an arc out of the wall. Perpendicular: a line square to it. Straight: "
                                          "a line along it"))
                          .withVisible(ownOut));
    def.inputs.append(valueInput(QStringLiteral("lead_out_radius"), tr("Lead-Out Radius"), ValueKind::Length,
                                 QStringLiteral("2 mm"))
                          .withTooltip(tr("The radius of the lead out's arc away from the wall"))
                          .withVisible([ownOut](const CommandState& state) {
                            return ownOut(state) && state.choice(QStringLiteral("lead_out_kind")) == QLatin1String("arc");
                          }));
    def.inputs.append(valueInput(QStringLiteral("lead_out_linear"), tr("Linear Lead-Out Distance"), ValueKind::Length,
                                 QString())
                          .withAuto([](const CommandState&, const CommandContext&) { return MainWindow::tr("none"); })
                          .withTooltip(tr("The lead out's straight line: after the arc, or all of a Perpendicular or "
                                          "Straight lead"))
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
    // Tab Layout (GitHub #1770): as many tabs on each outline, a tab
    // about every so many mm along it, so that a long outline gets more, or
    // one where each click is (mitcad#6197).
    const auto byLayout = [](const char* layout) {
      return [layout](const CommandState& state) {
        return state.checked(QStringLiteral("tabs")) &&
               state.choice(QStringLiteral("tab_layout")) == QLatin1String(layout);
      };
    };
    def.inputs.append(choiceInput(QStringLiteral("tab_layout"), tr("Tab Layout"),
                                  {{QStringLiteral("count"), QStringLiteral("By Count")},
                                   {QStringLiteral("spacing"), QStringLiteral("By Spacing")},
                                   {QStringLiteral("positions"), QStringLiteral("At Positions")}},
                                  QStringLiteral("count"))
                          .withTooltip(tr("Gives each outline the same number of tabs, tabs a set distance apart, "
                                          "or tabs where you click"))
                          .withVisible(checked("tabs")));
    def.inputs.append(valueInput(QStringLiteral("tab_count"), tr("Tab Count"), ValueKind::Unitless, QStringLiteral("4"))
                          .withTooltip(tr("How many tabs each outline gets, evenly spaced along it"))
                          .withVisible(byLayout("count")));
    def.inputs.append(
        valueInput(QStringLiteral("tab_spacing"), tr("Tab Spacing"), ValueKind::Length, QStringLiteral("100 mm"))
            .withTooltip(tr("About how far apart the tabs are along each outline; every outline gets at least one"))
            .withVisible(byLayout("spacing")));
    // Tab Positions (mitcad#6197): a click on an outline is a tab there, a
    // click on a tab takes it out (CamTabPositions).
    def.inputs.append(selectionInput(QStringLiteral("tab_positions"), tr("Tab Positions"),
                                     SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point |
                                         SelectKind::Edge | SelectKind::SketchCurve,
                                     1, 0)
                          .withConvertNow([](const SelectionItem& item, const CommandState& state,
                                             const CommandContext&) {
                            return cam::tabPosition(item, state.items(QStringLiteral("tab_positions")),
                                                    cam::tabReach(state.value(QStringLiteral("tab_width"))));
                          })
                          .withTooltip(tr("Click on an outline where a tab goes, on a tab to take it out; an "
                                          "outline without one gets no tabs"))
                          .withVisible(byLayout("positions")));
    def.inputs.append(choiceInput(QStringLiteral("tab_shape"), tr("Tab Shape"),
                                  {{QStringLiteral("flat"), QStringLiteral("Flat")},
                                   {QStringLiteral("triangular"), QStringLiteral("Triangular")}},
                                  QStringLiteral("flat"))
                          .withTooltip(tr("Flat lifts the tool straight over each tab; Triangular ramps it up to the "
                                          "middle and down"))
                          .withVisible(checked("tabs")));
    // Where a click would put a tab, or that it takes one out
    // (docs/ui-conventions.md, "Picking").
    def.hoverMarker = [](const QString& input, const SelectionItem& item, const CommandState& state,
                         const CommandContext& context) -> std::optional<PreviewMarker> {
      if (input != QStringLiteral("tab_positions")) {
        return std::nullopt;
      }
      const Selection& held = state.items(input);
      const SelectionItem taken =
          cam::tabPosition(item, held, cam::tabReach(state.value(QStringLiteral("tab_width"))));
      const std::optional<std::array<double, 3>> at = fixedPointOf(taken);
      if (!at) {
        return std::nullopt; // a vertex or a point: its own highlight
      }
      std::optional<gp_Pnt> seen = gp_Pnt((*at)[0], (*at)[1], (*at)[2]);
      if (!taken.occurrence.isEmpty()) {
        seen = cmd::clickInDesign(*at, cmd::componentsOf(context).value(QStringLiteral("occurrences")).toArray(),
                                  taken.occurrence);
      }
      if (!seen) {
        return std::nullopt;
      }
      PreviewMarker marker;
      marker.label = held.contains(taken) ? MainWindow::tr("Take out") : MainWindow::tr("Next tab");
      marker.point = *seen;
      marker.input = input;
      marker.provisional = true;
      return marker;
    };
    def.inputs.append(valueInput(QStringLiteral("tab_width"), tr("Tab Width"), ValueKind::Length, QStringLiteral("6 mm"))
                          .withTooltip(tr("How long each tab is along the outline"))
                          .withVisible(checked("tabs")));
    def.inputs.append(valueInput(QStringLiteral("tab_height"), tr("Tab Height"), ValueKind::Length, QStringLiteral("2 mm"))
                          .withTooltip(tr("How high the tabs stand above the bottom of the cut"))
                          .withVisible(checked("tabs")));
  }
  if (contour || pocket) {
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
                          .withTooltip(tr("Runs the last pass round the wall twice, the second as a spring pass")));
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
        {QStringLiteral("peck"), QStringLiteral("Deep Drilling - Full Retract")},
        {QStringLiteral("tapping"), QStringLiteral("Tapping")},
        {QStringLiteral("reaming"), QStringLiteral("Reaming - Feed Out")},
        {QStringLiteral("boring"), QStringLiteral("Boring - Dwell and Feed Out")},
        {QStringLiteral("stop_boring"), QStringLiteral("Stop Boring - Rapid Out, Spindle Turning")}};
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
    // Hole Order (idea I14): nearest first (as always), in rows, or as
    // picked; the moves between holes are checked as before (B1).
    def.inputs.append(choiceInput(QStringLiteral("hole_order"), tr("Hole Order"),
                                  {{QStringLiteral("nearest"), QStringLiteral("Nearest First")},
                                   {QStringLiteral("rows"), QStringLiteral("In Rows")},
                                   {QStringLiteral("picked"), QStringLiteral("As Picked")}},
                                  QStringLiteral("nearest"))
                          .withVisible([](const CommandState& state) { return !setupOnLathe(state); })
                          .withTooltip(tr("Nearest hole next; rows along X, each the other way; or the order "
                                          "picked")));
    // Rigid Tapping (H2b): on, the feed locked to the spindle; off, a
    // floating holder, which may dwell at the bottom.
    def.inputs.append(checkInput(QStringLiteral("rigid_tapping"), tr("Rigid Tapping"), true)
                          .withVisible([](const CommandState& state) { return drillTaps(state); })
                          .withTooltip(tr("The feed locked to the spindle, which needs an encoder; off: a floating "
                                          "tapping holder")));
    // Already Drilled (H3): the user's override of the drilled-first
    // check, for holes drilled in an earlier setup or by hand.
    def.inputs.append(checkInput(QStringLiteral("already_drilled"), tr("Already Drilled"))
                          .withVisible([](const CommandState& state) { return chosenToolNeedsHole(state); })
                          .withTooltip(tr("The holes are drilled in another setup or by hand: no check that this setup "
                                          "drilled them")));
    const auto spotOrDwell = cycleIs({"spot", "dwell", "boring", "stop_boring"});
    // The pecks' values, not with a tap (it never pecks).
    const auto pecks = cycleIs({"auto", "peck", "chip_break"});
    const auto pecking = [pecks](const CommandState& state) { return pecks(state) && !drillTaps(state); };
    def.inputs.append(valueInput(QStringLiteral("drill_dwell"), tr("Dwelling Period"), ValueKind::Unitless, QString())
                          .withVisible([spotOrDwell](const CommandState& state) {
                            return spotOrDwell(state) ||
                                   (drillTaps(state) && !state.checked(QStringLiteral("rigid_tapping")));
                          })
                          .withTooltip(tr("Seconds at the bottom of each hole; needed for Counterboring")));
    def.inputs.append(valueInput(QStringLiteral("peck_reduction"), tr("Pecking Depth Reduction"), ValueKind::Length,
                                 QString())
                          .withVisible(pecking)
                          .withTooltip(tr("Each peck after the first this much shorter; the pecks are then written "
                                          "as moves, not as a cycle")));
    def.inputs.append(valueInput(QStringLiteral("min_peck"), tr("Minimum Pecking Depth"), ValueKind::Length, QString())
                          .withVisible(pecking)
                          .withTooltip(tr("The reduced pecks never get shorter than this")));
    def.inputs.append(checkInput(QStringLiteral("tip_through"), tr("Drill Tip Through Bottom"))
                          .withVisible([](const CommandState& state) { return !drillTaps(state); })
                          .withTooltip(tr("Goes deeper by the drill's point length, so the full diameter comes "
                                          "through the bottom")));
    def.inputs.append(valueInput(QStringLiteral("break_through"), tr("Break-Through Depth"), ValueKind::Length,
                                 QString())
                          .withVisible(checked("tip_through"))
                          .withTooltip(tr("How much further below the bottom the full diameter goes")));
    def.inputs.append(checkInput(QStringLiteral("canned"), tr("Canned Cycle"))
                          .withTooltip(tr("Writes the controller's drilling cycle where its G-code has one")));
  }
  // The heights in the view: each a plane the size of the stock's box, moved
  // along the work's Z by its name beside it; a mill's only.
  for (InputDef& input : def.inputs) {
    for (std::size_t k = 0; k < std::size(kCamHeights); ++k) {
      if (input.id != QLatin1String(kCamHeights[k].key)) {
        continue;
      }
      const char* key = kCamHeights[k].key;
      input.withManipulators([autoCache, key](const CommandState& state, const CommandContext&) {
        std::vector<Manipulator> handles;
        if (setupOnLathe(state)) {
          return handles;
        }
        const std::optional<CamWork> work = camWorkIn(state);
        if (!work) {
          return handles;
        }
        Manipulator handle;
        handle.kind = Manipulator::Kind::Arrow;
        handle.byName = true;
        handle.origin = work->at(work->lo[0], work->lo[1], 0.0);
        std::tie(handle.minimum, handle.maximum) =
            camHeightRange(*autoCache, state, *work, QString::fromLatin1(key));
        handle.direction = gp_Dir(work->z[0], work->z[1], work->z[2]);
        handle.base = 0.0;
        if (state.text(QLatin1String(key)).trimmed().isEmpty()) {
          const std::optional<double> v = camHeightValue(*autoCache, state, key);
          if (!v) {
            return handles;
          }
          handle.autoValue = *v;
        }
        handles.push_back(handle);
        return handles;
      });
    }
  }
  // A height from the model: a Pick box beside each height's
  // field; ticked, the next click on a point, a level edge or a flat level
  // face in the view gives that height its work Z (from the work zero).
  {
    const auto pickKey = [](const char* key) { return QStringLiteral("pick_") + QString::fromLatin1(key); };
    const auto ticked = [pickKey](const CommandState& state) -> QString {
      for (const CamHeight& h : kCamHeights) {
        if (state.checked(pickKey(h.key))) {
          return QString::fromLatin1(h.key);
        }
      }
      return {};
    };
    int last = -1;
    for (int i = 0; i < def.inputs.size(); ++i) {
      for (const CamHeight& h : kCamHeights) {
        if (def.inputs[i].id != QLatin1String(h.key)) {
          continue;
        }
        const char* key = h.key;
        InputDef box = checkInput(pickKey(key), tr("Pick"))
                           .withBesidePrevious()
                           .withTextBeside()
                           .withTooltip(tr("Tick, then click a point, a level edge or a flat face in the view for this height"))
                           .withVisible([](const CommandState& state) { return !setupOnLathe(state); })
                           .withOnChange([pickKey, key](CommandState& state, const CommandContext&) {
                             // One at a time.
                             if (state.checked(pickKey(key))) {
                               for (const CamHeight& other : kCamHeights) {
                                 if (QLatin1String(other.key) != QLatin1String(key)) {
                                   state.setChecked(pickKey(other.key), false);
                                 }
                               }
                               state.setText(QStringLiteral("height_pick_why"), QString());
                             }
                           });
        // Shown with its height only.
        if (def.inputs[i].visible) {
          box.visible = [shown = def.inputs[i].visible](const CommandState& state) {
            return !setupOnLathe(state) && shown(state);
          };
        }
        def.inputs.insert(i + 1, box);
        last = i + 1;
        ++i;
        break;
      }
    }
    InputDef pick = selectionInput(QStringLiteral("height_pick"), tr("Height from Model"),
                                   SelectKind::Vertex | SelectKind::SketchPoint | SelectKind::Point |
                                       SelectKind::Edge | SelectKind::Face,
                                   0, 1)
                        .withActiveWhenShown()
                        .withTooltip(tr("A point, a level edge or a flat face: the ticked height takes its Z"))
                        .withVisible([ticked](const CommandState& state) {
                          return !setupOnLathe(state) && !ticked(state).isEmpty();
                        })
                        .withOnPick([ticked, pickKey](const SelectionItem& item, CommandState& state,
                                                      const CommandContext& context) {
                          const QString target = ticked(state);
                          if (target.isEmpty()) {
                            return;
                          }
                          QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_height_of")},
                                            {QStringLiteral("setup"), state.choice(QStringLiteral("setup")).toInt()},
                                            {QStringLiteral("at"), item.reference()}};
                          asked = withOccurrence(asked, item.occurrence);
                          try {
                            const double z =
                                context.query(asked).toObject().value(QStringLiteral("z")).toDouble();
                            // The text the model reads too: a value typed
                            // before must not stay behind it.
                            state.setText(target, cam::pickedHeightText(z, context.lengthUnit()));
                            state.setExpression(target, state.text(target));
                            state.setValue(target, z);
                            state.setText(QStringLiteral("height_pick_why"), QString());
                            state.setChecked(pickKey(target.toLatin1().constData()), false);
                            qInfo().noquote() << QStringLiteral("CAM height %1 from %2: %3 mm")
                                                     .arg(target, item.logDescription())
                                                     .arg(z);
                          } catch (const std::exception& e) {
                            state.setText(QStringLiteral("height_pick_why"), QString::fromUtf8(e.what()));
                            qWarning().noquote()
                                << QStringLiteral("CAM height from the model refused: %1")
                                       .arg(logname::text(QString::fromUtf8(e.what())));
                          }
                        });
    InputDef why = noteInput(
                       QStringLiteral("height_pick_note"),
                       [](const CommandState& state) {
                         // How to pick a height; why a pick was refused.
                         InputNote note;
                         const QString why = state.text(QStringLiteral("height_pick_why"));
                         note.text = !why.isEmpty() ? why
                                                    : tr("Tip: tick Pick beside a height, then click a point, a "
                                                         "level edge or a flat face in the model. Its Z from the "
                                                         "work zero goes in the field.");
                         return note;
                       },
                       nullptr)
                       .withVisible([](const CommandState& state) { return !setupOnLathe(state); });
    // Under the heights, where the ticked box is.
    const int at = last >= 0 ? last + 1 : def.inputs.size();
    def.inputs.insert(at, why);
    def.inputs.insert(at, pick);
    // The heights' refusals with their fixes as buttons (idea A1).
    InputDef heightFix =
        noteInput(
            QStringLiteral("height_fix"),
            [this, autoCache](const CommandState& state) {
              InputNote note;
              if (setupOnLathe(state)) {
                return note;
              }
              QStringList words;
              for (const CamHeightFix& fix : camHeightFixes(*autoCache, state, lengthUnit())) {
                words << fix.words;
                note.actions << fix.label;
              }
              // Said here only, not in the panel's message too.
              note.notice = words.join(QLatin1Char('\n'));
              note.noticeLevel = words.isEmpty() ? NoticeLevel::Information : NoticeLevel::Error;
              return note;
            },
            nullptr)
            .withNoteEdit([autoCache](int action, CommandState& state, const CommandContext& context) {
              const std::vector<CamHeightFix> fixes = camHeightFixes(*autoCache, state, context.lengthUnit());
              if (action < 0 || action >= static_cast<int>(fixes.size())) {
                return;
              }
              const CamHeightFix& fix = fixes[static_cast<std::size_t>(action)];
              state.setText(fix.key, fix.text);
              state.setExpression(fix.key, fix.text);
              state.setValue(fix.key, fix.text.isEmpty() ? std::nan("") : fix.value);
              qInfo().noquote() << QStringLiteral("CAM height fix: %1 = %2")
                                       .arg(fix.key, fix.text.isEmpty()
                                                         ? QStringLiteral("(auto)")
                                                         : cam::heightFieldText(fix.value, QStringLiteral("mm")));
            })
            .withNoteSayingMessage()
            .withVisible([](const CommandState& state) { return !setupOnLathe(state); });
    heightFix.autoFromModel = true; // drawn again with what the model says
    def.inputs.insert(at + 2, heightFix);
  }
  def.viewZones = [autoCache, holeCount, holes = drill || bore || thread, type](const CommandState& state, const CommandContext& context) {
    std::vector<ViewZone> zones;
    if (setupOnLathe(state)) {
      return zones;
    }
    const std::optional<CamWork> work =
        camWorkOf(setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()));
    if (!work) {
      return zones;
    }
    if (holes) {
      // The holes lit (A3): a disc at each hole's top that a
      // tool reaches from the setup's side, coloured by its group of alike
      // holes; strong for the holes this drilling drills, faint for the
      // others, so Same Diameter or a Diameter Range shows what it takes.
      camHoleCount(*holeCount, state, context, type);
      // The eight colours of the components' palette, so up to eight
      // groups each have their own.
      constexpr ColorRole kGroupRoles[] = {ColorRole::Component0, ColorRole::Component1, ColorRole::Component2,
                                           ColorRole::Component3, ColorRole::Component4, ColorRole::Component5,
                                           ColorRole::Component6, ColorRole::Component7};
      constexpr int kSides = 32;
      constexpr double kPi = 3.14159265358979323846;
      for (const cam::HoleMark& mark : cam::holeMarks(holeCount->answer)) {
        ViewZone disc;
        disc.role = kGroupRoles[static_cast<std::size_t>(mark.group) % std::size(kGroupRoles)];
        disc.filled = true;
        disc.fill = mark.drilled ? 0.55F : 0.10F;
        disc.points.reserve(kSides);
        for (int i = 0; i < kSides; ++i) {
          const double a = 2.0 * kPi * static_cast<double>(i) / kSides;
          disc.points.push_back(
              work->at(mark.x + mark.radius * std::cos(a), mark.y + mark.radius * std::sin(a), mark.z));
        }
        zones.push_back(std::move(disc));
      }
    }
    for (const CamHeight& height : kCamHeights) {
      const std::optional<double> z = camHeightValue(*autoCache, state, height.key);
      if (!z) {
        continue;
      }
      // Faint, and stronger while its field has the keyboard.
      zones.push_back(camHeightPlane(*work, *z, height.role,
                                     state.focusedValue() == QLatin1String(height.key) ? 0.30F : 0.07F,
                                     MainWindow::tr(height.label), context));
      zones.back().key = QString::fromLatin1(height.key);
    }
    // The setup's Clamp Height, when it has one.
    if (const std::optional<double> clamp = camHeightValue(*autoCache, state, "clamp_height")) {
      zones.push_back(
          camHeightPlane(*work, *clamp, ColorRole::WarningBorder, 0.07F, MainWindow::tr("Clamp Height"), context));
    }
    return zones;
  };

  // Copy Settings From (idea C10): another operation of the
  // setup's feeds and speeds, heights, spindle direction and coolant, as
  // its fields have them (an empty one stays Auto); no picks, tool or
  // depths.
  def.inputs.append(
      choiceInput(QStringLiteral("copy_from"), tr("Copy Settings From"), {}, QString())
          .withoutMakeDefault()
          .withChoices([](const CommandState& state) {
            Choices choices{qMakePair(QString(), QCoreApplication::translate("Choice", "Choose an operation"))};
            const QJsonObject setup = setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
            const int edited = idOf(state.object(QStringLiteral("edited")));
            for (const QJsonValue& value : setup.value(QStringLiteral("operations")).toArray()) {
              const QJsonObject op = value.toObject();
              if (idOf(op) != edited) {
                choices.append(qMakePair(QString::number(idOf(op)), str(op, "name")));
              }
            }
            return choices;
          })
          .withVisible([](const CommandState& state) { return !setupOnLathe(state); })
          .withTooltip(tr("Takes another operation's feeds and speeds, heights, spindle direction and coolant"))
          .withButtonEdit(tr("Copy"), tr("Copies the chosen operation's settings into this one"),
                          [this, drill, contour, pocket](CommandState& state, const CommandContext& context) {
                            const int from = state.choice(QStringLiteral("copy_from")).toInt();
                            const QJsonObject op = m_snapshot.camOperation(from);
                            if (op.isEmpty()) {
                              return;
                            }
                            const QJsonObject heights = op.value(QStringLiteral("heights")).toObject();
                            const QJsonObject cutting = op.value(QStringLiteral("cutting")).toObject();
                            // As the other's field has it: a number (its value
                            // set too, a hidden field is not evaluated), an
                            // expression, or empty (Auto).
                            const auto take = [&state, &context](const char* id, const QJsonValue& value,
                                                                 ValueKind kind) {
                              const QString key = QString::fromLatin1(id);
                              if (value.isDouble()) {
                                loadCamValue(state, key, value, kind, context);
                                state.setValue(key, value.toDouble());
                              } else if (value.isString()) {
                                loadCamValue(state, key, value, kind, context);
                              } else {
                                state.setText(key, QString());
                                state.setValue(key, std::nan(""));
                              }
                            };
                            take("clearance", heights.value(QStringLiteral("clearance")), ValueKind::Length);
                            take("retract", heights.value(QStringLiteral("retract")), ValueKind::Length);
                            take("feed_height", heights.value(QStringLiteral("feed")), ValueKind::Length);
                            take("spindle_rpm", cutting.value(QStringLiteral("spindle_rpm")), ValueKind::Unitless);
                            take("plunge_feed", cutting.value(QStringLiteral("plunge_feed")), ValueKind::Length);
                            take("ramp_feed", cutting.value(QStringLiteral("ramp_feed")), ValueKind::Length);
                            // Not into a drilling's Feed per Minute: it plays no
                            // part there and is hidden (S3b).
                            if (!drill || setupOnLathe(state)) {
                              take("feed", cutting.value(QStringLiteral("feed")), ValueKind::Length);
                            }
                            if (contour || pocket) {
                              take("slot_feedrate", op.value(QStringLiteral("slot_feedrate")), ValueKind::Length);
                              const QString reduction = str(op, "feed_reduction");
                              state.setChoice(QStringLiteral("feed_reduction"),
                                              reduction.isEmpty() ? QStringLiteral("slots_only") : reduction);
                            }
                            for (const char* key : {"spindle", "coolant"}) {
                              const QString chosen = str(op, key);
                              if (!chosen.isEmpty()) {
                                state.setChoice(QString::fromLatin1(key), chosen);
                              }
                            }
                            qInfo().noquote() << QStringLiteral("CAM settings copied from %1").arg(str(op, "name"));
                          }));
  // Generate in Background (idea C3): on for the slow kinds by default.
  def.inputs.append(checkInput(QStringLiteral("background"), tr("Generate in Background"), heavyOperation(type))
                        .withTooltip(tr("Finish leaves the toolpath for Generate to compute later instead of at "
                                        "once")));
  // Notes (B4): the machinist's own words, kept with the operation and
  // written as comments after its name in the program.
  def.inputs.append(textInput(QStringLiteral("notes"), tr("Notes"))
                        .withMultiLine()
                        .withTooltip(tr("Your notes: written in the program as comments after the operation's name")));

  // The panel in sections, in the order an operation is set up, the rarer
  // ones folded with a line of what they hold (operation panel order,
  // CamOperationSections). After every input is in.
  {
    // A value as its field shows it: typed, else its Auto value.
    const auto shown = [autoCache, type](const char* key, ValueKind kind, const CommandState& state,
                                         const CommandContext& context) {
      const QString typed = state.text(QLatin1String(key)).trimmed();
      if (!typed.isEmpty()) {
        return typed;
      }
      // A drilling's feed per rev is worked out in the panel (S3b).
      if (QLatin1String(key) == QLatin1String("feed_per_rev")) {
        const std::optional<double> perRev = camDrillFeedPerRev(*autoCache, state, context, type);
        return perRev ? cmd::lengthText(*perRev, context) : QString();
      }
      const QJsonObject values = camAutoValues(*autoCache, state, context, type);
      return camAutoText(values.value(QLatin1String(key)).toObject(), kind, context);
    };
    // A choice's value in words ("chip_break" → "Chip break").
    const auto words = [](const QString& value) {
      QString text = value;
      text.replace(QLatin1Char('_'), QLatin1Char(' '));
      if (!text.isEmpty()) {
        text[0] = text[0].toUpper();
      }
      return text;
    };
    const QString dot = QStringLiteral(" \u00b7 ");
    cam::arrangeOperationSections(
        def.inputs, drill,
        [shown, words, dot, drill, autoCache, type](cam::OpSection section, const CommandState& state, const CommandContext& context) {
          QStringList parts;
          switch (section) {
          case cam::OpSection::FeedsAndSpeeds: {
            const QString rpm = shown("spindle_rpm", ValueKind::Unitless, state, context);
            // The coolant leads (it sits first in the section).
            if (!state.choice(QStringLiteral("coolant")).isEmpty()) {
              parts << words(state.choice(QStringLiteral("coolant")));
            }
            if (drill && !setupOnLathe(state)) {
              // A drilling: its feed per rev and the plunge feed it makes.
              const QString plunge = shown("plunge_feed", ValueKind::Length, state, context);
              const QString perRev = shown("feed_per_rev", ValueKind::Length, state, context);
              if (!rpm.isEmpty()) {
                parts << tr("%1 rpm").arg(rpm);
              }
              if (!perRev.isEmpty()) {
                parts << tr("%1/rev (%2/min)").arg(perRev, plunge);
              } else if (!plunge.isEmpty()) {
                parts << tr("plunge %1/min").arg(plunge);
              }
              return parts.join(dot);
            }
            const QString feed = shown("feed", ValueKind::Length, state, context);
            const QString plunge = shown("plunge_feed", ValueKind::Length, state, context);
            if (!rpm.isEmpty()) {
              parts << tr("%1 rpm").arg(rpm);
            }
            if (!feed.isEmpty()) {
              parts << tr("%1/min").arg(feed);
            }
            if (!plunge.isEmpty()) {
              parts << tr("plunge %1/min").arg(plunge);
            }
            const bool fromTool = state.text(QStringLiteral("spindle_rpm")).trimmed().isEmpty() &&
                                  state.text(QStringLiteral("feed")).trimmed().isEmpty() &&
                                  state.text(QStringLiteral("plunge_feed")).trimmed().isEmpty();
            if (parts.isEmpty()) {
              return QString();
            }
            if (!fromTool) {
              return parts.join(dot);
            }
            // Worked out for the setup's stock and machine (mitcad#8008).
            const QJsonObject values = camAutoValues(*autoCache, state, context, type);
            const auto calculated = [&values](const char* key) {
              return str(values.value(QLatin1String(key)).toObject(), "source") == QStringLiteral("calculator");
            };
            return parts.join(dot) + (calculated("spindle_rpm") || calculated("feed") || calculated("plunge_feed")
                                          ? tr(" (calculated)")
                                          : tr(" (from the tool)"));
          }
          case cam::OpSection::VCarve: {
            // A V-Carve's Flat Depth and its Clearance Tools (mitcad#5844).
            if (type == QStringLiteral("inlay")) {
              parts << (state.choice(QStringLiteral("inlay_half")) == QStringLiteral("piece")
                            ? QCoreApplication::translate("Choice", "Piece")
                            : QCoreApplication::translate("Choice", "Pocket"));
              const QString deep = state.text(QStringLiteral("inlay_pocket_depth")).trimmed();
              if (!deep.isEmpty()) {
                parts << tr("Pocket Depth %1").arg(deep);
              }
            }
            const QString flat = state.text(QStringLiteral("vcarve_flat_depth")).trimmed();
            if (!flat.isEmpty()) {
              parts << tr("Flat Depth %1").arg(flat);
            }
            const auto ticked = tickedClearanceTools(state).size();
            if (ticked > 0) {
              parts << tr("%n clearance tool(s)", nullptr, static_cast<int>(ticked));
            }
            return parts.join(dot);
          }
          case cam::OpSection::Tabs: {
            if (!state.checked(QStringLiteral("tabs"))) {
              return tr("Off");
            }
            // Its shape too when not flat (mitcad#6197).
            const QString shape = state.choice(QStringLiteral("tab_shape")) == QStringLiteral("triangular")
                                      ? dot + QCoreApplication::translate("Choice", "Triangular")
                                      : QString();
            if (state.choice(QStringLiteral("tab_layout")) == QStringLiteral("positions")) {
              return tr("%n placed tab(s)", nullptr,
                        static_cast<int>(state.items(QStringLiteral("tab_positions")).size())) +
                     dot +
                     QStringLiteral("%1 \u00d7 %2")
                         .arg(state.text(QStringLiteral("tab_width")), state.text(QStringLiteral("tab_height"))) +
                     shape;
            }
            if (state.choice(QStringLiteral("tab_layout")) == QStringLiteral("spacing")) {
              return tr("Tabs every %1 %2 %3 \u00d7 %4")
                         .arg(state.text(QStringLiteral("tab_spacing")), dot.trimmed(),
                              state.text(QStringLiteral("tab_width")), state.text(QStringLiteral("tab_height"))) +
                     shape;
            }
            return tr("%1 tabs %2 %3 \u00d7 %4")
                       .arg(state.text(QStringLiteral("tab_count")), dot.trimmed(),
                            state.text(QStringLiteral("tab_width")), state.text(QStringLiteral("tab_height"))) +
                   shape;
          }
          case cam::OpSection::Entry: {
            const QString entry = state.checked(QStringLiteral("contour_ramp"))
                                      ? tr("Ramp")
                                      : words(state.choice(QStringLiteral("entry")));
            if (!entry.isEmpty()) {
              parts << entry;
            }
            if (state.checked(QStringLiteral("lead"))) {
              parts << tr("%1 lead").arg(words(state.choice(QStringLiteral("lead_kind"))));
            }
            return parts.join(dot);
          }
          case cam::OpSection::Heights:
            for (const auto& [key, label] : {std::pair{"clearance", tr("Clearance")}, std::pair{"retract", tr("Retract")},
                                             std::pair{"feed_height", tr("Feed")}}) {
              // A drilling has no Feed Height (its retract is the cycle's R).
              const QString value =
                  drill && QLatin1String(key) == QLatin1String("feed_height") ? QString()
                                                                               : shown(key, ValueKind::Length, state, context);
              if (!value.isEmpty()) {
                parts << QStringLiteral("%1 %2").arg(label, value);
              }
            }
            return parts.join(dot);
          case cam::OpSection::Linking: {
            const QString transition = words(state.choice(QStringLiteral("transition_type")));
            if (!transition.isEmpty()) {
              parts << transition;
            }
            const QString lift = shown("lift_height", ValueKind::Length, state, context);
            if (!lift.isEmpty()) {
              parts << tr("lift %1").arg(lift);
            }
            return parts.join(dot);
          }
          case cam::OpSection::SpindleAndCoolant:
            return state.choice(QStringLiteral("spindle")).toUpper();
          case cam::OpSection::More: {
            if (state.checked(QStringLiteral("background"))) {
              parts << tr("Background on");
            }
            const QString notes = state.text(QStringLiteral("notes")).simplified();
            if (!notes.isEmpty()) {
              parts << tr("Notes: %1").arg(notes.size() > 30 ? notes.left(30) + QStringLiteral("\u2026") : notes);
            }
            return parts.join(dot);
          }
          default:
            return QString();
          }
        });
    // The same sections on tabs, and what matters most of them all under
    // every tab: the tool, how it cuts, what it leaves and how deep.
    cam::tabOperationPanel(def);
    std::vector<InputDef> asked; // with the rules of when they show
    for (const char* key : {"optimal_load", "stepover", "cusp", "step_down", "stock_to_leave", "top", "bottom"}) {
      const auto input = std::find_if(def.inputs.begin(), def.inputs.end(),
                                      [key](const InputDef& each) { return each.id == QLatin1String(key); });
      if (input != def.inputs.end()) {
        asked.push_back(*input);
      }
    }
    def.tabStrip = [shown, asked, type](const CommandState& state, const CommandContext& context) {
      const auto value = [&](const char* key) {
        const bool there = std::any_of(asked.begin(), asked.end(), [&](const InputDef& input) {
          return input.id == QLatin1String(key) && (!input.visible || input.visible(state));
        });
        return there ? shown(key, ValueKind::Length, state, context) : QString();
      };
      QStringList strip;
      const QString tool = state.choice(QStringLiteral("tool"));
      for (const auto& [number, label] : operationToolChoices(state, type)) {
        if (number == tool && !tool.isEmpty()) {
          strip << label;
        }
      }
      for (const auto& [key, words] : {std::pair{"optimal_load", tr("Load %1")}, std::pair{"stepover", tr("Stepover %1")},
                                       std::pair{"cusp", tr("Cusp %1")}, std::pair{"step_down", tr("Step %1")},
                                       std::pair{"stock_to_leave", tr("Leave %1")}}) {
        if (const QString set = value(key); !set.isEmpty()) {
          strip << words.arg(set);
        }
      }
      QString top = value("top");
      const QString bottom = value("bottom");
      if (!top.isEmpty() && !bottom.isEmpty()) {
        // The unit once: "Z 0 to -29 mm".
        if (const qsizetype unit = bottom.lastIndexOf(QLatin1Char(' ')); unit > 0 && top.endsWith(bottom.mid(unit))) {
          top.chop(bottom.size() - unit);
        }
        strip << tr("Z %1 to %2").arg(top, bottom);
      }
      return strip;
    };
  }

  def.init = [this, type, autoCache, arrowCache](CommandState& state, const CommandContext& context) {
    *autoCache = CamAutoValues();
    *arrowCache = CamContourArrows();
    state.setObject(QStringLiteral("cam"), camPanelData());
    rememberFlippedFor(state); // the picks made before the command
    const int setup = m_camNextOp ? m_camNextOp->setup : camDefaultSetup();
    state.setChoice(QStringLiteral("setup"), QString::number(setup));
    state.setChoice(QStringLiteral("tool"),
                    defaultTool(camData(state), setup, type, cutterSide(state, type)));
    // New Operation After (idea C9): the operation's tool where this kind
    // takes it, and its picks where they are the same kind of thing (a
    // drilling's points, else outlines, edges and faces).
    if (m_camNextOp) {
      const QString tool = QString::number(m_camNextOp->tool);
      const Choices tools = operationToolChoices(state, type);
      if (std::any_of(tools.begin(), tools.end(), [&tool](const auto& c) { return c.first == tool; })) {
        state.setChoice(QStringLiteral("tool"), tool);
      }
      if (takesHoles(type) == takesHoles(m_camNextOp->type)) {
        Selection items = camItems(m_camNextOp->inputs, context);
        // A Drill's points have no size to bore, a Drill takes no sketch
        // curve (mitcad#6014).
        if (type != m_camNextOp->type && takesHoles(type)) {
          const bool boring = type != QStringLiteral("drill");
          items.erase(std::remove_if(items.begin(), items.end(),
                                     [boring](const SelectionItem& item) {
                                       const bool curve = item.kind == SelectKind::SketchCurve;
                                       const bool wall = item.kind == SelectKind::Face || item.kind == SelectKind::Edge;
                                       return boring ? !curve && !wall : curve;
                                     }),
                      items.end());
        }
        state.setItems(QStringLiteral("geometry"), items);
        // The same picks, the same depths: its Top and Bottom.
        for (const char* key : {"top", "bottom"}) {
          const QJsonValue value = m_camNextOp->depths.value(QLatin1String(key));
          if (!value.isNull() && !value.isUndefined()) {
            loadCamValue(state, QString::fromLatin1(key), value, ValueKind::Length, context);
          }
        }
      }
      qInfo().noquote() << QStringLiteral("CAM new operation %1 after operation %2: tool %3, %4 picks")
                               .arg(type)
                               .arg(m_camNextOp->operation)
                               .arg(state.choice(QStringLiteral("tool")))
                               .arg(state.items(QStringLiteral("geometry")).size());
    }
    state.setText(QStringLiteral("tool_kept"), state.choice(QStringLiteral("tool")));
    // A new V-Carve without Clearance Tools ticked; a new V-Carve Clearance
    // for the setup's last V-Carve (mitcad#5844).
    if (type == QStringLiteral("trace")) {
      sketch::forgetFolderFonts();
    }
    if (type == QStringLiteral("thread_mill")) {
      cam::prepareThreadRows(state, context);
    }
    if (type == QStringLiteral("v_carve") || type == QStringLiteral("inlay")) {
      // The font folders' files as they are now.
      sketch::forgetFolderFonts();
      loadClearanceTicks(state);
    } else if (type == QStringLiteral("v_carve_clearance")) {
      recheckVCarveOf(state);
    }
    // A new drilling's tool follows its holes while it is the tool put in
    // (HR1): another chosen, it stays.
    state.setText(QStringLiteral("tool_auto"), type == QStringLiteral("drill") && !m_camNextOp
                                                   ? state.choice(QStringLiteral("tool"))
                                                   : QString());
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
  def.load = [this, autoCache, arrowCache, type](const QJsonObject& op, CommandState& state,
                                                 const CommandContext& context) {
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
    state.setText(QStringLiteral("notes"), str(op, "notes"));
    // Facing options (idea I2).
    {
      const QJsonObject kind = op.value(QStringLiteral("kind")).toObject();
      const QString rows = str(kind, "rows");
      state.setChoice(QStringLiteral("facing_rows"), rows.isEmpty() ? QStringLiteral("along_x") : rows);
      state.setChecked(QStringLiteral("one_way"), kind.value(QStringLiteral("one_way")).toBool());
    }
    state.setChecked(QStringLiteral("background"), op.value(QStringLiteral("background")).isBool()
                                                       ? op.value(QStringLiteral("background")).toBool()
                                                       : heavyOperation(str(op.value(QStringLiteral("kind")).toObject(),
                                                                            "type")));
    state.setItems(QStringLiteral("geometry"), camItems(op.value(QStringLiteral("inputs")).toArray(), context));
    // A V-Carve's typed text in its own fields (mitcad#5836), its font
    // among the font folders' files as they are now.
    if (type == QStringLiteral("v_carve") || type == QStringLiteral("inlay") || type == QStringLiteral("trace")) {
      sketch::forgetFolderFonts();
    }
    loadTypedText(state, textPrefix(type), op.value(QStringLiteral("inputs")).toArray(), context);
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
    state.setChecked(QStringLiteral("fine_steps"), kind.value(QStringLiteral("fine_steps")).toBool());
    state.setChecked(QStringLiteral("deep_first"), kind.value(QStringLiteral("deep_first")).toBool() ||
                                                       kind.value(QStringLiteral("fine_steps")).toBool());
    state.setChecked(QStringLiteral("wide_where_shallow"),
                     kind.value(QStringLiteral("wide_where_shallow")).toBool());
    loadCamValue(state, QStringLiteral("fine_step_down"), kind.value(QStringLiteral("fine_step_down")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("angle"), kind.value(QStringLiteral("angle")), ValueKind::Angle, context);
    loadCamValue(state, QStringLiteral("slope"), kind.value(QStringLiteral("slope")), ValueKind::Angle, context);
    // Waterline Finishing's Ramp (mitcad#6016).
    const QJsonObject descent = kind.value(QStringLiteral("ramp")).toObject();
    state.setChoice(QStringLiteral("descent"),
                    descent.isEmpty() ? QStringLiteral("constant_z") : QStringLiteral("ramp"));
    if (!descent.isEmpty()) {
      loadCamValue(state, QStringLiteral("descent_angle"), descent.value(QStringLiteral("angle")), ValueKind::Angle,
                   context);
      loadCamValue(state, QStringLiteral("descent_stepdown"), descent.value(QStringLiteral("max_stepdown")),
                   ValueKind::Length, context);
      loadCamValue(state, QStringLiteral("descent_feed"), descent.value(QStringLiteral("feed")), ValueKind::Length,
                   context);
    }
    // Round Finishing (mitcad#6017).
    if (str(kind, "type") == QStringLiteral("round_finish")) {
      const QString pattern = str(kind, "pattern");
      state.setChoice(QStringLiteral("round_pattern"), pattern.isEmpty() ? QStringLiteral("spiral") : pattern);
      state.setChoice(QStringLiteral("round_order"), kind.value(QStringLiteral("outside_in")).toBool()
                                                         ? QStringLiteral("outside_in")
                                                         : QStringLiteral("inside_out"));
      const QJsonObject center = kind.value(QStringLiteral("center")).toObject();
      state.setItems(QStringLiteral("round_center"),
                     center.isEmpty() ? Selection() : camItems(QJsonArray{center}, context));
      loadCamValue(state, QStringLiteral("stepover_radius"), kind.value(QStringLiteral("stepover_radius")),
                   ValueKind::Length, context);
    }
    // Slope Finishing.
    loadCamValue(state, QStringLiteral("cusp"), kind.value(QStringLiteral("cusp")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("overlap"), kind.value(QStringLiteral("overlap")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("slope_from"), kind.value(QStringLiteral("slope_from")), ValueKind::Angle,
                 context);
    loadCamValue(state, QStringLiteral("slope_to"), kind.value(QStringLiteral("slope_to")), ValueKind::Angle, context);
    state.setChecked(QStringLiteral("slope_exclude_flats"), kind.value(QStringLiteral("exclude_flats")).toBool());
    state.setChecked(QStringLiteral("slope_contact_only"), kind.value(QStringLiteral("contact_only")).toBool());
    const auto loadChoice = [&](const char* id, const char* key, const char* usual) {
      const QString chosen = str(kind, key);
      state.setChoice(QLatin1String(id), chosen.isEmpty() ? QString::fromLatin1(usual) : chosen);
    };
    loadChoice("slope_areas", "areas", "both");
    loadChoice("slope_shallow", "shallow", "scallop");
    loadChoice("slope_order", "order", "top_first");
    state.setChecked(QStringLiteral("slope_by_depth"), kind.value(QStringLiteral("by_depth")).toBool());
    state.setChecked(QStringLiteral("slope_spiral_steep"), kind.value(QStringLiteral("spiral_steep")).toBool(true));
    state.setChecked(QStringLiteral("slope_spiral_shallow"), kind.value(QStringLiteral("spiral_shallow")).toBool());
    loadCamValue(state, QStringLiteral("avoid_clearance"), kind.value(QStringLiteral("avoid_clearance")),
                 ValueKind::Length, context);
    QJsonArray avoided;
    for (const QJsonValue& input : op.value(QStringLiteral("inputs")).toArray()) {
      QJsonObject face = input.toObject();
      if (str(face, "kind") == QStringLiteral("avoid")) {
        face.insert(QStringLiteral("kind"), QStringLiteral("face"));
        avoided.append(face);
      }
    }
    state.setItems(QStringLiteral("avoid_faces"), camItems(avoided, context));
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
    // A Contour's Width and Height of Cut (calculator).
    for (const char* id : {"width_of_cut", "height_of_cut"}) {
      const QJsonObject size = kind.value(QLatin1String(id)).toObject();
      const QString key = QLatin1String(id);
      if (size.contains(QStringLiteral("percent"))) {
        state.setChoice(key, QStringLiteral("percent"));
        loadCamValue(state, key + QStringLiteral("_percent"), size.value(QStringLiteral("percent")),
                     ValueKind::Unitless, context);
      } else if (size.contains(QStringLiteral("length"))) {
        state.setChoice(key, QStringLiteral("length"));
        loadCamValue(state, key + QStringLiteral("_length"), size.value(QStringLiteral("length")), ValueKind::Length,
                     context);
      }
    }
    // A 2D Chamfer's values.
    loadCamValue(state, QStringLiteral("chamfer_width"), kind.value(QStringLiteral("width")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("chamfer_tip_offset"), kind.value(QStringLiteral("tip_offset")),
                 ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("chamfer_clearance"), kind.value(QStringLiteral("clearance")),
                 ValueKind::Length, context);
    // A V-Carve's values (mitcad#5828).
    if (str(kind, "type") == QStringLiteral("v_carve")) {
      for (const auto& [id, key, kindOfValue] :
           {std::tuple{"vcarve_start_depth", "start_depth", ValueKind::Length},
            std::tuple{"vcarve_flat_depth", "flat_depth", ValueKind::Length},
            std::tuple{"vcarve_sharp_corner_angle", "sharp_corner_angle", ValueKind::Angle},
            std::tuple{"vcarve_tolerance", "tolerance", ValueKind::Length},
            std::tuple{"vcarve_flat_stepover", "flat_stepover", ValueKind::Length}}) {
        loadCamValue(state, QLatin1String(id), kind.value(QLatin1String(key)), kindOfValue, context);
      }
      state.setChecked(QStringLiteral("vcarve_preserve_order"), kind.value(QStringLiteral("preserve_order")).toBool());
      state.setChecked(QStringLiteral("vcarve_corner_sharpen"), kind.value(QStringLiteral("corner_sharpen")).toBool());
      // Its Clearance Tools: the tools of its V-Carve Clearances
      // (mitcad#5844).
      loadClearanceTicks(state);
    }
    // An Inlay's values (mitcad#8015), those it shares with a V-Carve in
    // that one's rows.
    if (str(kind, "type") == QStringLiteral("inlay")) {
      state.setChoice(QStringLiteral("inlay_half"), str(kind, "half") == QStringLiteral("piece")
                                                        ? QStringLiteral("piece")
                                                        : QStringLiteral("pocket"));
      state.setChoice(QStringLiteral("inlay_walls"), str(kind, "walls") == QStringLiteral("straight")
                                                         ? QStringLiteral("straight")
                                                         : QStringLiteral("sloping"));
      for (const auto& [id, key, kindOfValue] :
           {std::tuple{"inlay_pocket_depth", "pocket_depth", ValueKind::Length},
            std::tuple{"inlay_bottom_gap", "bottom_gap", ValueKind::Length},
            std::tuple{"inlay_surface_gap", "surface_gap", ValueKind::Length},
            std::tuple{"inlay_border_width", "border_width", ValueKind::Length},
            std::tuple{"inlay_side_clearance", "side_clearance", ValueKind::Length},
            std::tuple{"vcarve_sharp_corner_angle", "sharp_corner_angle", ValueKind::Angle},
            std::tuple{"vcarve_tolerance", "tolerance", ValueKind::Length},
            std::tuple{"vcarve_flat_stepover", "flat_stepover", ValueKind::Length}}) {
        loadCamValue(state, QLatin1String(id), kind.value(QLatin1String(key)), kindOfValue, context);
      }
      state.setChecked(QStringLiteral("vcarve_preserve_order"), kind.value(QStringLiteral("preserve_order")).toBool());
      loadClearanceTicks(state);
    }
    // Thread Milling's rows (cam/CamThreadMillPanel).
    if (str(kind, "type") == QStringLiteral("thread_mill")) {
      cam::loadThread(state, kind, [&state, &context](const char* id, const QJsonValue& value) {
        loadCamValue(state, QLatin1String(id), value, ValueKind::Length, context);
      });
    }
    // A Deburr's rows (cam/CamDeburrPanel).
    if (str(kind, "type") == QStringLiteral("deburr")) {
      cam::loadDeburr(state, kind, [&state, &context](const char* id, const QJsonValue& value, ValueKind valueKind) {
        loadCamValue(state, QLatin1String(id), value, valueKind, context);
      });
    }
    // A Texture's rows (cam/CamTexturePanel).
    if (str(kind, "type") == QStringLiteral("texture")) {
      cam::loadTexture(state, kind, [&state, &context](const char* id, const QJsonValue& value, ValueKind valueKind) {
        loadCamValue(state, QLatin1String(id), value, valueKind, context);
      });
    }
    // A Trace's rows (cam/CamTracePanel).
    if (str(kind, "type") == QStringLiteral("trace")) {
      cam::loadTrace(state, kind, [&state, &context](const char* id, const QJsonValue& value) {
        loadCamValue(state, QLatin1String(id), value, ValueKind::Length, context);
      });
    }
    // A V-Carve Clearance's V-Carve (mitcad#5844).
    if (str(kind, "type") == QStringLiteral("v_carve_clearance")) {
      const int carve = kind.value(QStringLiteral("v_carve")).toInt();
      state.setChoice(QStringLiteral("vcarve_of"), carve > 0 ? QString::number(carve) : QString());
    }
    // A Helical Bore's values (mitcad#6014).
    loadCamValue(state, QStringLiteral("bore_pitch"), kind.value(QStringLiteral("pitch")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("bore_angle"), kind.value(QStringLiteral("angle")), ValueKind::Angle, context);
    {
      const QJsonObject finish = kind.value(QStringLiteral("finish")).toObject();
      state.setChecked(QStringLiteral("bore_finish"), kind.contains(QStringLiteral("finish")));
      loadCamValue(state, QStringLiteral("bore_finish_stock"), finish.value(QStringLiteral("stock")), ValueKind::Length,
                   context);
      loadCamValue(state, QStringLiteral("bore_finish_feed"), finish.value(QStringLiteral("feed")), ValueKind::Length,
                   context);
    }
    // Cycle Type (H2a): the saved one, else what Peck / Chip Break mean.
    {
      QString cycle = str(kind, "cycle");
      if (cycle.isEmpty()) {
        cycle = !kind.value(QStringLiteral("peck")).toBool()        ? QStringLiteral("drill")
                : kind.value(QStringLiteral("chip_break")).toBool() ? QStringLiteral("chip_break")
                                                                    : QStringLiteral("peck");
      }
      state.setChoice(QStringLiteral("drill_cycle"), cycle);
      const QString holeOrder = str(kind, "order");
      state.setChoice(QStringLiteral("hole_order"), holeOrder.isEmpty() ? QStringLiteral("nearest") : holeOrder);
      state.setChecked(QStringLiteral("oversize_ok"), kind.value(QStringLiteral("oversize_ok")).toBool());
      // Rigid Tapping (H2b): none saved, rigid.
      state.setChecked(QStringLiteral("rigid_tapping"), kind.value(QStringLiteral("rigid_tapping")).toBool(true));
      state.setChecked(QStringLiteral("already_drilled"), kind.value(QStringLiteral("already_drilled")).toBool());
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
    // Adaptive Clearing's, ticked when it has one.
    const bool ownRest = str(kind, "type") == QStringLiteral("rest");
    state.setChecked(QStringLiteral("rest_machining"), kind.contains(QStringLiteral("rest")));
    if (ownRest || kind.contains(QStringLiteral("rest"))) {
      const QJsonObject source = kind.value(ownRest ? QStringLiteral("source") : QStringLiteral("rest")).toObject();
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
    loadCamValue(state, QStringLiteral("ramp_feed"), cutting.value(QStringLiteral("ramp_feed")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("stepover"), op.value(QStringLiteral("stepover")), ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("stock_to_leave"), op.value(QStringLiteral("stock_to_leave")), ValueKind::Length,
                 context);
    loadCamValue(state, QStringLiteral("axial_stock_to_leave"), op.value(QStringLiteral("axial_stock_to_leave")),
                 ValueKind::Length, context);
    loadCamValue(state, QStringLiteral("stock_offset"), op.value(QStringLiteral("stock_offset")), ValueKind::Length,
                 context);
    const QString containment = str(op, "tool_containment");
    state.setChoice(QStringLiteral("tool_containment"),
                    containment.isEmpty() ? QStringLiteral("center") : containment);
    loadCamValue(state, QStringLiteral("boundary_offset"), op.value(QStringLiteral("boundary_offset")),
                 ValueKind::Length, context);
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
      // By its spacing when it has one (GitHub #1770), at its positions
      // (mitcad#6197), else by its count.
      const QJsonValue spacing = tabs.value(QStringLiteral("spacing"));
      const bool bySpacing = !spacing.isUndefined() && !spacing.isNull();
      const QJsonValue positions = tabs.value(QStringLiteral("positions"));
      state.setChoice(QStringLiteral("tab_layout"), bySpacing            ? QStringLiteral("spacing")
                                                    : positions.isArray() ? QStringLiteral("positions")
                                                                          : QStringLiteral("count"));
      state.setChoice(QStringLiteral("tab_shape"),
                      str(tabs, "shape") == QStringLiteral("triangular") ? QStringLiteral("triangular")
                                                                         : QStringLiteral("flat"));
      if (positions.isArray()) {
        state.setItems(QStringLiteral("tab_positions"),
                       cam::tabPositionItems(positions.toArray(), [&context](const QJsonArray& references) {
                         return camItems(references, context);
                       }));
      } else if (bySpacing) {
        loadCamValue(state, QStringLiteral("tab_spacing"), spacing, ValueKind::Length, context);
      } else {
        loadCamValue(state, QStringLiteral("tab_count"), tabs.value(QStringLiteral("count")), ValueKind::Unitless,
                     context);
      }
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
    state.setItems(QStringLiteral("predrill_positions"),
                   camItems(op.value(QStringLiteral("predrill_positions")).toArray(), context));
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
    loadCamValue(state, QStringLiteral("slot_feedrate"), op.value(QStringLiteral("slot_feedrate")), ValueKind::Length, context);
    {
      const QString reduction = str(op, "feed_reduction");
      state.setChoice(QStringLiteral("feed_reduction"), reduction.isEmpty() ? QStringLiteral("slots_only") : reduction);
    }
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
  // Heights out of order make no operation: said with the field, before the
  // engine refuses the toolpath.
  const auto wrongHeight = [autoCache, type](const CommandState& state,
                                             const CommandContext& context) -> std::optional<CamHeightFix> {
    if (setupOnLathe(state)) {
      return std::nullopt;
    }
    camAutoValues(*autoCache, state, context, type);
    const std::vector<CamHeightFix> fixes = camHeightFixes(*autoCache, state, context.lengthUnit());
    return fixes.empty() ? std::nullopt : std::optional<CamHeightFix>(fixes.front());
  };
  def.build = [type, wrongHeight](const CommandState& state, const CommandContext& context) -> Built {
    if (setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt()).isEmpty()) {
      return Built::failure(MainWindow::tr("Add a setup first: New Setup."), QStringLiteral("setup"));
    }
    if (const std::optional<CamHeightFix> fix = wrongHeight(state, context)) {
      return Built::failure(fix->words, fix->key);
    }
    QString why;
    QString input;
    const QJsonObject fields = operationFields(state, type, &why, &input);
    if (!why.isEmpty()) {
      return Built::failure(why, input);
    }
    return Built::of(fields);
  };
  if (roughing) {
    // Adaptive Clearing's settings are shown with its tick, the Stepover of
    // the offset loops without it.
    static const QSet<QString> adaptiveOnly{
        QStringLiteral("stock_contours"),     QStringLiteral("stock_offset"),      QStringLiteral("fine_steps"),
        QStringLiteral("fine_step_down"),     QStringLiteral("optimal_load"),      QStringLiteral("max_engagement"),
        QStringLiteral("min_cutting_radius"), QStringLiteral("transition_type"),   QStringLiteral("no_engagement_feed"),
        QStringLiteral("lift_height"),        QStringLiteral("min_ramp_diameter"), QStringLiteral("max_ramp_stepdown"),
        QStringLiteral("ramp_clearance"),     QStringLiteral("rest_machining"),    QStringLiteral("rest_source"),
        QStringLiteral("rest_operation"),     QStringLiteral("wide_where_shallow")};
    for (InputDef& input : def.inputs) {
      const bool with = adaptiveOnly.contains(input.id);
      if (!with && input.id != QStringLiteral("stepover")) {
        continue;
      }
      input.visible = [with, shown = input.visible](const CommandState& state) {
        return state.checked(QStringLiteral("adaptive")) == with && (!shown || shown(state));
      };
    }
  }
  // Finish saves, computes the operation's toolpath at once (with the
  // earlier ones it may follow) and closes, unless it is left to compute
  // later: Generate in Background (idea C3).
  def.okLabel = tr("Finish");
  def.accept = [this, type, wrongHeight](const CommandState& state, const CommandContext& context) {
    if (const std::optional<CamHeightFix> fix = wrongHeight(state, context)) {
      showHint(fix->words);
      return false;
    }
    return acceptCamOperation(state, type);
  };
  def.ended = [this](bool) {
    m_camEditedOperation = 0;
    m_camNextOp.reset();
    drawCamScene();
  };
  return def;
}

// 3D Adaptive Clearing: 3D Roughing's panel with Adaptive Clearing, Stock
// Contours and Fine Stepdown ticked. The operation is a 3D Roughing, opened
// again with that panel.
namespace {

// What a new 3D Adaptive Clearing starts with, from its tool: the values that
// give even, steady cuts on most parts, shown in the panel to be changed. One
// typed over stays when another tool is chosen; an operation opened again
// keeps its own.
void startAdaptive3d(CommandState& state, const CommandContext& context) {
  const QJsonObject tool = cam::toolOf(toolsOf(camData(state), state.choice(QStringLiteral("setup")).toInt()),
                                       state.choice(QStringLiteral("tool")).toInt());
  const double diameter = tool.value(QStringLiteral("diameter")).toDouble();
  if (!(diameter > 0.0)) {
    return;
  }
  const std::pair<const char*, double> values[] = {
      {"optimal_load", 0.4 * diameter},   {"min_cutting_radius", 0.1 * diameter}, {"helix_diameter", 0.95 * diameter},
      // (Not half the width of a small tool.)
      {"stock_to_leave", std::min(0.5, 0.1 * diameter)}, {"lift_height", 0.3},
  };
  QJsonObject put = state.object(QStringLiteral("started_with"));
  for (const auto& [key, value] : values) {
    const QString id = QString::fromLatin1(key);
    const QString now = state.text(id);
    if (now.isEmpty() ? !put.contains(id) : now == put.value(id).toString()) {
      loadCamValue(state, id, value, ValueKind::Length, context);
      put.insert(id, state.text(id));
    }
  }
  state.setObject(QStringLiteral("started_with"), put);
}

} // namespace

CommandDef MainWindow::camAdaptive3dCommand() {
  CommandDef def = camOperationCommand(QStringLiteral("roughing_3d"));
  def.id = commandOf(QStringLiteral("adaptive_3d"));
  def.name = tr("3D Adaptive Clearing");
  def.shortLabel = QCoreApplication::translate("RibbonLabel", "3D Adaptive");
  def.icon = QStringLiteral("cnc-adaptive-3d");
  def.tooltip = tr("Adds clearing round the bodies at an even load: deep first, then up the slopes");
  def.keywords << QStringLiteral("adaptive");
  for (InputDef& input : def.inputs) {
    if (input.id == QStringLiteral("adaptive") || input.id == QStringLiteral("stock_contours") ||
        input.id == QStringLiteral("fine_steps") || input.id == QStringLiteral("deep_first") ||
        input.id == QStringLiteral("wide_where_shallow")) {
      input.defaultChecked = true;
    }
    // Another tool: the values put in for the one before follow it.
    if (input.id == QStringLiteral("tool")) {
      input.withOnChange([before = input.onChange](CommandState& state, const CommandContext& context) {
        if (before) {
          before(state, context);
        }
        startAdaptive3d(state, context);
      });
    }
    // One of the two is set, never both: a Maximum Engagement typed takes the
    // place of the load the panel put in, and stays when the tool changes.
    if (input.id == QStringLiteral("max_engagement")) {
      input.withOnChange([before = input.onChange](CommandState& state, const CommandContext& context) {
        if (before) {
          before(state, context);
        }
        const QString load = QStringLiteral("optimal_load");
        const QString put = state.object(QStringLiteral("started_with")).value(load).toString();
        if (!state.text(QStringLiteral("max_engagement")).trimmed().isEmpty() && !put.isEmpty() &&
            state.text(load) == put) {
          state.setText(load, QString());
        }
      });
    }
  }
  def.init = [before = def.init](CommandState& state, const CommandContext& context) {
    before(state, context);
    state.setChoice(QStringLiteral("entry"), QStringLiteral("helix"));
    state.setText(QStringLiteral("helix_angle"), QStringLiteral("2 deg"));
    startAdaptive3d(state, context);
  };
  return def;
}

void MainWindow::newCamOperationAfter(int operation, const QString& type) {
  if (m_mode != Mode::Idle) {
    return;
  }
  QJsonObject setup;
  const QJsonObject op = m_snapshot.camOperation(operation, &setup);
  const CommandDef* def = m_registry->find(commandOf(type));
  if (op.isEmpty() || def == nullptr) {
    return;
  }
  int index = 0;
  const QJsonArray operations = setup.value(QStringLiteral("operations")).toArray();
  for (int i = 0; i < operations.size(); ++i) {
    if (idOf(operations.at(i).toObject()) == operation) {
      index = i;
    }
  }
  m_camNextOp = CamNextOperation{operation,
                                 idOf(setup),
                                 index + 1,
                                 op.value(QStringLiteral("tool")).toInt(),
                                 str(op.value(QStringLiteral("kind")).toObject(), "type"),
                                 op.value(QStringLiteral("inputs")).toArray(),
                                 op.value(QStringLiteral("depths")).toObject()};
  m_camCurrentSetup = idOf(setup);
  startFeatureCommand(*def, QString(), QJsonObject());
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
  // A V-Carve's Clearance Tools (mitcad#5844): its V-Carve Clearances
  // added, kept or deleted with it, in the same undo step.
  // So are an Inlay's (mitcad#8015).
  const bool vcarve = type == QStringLiteral("v_carve") || type == QStringLiteral("inlay");
  const bool vclear = type == QStringLiteral("v_carve_clearance");
  const int depth = undoDepth();
  // What Finish computes with the operation: a V-Carve's clearances before
  // it; a clearance's later ones and its V-Carve, which follow it.
  const auto computedWith = [this, setup, vcarve, vclear, &fields](int id) {
    QList<int> also;
    const int carve = vcarve ? id
                      : vclear ? fields.value(QStringLiteral("kind")).toObject().value(QStringLiteral("v_carve")).toInt()
                               : 0;
    if (carve == 0) {
      return also;
    }
    bool after = vcarve;
    for (const QJsonValue& value : m_snapshot.camSetup(setup).value(QStringLiteral("operations")).toArray()) {
      const QJsonObject op = value.toObject();
      if (idOf(op) == id) {
        after = true;
      } else if (after && (cam::clearsFor(op, carve) || idOf(op) == carve) &&
                 !op.value(QStringLiteral("suppressed")).toBool()) {
        also << idOf(op);
      }
    }
    return also;
  };
  if (!edited.isEmpty()) {
    // Its changes, and into another setup (last there) when one was chosen,
    // in the same command: the panel's tool is that setup's machine's, which
    // the machine of the setup it leaves may not have (mitcad#6642).
    const int id = idOf(edited);
    QJsonObject edit{{QStringLiteral("cmd"), QStringLiteral("cam_operation_edit")},
                     {QStringLiteral("operation"), id},
                     {QStringLiteral("changes"), fields}};
    if (setup != edited.value(QStringLiteral("setup_id")).toInt()) {
      edit.insert(QStringLiteral("setup"), setup);
    }
    if (!runModelCommand(edit)) {
      qInfo().noquote() << QStringLiteral("CAM operation refused: %1").arg(logname::text(m_lastError));
      return false;
    }
    if (vcarve && !syncVCarveClearances(state, setup, id, depth, tr("Edit CAM Operation"))) {
      return false;
    }
    m_camCurrentSetup = setup;
    qInfo().noquote() << QStringLiteral("CAM operation edited: %1 in %2")
                             .arg(str(m_snapshot.camOperation(id), "name"), str(m_snapshot.camSetup(setup), "name"));
    generateAfterPanel(state, setup, id, computedWith(id));
    return true;
  }
  QJsonObject result;
  QJsonObject add{{QStringLiteral("cmd"), QStringLiteral("cam_operation_add")},
                  {QStringLiteral("setup"), setup},
                  {QStringLiteral("operation"), fields}};
  // New Operation After (idea C9): right after its operation.
  if (m_camNextOp && m_camNextOp->setup == setup) {
    add.insert(QStringLiteral("index"), m_camNextOp->index);
  } else if (vclear) {
    // A V-Carve Clearance before its V-Carve, largest first (mitcad#5844).
    const QJsonArray tools = toolsOf(camData(state), setup);
    const int index = cam::clearanceIndex(
        m_snapshot.camSetup(setup).value(QStringLiteral("operations")).toArray(),
        fields.value(QStringLiteral("kind")).toObject().value(QStringLiteral("v_carve")).toInt(),
        cam::toolOf(tools, fields.value(QStringLiteral("tool")).toInt()).value(QStringLiteral("diameter")).toDouble(),
        tools);
    if (index >= 0) {
      add.insert(QStringLiteral("index"), index);
    }
  }
  if (!runModelCommand(add, &result)) {
    qInfo().noquote() << QStringLiteral("CAM operation refused: %1").arg(logname::text(m_lastError));
    return false;
  }
  const int id = result.value(QStringLiteral("operation")).toInt();
  if (vcarve && !syncVCarveClearances(state, setup, id, depth, tr("Add CAM Operation"))) {
    return false;
  }
  m_camCurrentSetup = setup;
  qInfo().noquote() << QStringLiteral("CAM operation added: %1 to %2")
                           .arg(str(m_snapshot.camOperation(id), "name"), str(m_snapshot.camSetup(setup), "name"));
  generateAfterPanel(state, setup, id, computedWith(id));
  return true;
}

bool MainWindow::syncVCarveClearances(const CommandState& state, int setup, int carve, int depth,
                                      const QString& label) {
  const cam::ClearancePlan plan = cam::clearancePlan(m_snapshot.camSetups, setup, carve, tickedClearanceTools(state),
                                                     toolsOf(camData(state), setup));
  const auto words = [](const QStringList& list) {
    return list.isEmpty() ? QStringLiteral("none") : list.join(QStringLiteral(", "));
  };
  qInfo().noquote() << QStringLiteral("CAM V-Carve clearances of %1: added %2; kept %3; deleted %4")
                           .arg(str(m_snapshot.camOperation(carve), "name"), words(plan.added), words(plan.kept),
                                words(plan.deleted));
  if (plan.commands.isEmpty()) {
    return true;
  }
  if (!runModelCommands(plan.commands, label)) {
    // The V-Carve's own add or edit goes too: the design as it was.
    takeBack(undoSteps(depth));
    refreshScene();
    qInfo().noquote() << QStringLiteral("CAM operation refused: %1").arg(logname::text(m_lastError));
    return false;
  }
  undoSteps(depth).merge(label);
  return true;
}

void MainWindow::generateAfterPanel(const CommandState& state, int setup, int operation, const QList<int>& also) {
  // Finish (idea C3): once the panel has closed, the operation's toolpath
  // computed with the earlier ones it may follow, unless it is left to
  // compute later (Generate in Background); a lathe setup generated whole.
  if (state.checked(QStringLiteral("background"))) {
    return;
  }
  const bool lathe = setupOnLathe(state);
  afterEventWhenReadable(*this, this, [this, setup, operation, also, lathe] {
    if (m_mode != Mode::Idle) {
      return;
    }
    qInfo().noquote() << QStringLiteral("CAM panel Generate: operation %1").arg(operation);
    QList<int> operations{operation};
    operations << also;
    generateCam(setup, lathe ? QList<int>{} : operations);
  });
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
  } else if (action == QStringLiteral("setup_sheet")) {
    saveCamSetupSheet(setup);
  } else if (action == QStringLiteral("sanity_check")) {
    checkCamSetup(setup);
  } else if (action == QStringLiteral("make_hole_operations")) {
    makeHoleOperations(setup);
  } else if (action == QStringLiteral("update_tools")) {
    // Tool Library… on the setup's machine, its Update from Crib… asked.
    openCamToolLibrary(str(m_snapshot.camSetup(setup), "machine"), true);
  } else if (action == QStringLiteral("insert_fixture")) {
    openCamFixtureLibrary(setup);
  } else if (action == QStringLiteral("edit_nest") || action == QStringLiteral("nest_again")) {
    nestPartsOf(setup, action == QStringLiteral("nest_again"));
  }
}

// Make Hole Operations… (HR2): the dialog's plan added in
// one undo step (the tools not in the machine, a Spot, a Drill a group,
// in tool order: Sort by Tool needs toolpaths, a made tool has none),
// then generated.
void MainWindow::makeHoleOperations(int setup, std::optional<double> min, std::optional<double> max) {
  if (!designOpen() || windowReadOnly()) {
    return;
  }
  const QString machineId = str(m_snapshot.camSetup(setup), "machine");
  QJsonArray tools;
  for (const QJsonValue& m : m_snapshot.camMachines) {
    if (str(m.toObject(), "id") == machineId) {
      tools = m.toObject().value(QStringLiteral("tools")).toObject().value(QStringLiteral("tools")).toArray();
    }
  }
  CamHolePlanDialog::Host host;
  host.query = [this](const QJsonObject& asked) { return query(asked).toObject(); };
  host.lengthUnit = lengthUnit();
  CamHolePlanDialog dialog(std::move(host), setup, min, max, tools, this);
  qInfo().noquote() << QStringLiteral("CAM Make Hole Operations opened: setup %1").arg(setup);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("CAM Make Hole Operations cancelled");
    return;
  }
  const QJsonObject plan = dialog.plan();
  const QJsonArray operations = plan.value(QStringLiteral("operations")).toArray();
  if (operations.isEmpty()) {
    showStatus(tr("Make Hole Operations: no holes ticked, nothing made."), NoticeLevel::Information);
    return;
  }
  QJsonArray commands;
  int made = 0;
  for (const QJsonValue& value : plan.value(QStringLiteral("tools")).toArray()) {
    const QJsonObject add = value.toObject();
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_tool_put")},
                                {QStringLiteral("machine"), add.value(QStringLiteral("machine"))},
                                {QStringLiteral("tool"), add.value(QStringLiteral("tool"))}});
    made += str(add, "from") == QStringLiteral("made") ? 1 : 0;
  }
  for (const QJsonValue& op : operations) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("cam_operation_add")},
                                {QStringLiteral("setup"), setup},
                                {QStringLiteral("operation"), op}});
  }
  if (!runModelCommands(commands, tr("Make Hole Operations"))) {
    showStatus(tr("Make Hole Operations: %1").arg(modelMessage(userText(m_lastError))), NoticeLevel::Warning);
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM Make Hole Operations made %1 operations, %2 tools")
                           .arg(operations.size())
                           .arg(plan.value(QStringLiteral("tools")).toArray().size());
  readCribChanges(true);
  refreshScene();
  QString words = tr("Made %n hole operation(s), in tool order.", nullptr, static_cast<int>(operations.size()));
  const int added = static_cast<int>(plan.value(QStringLiteral("tools")).toArray().size());
  if (added > 0) {
    words += QLatin1Char(' ') + tr("%n tool(s) put in the machine", nullptr, added);
    words += made > 0 ? tr(", %n made to the holes (speeds from the calculator when the setup has a material): check them before posting.", nullptr, made)
                      : QStringLiteral(".");
  }
  showStatus(words, made > 0 ? NoticeLevel::Warning : NoticeLevel::Success);
  generateCam(setup);
}

namespace {

// Whether a setup sheet may be written to `path`: a file that is there
// already is replaced only when the user says so.
bool mayReplaceSheet(QWidget* parent, const QString& path) {
  if (!QFileInfo::exists(path)) {
    return true;
  }
  const bool yes = sheetQuestion(parent, MainWindow::tr("Setup Sheet"),
                                 MainWindow::tr("There is a setup sheet named %1 already. Replace it?")
                                     .arg(QFileInfo(path).fileName()),
                                 QMessageBox::Yes | QMessageBox::No, QMessageBox::No) == QMessageBox::Yes;
  qInfo().noquote() << QStringLiteral("CAM setup sheet there already: %1")
                           .arg(yes ? QStringLiteral("replaced") : QStringLiteral("kept"));
  return yes;
}

} // namespace

// The sheet of `setup` (cam_setup_sheet; 0: every setup, the whole job,
// SS5) as its page, its words in MitCad's language (SS0) and its setups'
// pictures put in (SS4); `current`: the setup whose program was just
// posted, marked (0: none); `version`: the design's version, named on
// every page (mitcad#7224). Empty, with `why`, when the model makes none;
// `warning`: why pictures were left out, when some were.
QString MainWindow::camSheetHtml(int setup, int current, const QJsonObject& version, QString* title, QString& why,
                                 QString& warning) {
  const QString design = m_filePath.isEmpty() ? QString() : QFileInfo(m_filePath).completeBaseName();
  QJsonObject sheet;
  try {
    // The sheet's words in MitCad's language (setup sheets SS0).
    const QJsonObject labels = camPageLabels();
    QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_setup_sheet")},
                      {QStringLiteral("design"), design},
                      {QStringLiteral("version"), version},
                      {QStringLiteral("labels"), labels},
                      {QStringLiteral("pictures"), true}};
    if (setup > 0) {
      asked.insert(QStringLiteral("setup"), setup);
    } else {
      asked.insert(QStringLiteral("all"), true);
    }
    if (current > 0) {
      asked.insert(QStringLiteral("current"), current);
    }
    sheet = query(asked).toObject();
  } catch (const std::exception& e) {
    why = modelMessage(userText(QString::fromUtf8(e.what())));
    qInfo().noquote() << QStringLiteral("CAM setup sheet not made: %1").arg(logname::text(why));
    return QString();
  }
  if (title != nullptr) {
    *title = str(sheet, "title");
  }
  QString html = str(sheet, "html");
  QList<int> setups;
  for (const QJsonValue& id : sheet.value(QStringLiteral("setups")).toArray()) {
    setups.append(id.toInt());
  }
  if (html.contains(QStringLiteral("data-mitcad-picture="))) {
    fillCamSheetPictures(setups, html, warning);
    if (!warning.isEmpty()) {
      qInfo().noquote() << QStringLiteral("CAM setup sheet pictures left out: %1").arg(logname::text(warning));
    }
  }
  return html;
}

// Setup Sheet… (A9) and Setup Sheet (All Setups)… (SS5, `setup` 0): the
// sheet for the operator saved as an HTML page beside the programs and
// opened in the browser to print.
void MainWindow::saveCamSetupSheet(int setup) {
  if (!designOpen()) {
    return;
  }
  QString title;
  QString why;
  QString noPictures;
  const QString html = camSheetHtml(setup, 0, savedVersion(), &title, why, noPictures);
  if (html.isEmpty()) {
    showStatus(tr("No setup sheet: %1").arg(why), NoticeLevel::Warning);
    return;
  }
  QString base = title;
  for (const QChar bad : QStringLiteral("/\\:*?\"<>|")) {
    base.replace(bad, QLatin1Char('_'));
  }
  const QString suggested =
      QDir(dialogFolder(DialogGroup::Export)).filePath(base + tr(" - setup sheet") + QStringLiteral(".html"));
  QString path = dialogSaveFileName(this, tr("Save Setup Sheet"), suggested, tr("Web page (*.html)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  if (QFileInfo(path).suffix().isEmpty()) {
    path += QStringLiteral(".html");
    // The Save dialog asked about the name without it.
    if (!mayReplaceSheet(this, path)) {
      return;
    }
  }
  QSaveFile file(path);
  if (!file.open(QIODevice::WriteOnly) || file.write(html.toUtf8()) < 0 || !file.commit()) {
    sheetCritical(this, tr("Setup Sheet"),
                  tr("Could not write %1:\n%2").arg(QDir::toNativeSeparators(path), file.errorString()));
    return;
  }
  qInfo().noquote() << QStringLiteral("CAM setup sheet written: %1").arg(path);
  openExternalUrl(QUrl::fromLocalFile(path));
  if (!noPictures.isEmpty()) {
    showStatus(tr("Wrote the setup sheet to %1 without the setup's pictures: %2")
                   .arg(QDir::toNativeSeparators(path), noPictures),
               NoticeLevel::Warning);
    return;
  }
  showStatus(tr("Wrote the setup sheet to %1; it opens in your browser to print.").arg(QDir::toNativeSeparators(path)),
             NoticeLevel::Success);
}

// The setup sheet's pictures (setup sheets SS4, cam/CamSheetPictures.hpp):
// for each setup the view shows only its stock before any cut
// (see-through), its fixtures and its work zero, the bodies as they are
// shown, and renders it offscreen from the front right above and from the
// top, fitted to the stock and the fixtures, without toolpaths; then the
// view's CAM drawing is as before. A setup whose pictures cannot be made
// has its places taken out, and `why` says so. None while Simulate is open
// (its cut stock is in the view).
void MainWindow::fillCamSheetPictures(const QList<int>& setups, QString& html, QString& why) {
  const auto leaveOut = [&](int id, const QString& reason) {
    html = cam::dropSheetPictures(html, id);
    if (why.isEmpty()) {
      why = reason;
    }
  };
  if (m_viewer == nullptr || (m_camPlayer != nullptr && m_camPlayer->isVisible())) {
    for (const int id : setups) {
      leaveOut(id, m_viewer == nullptr ? tr("the 3D view is not available") : tr("close Simulate to have them"));
    }
    return;
  }
  const double aspect = double(cam::kSheetPictureWidth) / double(cam::kSheetPictureHeight);
  const QSize size(cam::kSheetPictureWidth, cam::kSheetPictureHeight);
  QElapsedTimer timer;
  timer.start();
  int filled = 0;
  for (const int setupId : setups) {
    if (!html.contains(QStringLiteral("<!--mitcad pictures %1-->").arg(setupId))) {
      continue; // a lathe setup's sheet has no places
    }
    QJsonObject setup = m_snapshot.camSetup(setupId);
    const QJsonObject work = setup.value(QStringLiteral("work")).toObject();
    const cam::WorkFrame frame = cam::WorkFrame::of(work);
    // Only this setup, shown whatever its eye.
    setup.insert(QStringLiteral("visible"), true);
    const cam::UncutStock stock =
        setup.isEmpty() || !frame.valid ? cam::UncutStock{} : cam::uncutStockOfSetups(QJsonArray{setup});
    if (stock.empty()) {
      leaveOut(setupId, tr("%1 has no stock to show").arg(str(setup, "name")));
      continue;
    }
    cam::TableSolid fixtures;
    try {
      fixtures = cam::fixturesSolid(
          query({{QStringLiteral("query"), QStringLiteral("cam_fixtures")}, {QStringLiteral("setup"), setupId}})
              .toObject());
    } catch (const std::exception& e) {
      qWarning().noquote() << QStringLiteral("CAM setup sheet pictures: no fixtures: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
    }
    std::vector<cam::WorkZero> zeros;
    if (const std::optional<cam::WorkZero> zero = cam::workZeroOf(work, setupId)) {
      zeros.push_back(*zero);
    }
    // What the pictures fit: the stock and the fixtures.
    Bnd_Box box;
    const std::array<const std::vector<float>*, 2> fitted{&stock.surface.points, &fixtures.part.points};
    for (const std::vector<float>* points : fitted) {
      for (std::size_t k = 0; k + 2 < points->size(); k += 3) {
        box.Add(gp_Pnt((*points)[k], (*points)[k + 1], (*points)[k + 2]));
      }
    }
    const auto cameraFor = [&](bool top) {
      const cam::SheetView view = cam::sheetView(frame, top);
      occ::handle<Graphic3d_Camera> camera = new Graphic3d_Camera(m_viewer->viewCamera());
      camera->SetProjectionType(Graphic3d_Camera::Projection_Orthographic);
      camera->SetAspect(aspect);
      double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
      box.Get(x0, y0, z0, x1, y1, z1);
      const gp_Pnt center((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
      const gp_Dir direction(view.direction[0], view.direction[1], view.direction[2]);
      camera->SetCenter(center);
      camera->SetEye(center.Translated(-gp_Vec(direction) * (box.CornerMin().Distance(box.CornerMax()) + 100.0)));
      camera->SetUp(gp_Dir(view.up[0], view.up[1], view.up[2]));
      camera->FitMinMax(box, 1e-7, false);
      // A margin round the stock and the work zero's arrows.
      camera->SetScale(camera->Scale() * 1.15);
      return camera;
    };
    m_viewer->setCamUncutStock(stock);
    m_viewer->setCamFixtures(fixtures, false);
    m_viewer->setCamWorkZeros(zeros);
    const QImage iso = m_viewer->camSetupPicture(cameraFor(false), size);
    const QImage top = m_viewer->camSetupPicture(cameraFor(true), size);
    if (iso.isNull() || top.isNull()) {
      leaveOut(setupId, tr("the 3D view could not render them"));
      continue;
    }
    for (const auto& [key, image] : {std::pair{QStringLiteral("iso"), &iso}, std::pair{QStringLiteral("top"), &top}}) {
      QByteArray png;
      QBuffer buffer(&png);
      buffer.open(QIODevice::WriteOnly);
      image->save(&buffer, "PNG");
      int put = 0;
      html = cam::putSheetPicture(html, QStringLiteral("%1-%2").arg(key).arg(setupId), png, &put);
      filled += put;
    }
  }
  // The view's CAM drawing as before.
  m_viewer->setCamFixtures(cam::TableSolid{}, false);
  m_viewer->setCamUncutStock(camStockHidden() ? cam::UncutStock{} : cam::uncutStockOfSetups(m_snapshot.camSetups));
  showCamWorkZeros();
  qInfo().noquote() << QStringLiteral("CAM setup sheet pictures: %1 x %2, %3 placed, %4 ms")
                           .arg(size.width())
                           .arg(size.height())
                           .arg(filled)
                           .arg(timer.elapsed());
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
        qDebug().noquote() << QStringLiteral("CAM crib changes of %1 not read: %2")
                                  .arg(id, logname::text(QString::fromUtf8(e.what())));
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

void MainWindow::generateCamOperations(int setup, const QList<int>& operations) {
  // A lathe setup is generated whole.
  const QJsonObject panelData = camPanelData();
  const bool lathe = machineOf(panelData, str(setupOf(panelData, setup), "machine"))
                         .value(QStringLiteral("machine"))
                         .toObject()
                         .contains(QStringLiteral("lathe"));
  generateCam(setup, lathe ? QList<int>{} : operations);
}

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

ViewWait::RowOf MainWindow::camRowOf(int setup) const {
  const QPointer<BrowserPanel> browser(m_controller->browser());
  const QString setupUid = setup > 0 ? QString::number(setup) : QString();
  return [browser, setupUid](const JobProgress& progress) {
    if (!browser) {
      return QRect();
    }
    const auto ours = [&setupUid](const QString& uid) { return setupUid.isEmpty() || uid == setupUid; };
    const QString name =
        QString::fromUtf8(progress.feature.data(), static_cast<qsizetype>(progress.feature.size()));
    const QRect row = name.isEmpty() ? QRect() : browser->rowOnScreen([&](const BrowserNode& node) {
      return node.type == BrowserNode::Type::CamOperation && node.name == name && ours(node.camSetup);
    });
    return !row.isEmpty() ? row : browser->rowOnScreen([&](const BrowserNode& node) {
      return node.type == BrowserNode::Type::CamSetup && ours(node.uid);
    });
  };
}

void MainWindow::generateCam(int setup, const QList<int>& operations) {
  if (m_snapshot.camSetups.isEmpty()) {
    showHint(tr("Add a setup first: New Setup."));
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_generate")}};
  if (setup > 0) {
    command.insert(QStringLiteral("setup"), setup);
  }
  if (!operations.isEmpty()) {
    QJsonArray ids;
    for (const int id : operations) {
      ids.append(id);
    }
    command.insert(QStringLiteral("operations"), ids);
  }
  // The toolpaths it makes drawn and kept (S4b): the only place the view's
  // toolpaths are computed (the model keeps what Generate computed, so
  // drawing reads them without computing again). The refresh after the
  // command draws them; when it changed nothing (all up to date, an opened
  // file) they are drawn here.
  m_camComputeSetup = setup > 0 ? setup : 0;
  const int drawnBefore = m_camComputeDraws;
  QJsonObject result;
  const bool ran = [&] {
    // The view stays free meanwhile.
    const QScopedValueRollback<ViewWait::RowOf> beside(m_viewWaitRow, camRowOf(setup));
    const bool done = runModelCommand(command, &result);
    if (done && m_camComputeDraws == drawnBefore) {
      updateCamToolpaths();
    }
    return done;
  }();
  m_camComputeSetup = -1;
  if (!ran) {
    qInfo().noquote() << QStringLiteral("CAM generate refused: %1").arg(logname::text(m_lastError));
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
  // The same for the notes about a place (mitcad#6644: where a predrilled
  // tool goes straight down, what is left for a smaller tool).
  QJsonArray notePlaces;
  QString firstFinding;
  bool firstFindingAlone = false;
  bool firstFindingStock = false;
  // A setup with a failed operation whose checks ran on the operations
  // that computed (`checks_partial`, mitcad#5405): its findings are not
  // the whole program's.
  bool checksMissedFailed = false;
  QStringList bottomDetails;
  bool usedLegacyBottom = false;
  QStringList drillWarnings;
  for (const QJsonValue& value : result.value(QStringLiteral("setups")).toArray()) {
    const QJsonObject generated = value.toObject();
    const QString setupName = str(generated, "name");
    skippedSpatialChecks |= generated.value(QStringLiteral("spatial_checks_skipped")).toBool();
    const bool setupFailed = generated.contains(QStringLiteral("error"));
    const int failedBefore = failedOperations;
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
        // outline, LK5a), in words; the coordinates of a note about a
        // place in the log only.
        for (const QJsonValue& told : op.value(QStringLiteral("notes")).toArray()) {
          const QString note = told.toString();
          qInfo().noquote() << QStringLiteral("CAM note %1: %2").arg(str(op, "name"), logname::text(agentText(note)));
          const QString shown =
              QStringLiteral("%1: %2").arg(str(op, "name"), cam::camMessage(userText(note), lengthUnit()));
          const QJsonArray places = userPlaces(note);
          for (const QJsonValue& place : places) {
            notePlaces.append(place);
          }
          // Two places with the same words are said once, both painted.
          if (places.isEmpty() || !bottomDetails.contains(shown)) {
            bottomDetails << shown;
          }
        }
        parts << QStringLiteral("%1 up_to_date, %2 moves, %3 mm, %4 min")
                     .arg(str(op, "name"))
                     .arg(op.value(QStringLiteral("moves")).toInt())
                     .arg(cam::shortNumber(op.value(QStringLiteral("cut_length")).toDouble()),
                          cam::shortNumber(op.value(QStringLiteral("duration")).toDouble()));
      } else if (state == QStringLiteral("failed")) {
        // (The log has a refusal as agents read it: in mm, with its place.)
        parts << QStringLiteral("%1 failed: %2").arg(str(op, "name"), logname::text(agentText(str(op, "error"))));
        if (!setupFailed) {
          ++failedOperations;
          if (firstFailure.isEmpty()) {
            firstFailure = QStringLiteral("%1: %2").arg(str(op, "name"),
                                                        cam::camMessage(userText(str(op, "error")), lengthUnit()));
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
    if (failedOperations > failedBefore && generated.value(QStringLiteral("checks_partial")).toBool()) {
      checksMissedFailed = true;
      qInfo().noquote() << QStringLiteral("CAM generate %1: checks partial").arg(setupName);
    }
    if (setupFailed) {
      ++failedSetups;
      qInfo().noquote() << QStringLiteral("CAM generate %1 failed: %2")
                               .arg(setupName, logname::text(agentText(str(generated, "error"))));
      if (firstSetupFailure.isEmpty()) {
        firstSetupFailure =
            QStringLiteral("%1: %2").arg(setupName, cam::camMessage(userText(str(generated, "error")), lengthUnit()));
        if (failurePlaces.isEmpty()) {
          failurePlaces = userPlaces(str(generated, "error"));
        }
      }
    }
    // The machine check's findings: what the machine cannot do, in words
    // (their places go to the log only).
    for (const QJsonValue& finding : generated.value(QStringLiteral("findings")).toArray()) {
      const QString message = str(finding.toObject(), "message");
      qInfo().noquote() << QStringLiteral("CAM finding %1: %2").arg(setupName, logname::text(agentText(message)));
      const QString kind = str(finding.toObject(), "kind");
      // A finishing of what was not roughed may break its tool on the first
      // pass: said before any other finding, of an earlier setup too.
      const bool stock = kind == QStringLiteral("stock");
      if (firstFinding.isEmpty() || (stock && !firstFindingStock)) {
        firstFinding = cam::camMessage(userText(message), lengthUnit());
        firstFindingStock = stock;
        // The run-alone check (LK0), the fixtures' (FX2), a tapping
        // without its hole and a finishing of what was not roughed are not
        // the machine's.
        firstFindingAlone = kind == QStringLiteral("alone") || kind == QStringLiteral("fixture") ||
                            kind == QStringLiteral("hole") || stock;
      }
    }
    // Drills larger than their holes (mitcad#7220): generated as they are,
    // said here as after Post Process; the Browser marks them too.
    for (const QJsonValue& told : generated.value(QStringLiteral("warnings")).toArray()) {
      const QString warning = told.toString();
      qInfo().noquote() << QStringLiteral("CAM generate warning %1: %2")
                               .arg(setupName, logname::text(agentText(warning)));
      drillWarnings << cam::camMessage(userText(warning), lengthUnit());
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
    // What the checks found on the operations that computed, and that they
    // did not see the failed ones (mitcad#5405): no finding is no clean
    // bill until they compute too.
    if (!firstFinding.isEmpty()) {
      message += QLatin1Char(' ') + (firstFindingAlone ? tr("A safety check found a problem. %1").arg(firstFinding)
                                                       : tr("The machine check found a problem. %1").arg(firstFinding));
    }
    if (checksMissedFailed) {
      message += QLatin1Char(' ') + tr("The safety checks did not cover the failed operations: generate again "
                                       "once they are fixed.");
    }
  } else if (!firstFinding.isEmpty()) {
    message = firstFindingAlone ? tr("A safety check found a problem. %1").arg(firstFinding)
                                : tr("The machine check found a problem. %1").arg(firstFinding);
  } else {
    message = tr("Generated %n toolpath(s).", nullptr, done);
  }
  if (!drillWarnings.isEmpty()) {
    message += QLatin1Char(' ') + drillWarnings.join(QLatin1Char(' '));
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
  if (!notePlaces.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM generate note places: %1").arg(placesText(notePlaces));
  }
  QJsonArray places = failed ? failurePlaces : QJsonArray();
  for (const QJsonValue& place : std::as_const(notePlaces)) {
    places.append(place);
  }
  showPlacedStatus(message,
                   failed || !firstFinding.isEmpty() || usedLegacyBottom || !drillWarnings.isEmpty()
                       ? NoticeLevel::Warning
                       : NoticeLevel::Information,
                   places);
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
  followCamPlayerUnit();
}

void MainWindow::updateCamToolpaths() {
  m_camSceneDrawn.reset();
  m_camLines.clear();
  m_camProfileLines.clear();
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
      // up-to-date operations' lines, kept by the fingerprint just
      // recorded. Only the moves of those not kept are read, and of those
      // the tool now comes to from elsewhere (mitcad#6622).
      QList<cam::GeneratedOperation> upToDate;
      QHash<int, QString> names;
      for (const QJsonValue& entry : setupOperations) {
        const QJsonObject op = entry.toObject();
        if (str(op, "state") == QStringLiteral("up_to_date")) {
          upToDate.append(cam::GeneratedOperation{idOf(op), str(op, "generated")});
          names.insert(idOf(op), str(op, "name"));
        }
      }
      if (!upToDate.isEmpty()) {
        try {
          const QList<int> read = cam::keepToolpaths(
              upToDate, cam::WorkFrame::of(setup.value(QStringLiteral("work")).toObject()),
              [this, id](const QJsonArray& ids) {
                return query({{QStringLiteral("query"), QStringLiteral("cam_toolpaths")},
                              {QStringLiteral("setup"), id},
                              {QStringLiteral("operations"), ids}})
                    .toObject();
              },
              m_camKeptLines);
          QStringList readNames;
          for (const int operation : read) {
            readNames << names.value(operation);
          }
          qInfo().noquote() << QStringLiteral("CAM moves read of %1: %2")
                                   .arg(str(setup, "name"), readNames.isEmpty() ? QStringLiteral("none")
                                                                                : readNames.join(QStringLiteral(", ")));
        } catch (const std::exception& e) {
          qWarning().noquote() << QStringLiteral("CAM toolpaths of %1 not read: %2")
                                      .arg(str(setup, "name"), logname::text(QString::fromUtf8(e.what())));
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
                                    .arg(str(profile, "name"), logname::text(QString::fromUtf8(e.what())));
      }
    }
    // Its operations' toolpaths as the last Generate made them (S4b:
    // toolpaths come only from Generate, not from OK or opening
    // a file): the lines kept by the fingerprint Generate recorded. Up to
    // date drawn as it is, out of date (or failed since) muted: its old
    // toolpath, not the one its inputs would make now. None kept (a file
    // just opened): not drawn until Generate.
    QStringList links;
    for (const QJsonValue& entry : setupOperations) {
      const QJsonObject op = entry.toObject();
      const QString state = str(op, "state");
      const QString generated = str(op, "generated");
      // Suppressed, never generated, or its eye off (S4b): not drawn.
      if (state == QStringLiteral("suppressed") || generated.isEmpty() ||
          !op.value(QStringLiteral("visible")).toBool(true)) {
        continue;
      }
      const cam::KeptToolpath* const kept = cam::keptToolpath(m_camKeptLines, idOf(op), generated);
      if (kept == nullptr) {
        // Generated before (an opened file, an undo past what is kept):
        // drawn once Generate runs.
        undrawn << str(op, "name");
        continue;
      }
      CamLines lines;
      lines.setup = id;
      lines.operation = idOf(op);
      lines.stale = state != QStringLiteral("up_to_date");
      lines.lines = kept->lines;
      ++operations;
      moves += lines.lines.moves;
      qDebug().noquote() << QStringLiteral("CAM toolpath %1%2")
                                .arg(cam::pathLinesLog(str(op, "name"), lines.lines),
                                     lines.stale ? QStringLiteral(" (out of date: as last generated)") : QString());
      links << cam::toolpathLinkLog(str(op, "name"), *kept);
      m_camLines.push_back(std::move(lines));
    }
    // Where each toolpath drawn starts and ends: the rapids between them.
    if (!links.isEmpty()) {
      qDebug().noquote() << QStringLiteral("CAM toolpath links of %1: %2")
                                .arg(str(setup, "name"), links.join(QStringLiteral("; ")));
    }
  }
  qInfo().noquote() << QStringLiteral("CAM toolpaths drawn: %1 operation(s), %2 moves").arg(operations).arg(moves);
  // Their patterns' copies (PT2).
  const int copiesDrawn = placeCamCopies();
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
      qWarning().noquote() << QStringLiteral("CAM setup work zero not read: %1")
                                  .arg(logname::text(QString::fromUtf8(e.what())));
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
  // Color by Feed (mitcad#8014): the cuts of what Simulate plays by their
  // feeds, their rapids as always.
  const QSet<int> colored = camColoredByFeed();
  std::vector<const cam::PathLines*> byFeed;
  for (const CamLines& entry : m_camLines) {
    const bool current = entry.operation > 0 &&
                         (entry.operation == m_camCurrentOperation || entry.operation == m_camEditedOperation);
    if (!entry.stale && colored.contains(entry.operation)) {
      append(group(current ? Look::CurrentRapid : Look::Rapid), entry.lines.rapids);
      byFeed.push_back(&entry.lines);
    } else if (current) {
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
  std::vector<double> rates;
  for (const cam::PathLines* lines : byFeed) {
    cam::addRates(*lines, rates);
  }
  const cam::FeedScale scale = cam::FeedScale::of(std::move(rates));
  for (cam::ToolpathScene::Group& cuts : cam::groupsByFeed(byFeed, scale)) {
    scene.groups.push_back(std::move(cuts));
  }
  showCamFeedScale(scale);
  addCamSceneTool(scene);
  m_viewer->setCamToolpaths(scene);
  m_camSceneDrawn = std::pair{m_camCurrentOperation, m_camEditedOperation};
}

QSet<int> MainWindow::camColoredByFeed() const {
  QSet<int> operations;
  if (m_camPlayerStock) {
    if (m_camPlayer != nullptr && !m_camPlayerStock->turning && m_camPlayer->display().colorByFeed) {
      for (const cam::TimedOperation& op : m_camPlayer->timeline().operations) {
        operations.insert(op.id);
      }
    }
  } else if (m_camTool && m_camSimulate != nullptr && m_camSimulate->colorsByFeed()) {
    // A turning operation's feeds are per revolution.
    for (const CamPlaybackOperation& op : m_camPlaybackOperations) {
      if (!op.turning) {
        operations.insert(op.id);
      }
    }
  }
  return operations;
}

void MainWindow::showCamFeedScale(const cam::FeedScale& scale) {
  // As the feed's readout has it.
  const bool playing = m_camPlayerStock.has_value();
  const QString unit =
      playing ? cam::programLengthUnit(
                    str(m_snapshot.camSetup(m_camPlayerStock->setup).value(QStringLiteral("post")).toObject(), "units"))
      : m_camPlaybackInches ? QStringLiteral("in")
                            : QStringLiteral("mm");
  QList<std::pair<QColor, QString>> colors;
  QStringList logged;
  for (std::size_t step = 0; step < scale.feeds.size(); ++step) {
    const QColor color = cam::feedColor(scale.share(step), m_viewer->backgroundDark());
    const QString feed = roundedFeedInUnit(scale.feeds.at(step), unit);
    colors.append({color, feed});
    // The log in the C locale: the same on every machine.
    logged << QStringLiteral("%1 %2").arg(withPlainSpaces(roundedFeedInUnit(scale.feeds.at(step), unit, QLocale::c())),
                                          color.name());
  }
  if (m_camPlayer != nullptr) {
    m_camPlayer->setFeedScale(playing ? colors : QList<std::pair<QColor, QString>>{});
  }
  if (m_camSimulate != nullptr) {
    m_camSimulate->setFeedScale(playing ? QList<std::pair<QColor, QString>>{} : colors);
  }
  const QString line = logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral("; "));
  if (line != m_loggedCamFeeds) {
    m_loggedCamFeeds = line;
    qInfo().noquote() << QStringLiteral("CAM colors by feed: %1").arg(line);
  }
}

void MainWindow::drawCamSceneTool() {
  if (m_camSceneDrawn != std::pair{m_camCurrentOperation, m_camEditedOperation}) {
    drawCamScene();
    return;
  }
  cam::ToolpathScene scene;
  addCamSceneTool(scene);
  m_viewer->moveCamToolpathTool(scene);
}

void MainWindow::addCamSceneTool(cam::ToolpathScene& scene) const {
  const auto append = [](std::vector<float>& to, const std::vector<float>& from) {
    to.insert(to.end(), from.begin(), from.end());
  };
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
  // (The marks of a place are drawn with what moves, on top.)
  scene.marks = m_camMarkLines;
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

std::optional<int> MainWindow::camSimulateSetup() {
  if (m_snapshot.camSetups.isEmpty()) {
    return 0;
  }
  if (m_snapshot.camSetups.size() == 1) {
    return idOf(m_snapshot.camSetups.first().toObject());
  }
  // The one setup whose row is selected, if the design still has it.
  QSet<int> selected;
  if (m_controller != nullptr && m_controller->browser() != nullptr) {
    for (const BrowserNode& node : m_controller->browser()->selectedNodes()) {
      if (node.type == BrowserNode::Type::CamSetup && !m_snapshot.camSetup(node.uid.toInt()).isEmpty()) {
        selected.insert(node.uid.toInt());
      }
    }
  }
  if (selected.size() == 1) {
    return *selected.cbegin();
  }
  // None or several: asked, not guessed (mitcad#7376).
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("camSimulateSetupDialog"));
  dialog.setWindowTitle(tr("Simulate"));
  auto* setups = new QComboBox;
  setups->setObjectName(QStringLiteral("camSimulateSetup"));
  setups->setToolTip(tr("The setup whose toolpaths are played back"));
  QStringList names;
  for (const QJsonValue& value : std::as_const(m_snapshot.camSetups)) {
    const QJsonObject setup = value.toObject();
    names << str(setup, "name");
    setups->addItem(str(setup, "name"), idOf(setup));
  }
  setups->setCurrentIndex(std::max(0, setups->findData(camDefaultSetup())));
  auto* form = new QFormLayout;
  form->addRow(tr("Setup"), setups);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  buttons->button(QDialogButtonBox::Ok)->setText(tr("Simulate"));
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  auto* layout = new QVBoxLayout(&dialog);
  layout->addLayout(form);
  layout->addWidget(buttons);
  qInfo().noquote() << QStringLiteral("CAM simulate asks which setup: %1").arg(names.join(QStringLiteral(", ")));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("CAM simulate cancelled: no setup chosen");
    return std::nullopt;
  }
  return setups->currentData().toInt();
}

void MainWindow::simulateCam(int setup, const QList<int>& operations, bool raw,
                             const std::optional<QJsonArray>& after) {
  if (m_snapshot.camSetup(setup).isEmpty()) {
    showHint(tr("Add a setup first: New Setup."));
    return;
  }
  // Generated toolpaths only (S4b): the ones it would play out of date or
  // not generated are named, Generate offered.
  if (!camToolpathsReady(tr("Simulate"), setup, operations, raw)) {
    return;
  }
  // As the setup is after a Generate the question may have run.
  const QJsonObject json = m_snapshot.camSetup(setup);
  // What the setup's toolpaths are, without their moves: the player takes
  // those from the timeline, in its job (mitcad#6622). Simulate's window
  // draws a mill-turn setup's own.
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_toolpaths")}, {QStringLiteral("setup"), setup}};
  if (!cam::playsMillTurn(json)) {
    asked.insert(QStringLiteral("moves"), false);
  }
  QJsonObject answer;
  try {
    answer = query(asked).toObject();
  } catch (const std::exception& e) {
    showWarning(tr("Could not simulate %1: %2")
                    .arg(str(json, "name"), cam::camMessage(userText(QString::fromUtf8(e.what())), lengthUnit())));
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
  QStringList readHere;
  for (const QJsonValue& value : answer.value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = value.toObject();
    if (op.value(QStringLiteral("toolpath")).toObject().value(QStringLiteral("moves")).isArray()) {
      readHere << str(op, "name");
    }
  }
  if (!readHere.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM moves read of %1 for Simulate: %2, in the window's thread")
                             .arg(str(json, "name"), readHere.join(QStringLiteral(", ")));
  }
  if (!millTurn) {
    const QScopedValueRollback<ViewWait::RowOf> beside(m_viewWaitRow, camRowOf(setup));
    playCam(setup, json, answer, frame, operations, raw, after);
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
      firstFailure = QStringLiteral("%1: %2").arg(str(op, "name"), cam::camMessage(userText(error), lengthUnit()));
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
    markDesignWindow(m_camSimulate, QStringLiteral("cam simulate"));
    connect(m_camSimulate.data(), &CamSimulateDialog::positionChanged, this, [this](int index) { camSimulateAt(index); });
    connect(m_camSimulate.data(), &CamSimulateDialog::graphicsChanged, this, [this] { applyCamSimulateGraphics(); });
    // Its feed scale in the view's new tone.
    connect(m_viewer, &OcctViewer::backgroundToneChanged, this, &MainWindow::drawCamScene, Qt::UniqueConnection);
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
  loadCamStock(setup, str(json, "name"), frame);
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
  // A post file in and out (GitHub #1977): an imported post is kept as
  // Save as My Post keeps one, and chosen.
  auto* importMine = new QPushButton(tr("Import Post…"));
  importMine->setObjectName(QStringLiteral("camPostImportPost"));
  importMine->setToolTip(tr("Adds a post of your own from a post file and chooses it"));
  auto* exportMine = new QPushButton(tr("Export Post…"));
  exportMine->setObjectName(QStringLiteral("camPostExportPost"));
  exportMine->setToolTip(tr("Writes the chosen post of your own to a file, to share it"));
  auto* postFileRow = new QHBoxLayout;
  postFileRow->setContentsMargins(0, 0, 0, 0);
  postFileRow->addStretch(1);
  postFileRow->addWidget(importMine);
  postFileRow->addWidget(exportMine);
  form->addRow(QString(), postFileRow);
  auto* units = new QComboBox;
  units->setObjectName(QStringLiteral("camPostUnits"));
  units->addItem(tr("Millimeters"), QStringLiteral("millimetres"));
  units->addItem(tr("Inches"), QStringLiteral("inches"));
  form->addRow(tr("Units"), units);
  // Some copies of the setup's patterns (idea B3): cut one part
  // again after a broken tool; shown when the setup has a pattern.
  auto* copies = new QLineEdit;
  copies->setObjectName(QStringLiteral("camPostCopies"));
  copies->setPlaceholderText(tr("All"));
  copies->setToolTip(tr("Only these copies of the patterns, as Skipped Copies counts them, like 3 or 3, 4; empty: "
                        "all"));
  form->addRow(tr("Pattern Copies"), copies);
  const auto showCopies = [this, setups, copies, form] {
    const bool patterned =
        !m_snapshot.camSetup(setups->currentData().toInt()).value(QStringLiteral("patterns")).toArray().isEmpty();
    form->setRowVisible(copies, patterned);
    if (!patterned) {
      copies->clear();
    }
  };
  showCopies();
  connect(setups, &QComboBox::currentIndexChanged, &dialog, showCopies);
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
  const auto postHost = [this] {
    CamMachinesDialog::Host host;
    host.query = [this](const QJsonObject& asked) { return query(asked); };
    host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
    host.lastError = [this] { return m_lastError; };
    return host;
  };
  connect(saveAsMine, &QPushButton::clicked, &dialog, [this, &dialog, dialect, loadDialects, postHost] {
    const QString controller =
        saveAsMyPost(&dialog, postHost(), dialect->currentData().toString(), dialect->currentText());
    if (controller.isEmpty()) {
      return;
    }
    loadDialects(controller);
    showStatus(tr("Saved the post as %1. A machine writes with it once Machines and Tools… makes it its "
                  "controller.")
                   .arg(dialect->currentText()),
               NoticeLevel::Information);
  });
  connect(importMine, &QPushButton::clicked, &dialog, [this, &dialog, setups, dialect, loadDialects, postHost] {
    // The setup's machine says which kind of post it takes.
    const QJsonObject data = camPanelData();
    const bool lathe = machineOf(data, str(setupOf(data, setups->currentData().toInt()), "machine"))
                           .value(QStringLiteral("machine"))
                           .toObject()
                           .contains(QStringLiteral("lathe"));
    const QString controller = importPost(&dialog, postHost(), lathe);
    if (controller.isEmpty()) {
      return;
    }
    loadDialects(controller);
    showStatus(tr("Imported the post %1. A machine writes with it once Machines and Tools… makes it its controller.")
                   .arg(dialect->currentText()),
               NoticeLevel::Information);
  });
  connect(exportMine, &QPushButton::clicked, &dialog,
          [&dialog, dialect, postHost] { exportPost(&dialog, postHost(), dialect->currentData().toString()); });
  // The whole job's setup sheet written beside the program (setup sheets
  // SS5), on unless turned off (remembered); a few operations' program
  // has none (the sheet tells the whole setup).
  auto* writeSheet = new QCheckBox(tr("Write the Setup Sheet"));
  writeSheet->setObjectName(QStringLiteral("camPostSheet"));
  writeSheet->setToolTip(tr("The whole job's setup sheet beside the program, named after it, for the operator"));
  writeSheet->setChecked(QSettings().value(QStringLiteral("cam/postWritesSheet"), true).toBool());
  writeSheet->setEnabled(operations.isEmpty());
  form->addRow(QString(), writeSheet);
  // One program per tool (mitcad#8006): of a whole milling setup. Those
  // programs have no sheet, as some operations' has none.
  auto* split = new QCheckBox(tr("Split output by tool"));
  split->setObjectName(QStringLiteral("camPostSplit"));
  split->setToolTip(tr("Writes a program of its own for each tool, numbered in the order to run them"));
  form->addRow(QString(), split);
  connect(split, &QCheckBox::toggled, writeSheet, [writeSheet](bool on) { writeSheet->setEnabled(!on); });
  const auto showSplit = [this, setups, split, form, &operations] {
    const QJsonObject data = camPanelData();
    const bool lathe = machineOf(data, str(setupOf(data, setups->currentData().toInt()), "machine"))
                           .value(QStringLiteral("machine"))
                           .toObject()
                           .contains(QStringLiteral("lathe"));
    const bool offered = operations.isEmpty() && !lathe;
    form->setRowVisible(split, offered);
    if (!offered) {
      split->setChecked(false);
    }
  };
  showSplit();
  connect(setups, &QComboBox::currentIndexChanged, &dialog, showSplit);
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
  if (operations.isEmpty()) {
    QSettings().setValue(QStringLiteral("cam/postWritesSheet"), writeSheet->isChecked());
  }
  const bool sheetToo = operations.isEmpty() && writeSheet->isChecked();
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
  if (!copies->text().trimmed().isEmpty()) {
    QString why;
    const QList<int> numbers = cam::skippedCopies(copies->text(), &why);
    if (!why.isEmpty()) {
      showStatus(tr("Post Process: Pattern Copies: %1").arg(why), NoticeLevel::Error);
      return;
    }
    QJsonArray list;
    for (const int n : numbers) {
      list.append(n);
    }
    asked.insert(QStringLiteral("copies"), list);
    qInfo().noquote() << QStringLiteral("CAM post copies: %1").arg(copies->text().trimmed());
  }
  // Checked on Simulate's grid (Stock Detail), so that the post gate (H8)
  // finds what Simulate shows, and from its session when it was just
  // simulated.
  const CamPlayerDock::StockDetail detail = CamPlayerDock::stockDetail();
  asked.insert(QStringLiteral("check"), true);
  asked.insert(QStringLiteral("max_nodes"), CamPlayerDock::stockNodes(detail));
  if (CamPlayerDock::stockResolution(detail) > 0.0) {
    asked.insert(QStringLiteral("resolution"), CamPlayerDock::stockResolution(detail));
  }
  if (split->isChecked()) {
    postCamSplit(id, setupName, asked);
    return;
  }
  QJsonObject posted;
  // The program, checked as Simulate checks it, in a job that shows its
  // progress and can be canceled; false when nothing is to be written.
  const auto post = [this, &posted, &asked, &setupName] {
    try {
      posted = jobQuery(asked, tr("Checking the program of %1").arg(setupName));
    } catch (const ComputationCancelled&) {
      qInfo().noquote() << QStringLiteral("CAM post cancelled: %1").arg(setupName);
      showHint(tr("Post Process was canceled."));
      return false;
    } catch (const std::exception& e) {
      const QString error = QString::fromUtf8(e.what());
      qInfo().noquote() << QStringLiteral("CAM post refused: %1").arg(logname::text(agentText(error)));
      sheetWarning(this, tr("Post Process"),
                   tr("Could not write the program of %1:\n%2")
                       .arg(setupName, cam::camMessage(userText(error), lengthUnit())));
      return false;
    }
    return true;
  };
  if (!post()) {
    return;
  }
  // Problems Simulate finds hold the program (H8): shown, or written only
  // when the user says so twice.
  if (posted.value(QStringLiteral("blocked")).toBool()) {
    switch (askHeldProgram(this, setupName, posted, lengthUnit())) {
    case HeldProgram::Cancel:
      showStatus(tr("Did not write the program of %1.").arg(setupName), NoticeLevel::Information);
      return;
    case HeldProgram::Show:
      simulateCam(id, operations, false);
      showCamHeldProblem();
      return;
    case HeldProgram::WriteAnyway:
      asked.insert(QStringLiteral("write_anyway"), true);
      if (!post()) {
        return;
      }
      break;
    }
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
  // For the Sanity Check's comparison with the program it reviewed.
  keepCamPosted(id, path, asked, posted);
  // The version the program is made of, for its sheet: the record below
  // changes the design.
  const QJsonObject version = sheetToo ? savedVersion() : QJsonObject();
  // What the next post compares with (mitcad#2838): only a program written,
  // and only the setup's whole program (some of its operations come
  // without a record, mitcad#2806).
  if (posted.contains(QStringLiteral("record"))) {
    QJsonObject record = posted.value(QStringLiteral("record")).toObject();
    record.insert(QStringLiteral("text"), text);
    record.insert(QStringLiteral("date"), QDate::currentDate().toString(Qt::ISODate));
    // The file's name, for the setup sheet (SS1).
    record.insert(QStringLiteral("file"), QFileInfo(path).fileName());
    if (runModelCommand({{QStringLiteral("cmd"), QStringLiteral("cam_post_record")},
                         {QStringLiteral("setup"), id},
                         {QStringLiteral("record"), record}})) {
      qInfo().noquote() << QStringLiteral("CAM post recorded: setup %1").arg(id);
    } else {
      qWarning().noquote() << QStringLiteral("CAM post not recorded: %1").arg(logname::text(m_lastError));
    }
  }
  // The whole job's sheet beside the program (SS5), the program just
  // posted marked and up to date; one that cannot be made never holds the
  // program: said after the program's own status (the guard's end).
  QString sheetProblem;
  struct SheetSaid {
    MainWindow* window;
    const QString* problem;
    ~SheetSaid() {
      if (!problem->isEmpty()) {
        window->showStatus(*problem, NoticeLevel::Warning);
      }
    }
  } sheetSaid{this, &sheetProblem};
  if (sheetToo) {
    const QFileInfo programFile(path);
    const QString sheetPath = programFile.dir().filePath(programFile.completeBaseName() + tr(" - setup sheet") +
                                                         QStringLiteral(".html"));
    QString why;
    QString noPictures;
    const bool replace = mayReplaceSheet(this, sheetPath);
    const QString html = replace ? camSheetHtml(0, id, version, nullptr, why, noPictures) : QString();
    QSaveFile sheetFile(sheetPath);
    if (!replace) {
      sheetProblem = tr("Wrote the program. The setup sheet %1 is the earlier one.")
                         .arg(QFileInfo(sheetPath).fileName());
    } else if (html.isEmpty()) {
      sheetProblem = tr("Wrote the program, but no setup sheet: %1").arg(why);
    } else if (!sheetFile.open(QIODevice::WriteOnly) || sheetFile.write(html.toUtf8()) < 0 || !sheetFile.commit()) {
      sheetProblem = tr("Wrote the program, but could not write the setup sheet %1: %2")
                         .arg(QDir::toNativeSeparators(sheetPath), sheetFile.errorString());
    } else {
      qInfo().noquote() << QStringLiteral("CAM setup sheet written with the post: %1").arg(sheetPath);
      if (!noPictures.isEmpty()) {
        sheetProblem = tr("Wrote the program and the setup sheet, the sheet without pictures: %1").arg(noPictures);
      }
    }
    if (!sheetProblem.isEmpty()) {
      qWarning().noquote() << QStringLiteral("CAM setup sheet with the post: %1").arg(logname::text(sheetProblem));
    }
  }
  // A rack changer's moves that were not checked (mitcad#6620) are said
  // whatever else the status tells of the program.
  const QString unchecked = uncheckedToolChanges(posted);
  if (!unchecked.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM post tool changes not checked:%1").arg(logname::text(unchecked));
  }
  const auto said = [this, &unchecked](const QString& message, NoticeLevel level) {
    showStatus(message + unchecked, unchecked.isEmpty() ? level : NoticeLevel::Warning);
  };
  // Manual G-code in it (mitcad#2506): the status says it was not checked.
  const int manual = static_cast<int>(posted.value(QStringLiteral("manual")).toArray().size());
  // Written anyway (H8): with how many problems, a warning.
  const int failed = static_cast<int>(posted.value(QStringLiteral("checks")).toArray().size());
  // Warnings that never hold the program (HR1: a drill larger than its
  // holes, not accepted): written, then said.
  // Shown in the design's length unit (mitcad#6478); the log has them in mm.
  QStringList warned;
  QStringList logged;
  for (const QJsonValue& w : posted.value(QStringLiteral("warnings")).toArray()) {
    warned << cam::camMessage(userText(w.toString()), lengthUnit());
    logged << modelMessage(agentText(w.toString()));
  }
  if (!warned.isEmpty() && failed == 0) {
    qInfo().noquote() << QStringLiteral("CAM post warnings: %1").arg(logname::text(logged.join(QStringLiteral(" | "))));
    said(tr("Wrote the program of %1 to %2. Check: %3")
             .arg(setupName, QDir::toNativeSeparators(path), warned.join(QLatin1Char(' '))),
         NoticeLevel::Warning);
    return;
  }
  if (failed > 0) {
    qInfo().noquote() << QStringLiteral("CAM post written anyway: %1 problem(s) listed at its start").arg(failed);
    said(tr("Wrote the program of %1 to %2 with %n problem(s) listed at its start. Check each in Simulate "
            "before it runs.",
            nullptr, failed)
             .arg(setupName, QDir::toNativeSeparators(path)),
         NoticeLevel::Warning);
    return;
  }
  if (manual > 0) {
    qInfo().noquote() << QStringLiteral("CAM post: %1 manual G-code block(s), not simulated or read back").arg(manual);
    said(tr("Wrote the program of %1 to %2. Its manual G-code is neither simulated nor read back.")
             .arg(setupName, QDir::toNativeSeparators(path)),
         NoticeLevel::Information);
    return;
  }
  // Told apart from a post that writes differently: the toolpaths or the
  // posting choices changed since the program last posted.
  if (compared == QStringLiteral("toolpaths_changed")) {
    said(tr("Wrote the program of %1 to %2. Its toolpaths changed since it was last posted.")
             .arg(setupName, QDir::toNativeSeparators(path)),
         NoticeLevel::Information);
    return;
  }
  if (compared == QStringLiteral("choices_changed")) {
    said(tr("Wrote the program of %1 to %2. Its controller, units or post settings changed since it was "
            "last posted.")
             .arg(setupName, QDir::toNativeSeparators(path)),
         NoticeLevel::Information);
    return;
  }
  said(tr("Wrote the program of %1 to %2.").arg(setupName, QDir::toNativeSeparators(path)), NoticeLevel::Information);
}

// Simulate, just opened on a program the post gate holds, at the first
// problem that holds it (a piece cut free does not).
void MainWindow::showCamHeldProblem() {
  if (m_camPlayer == nullptr) {
    return;
  }
  const std::vector<cam::PlayerProblem>& found = m_camPlayer->problems();
  const auto first = std::find_if(found.begin(), found.end(), [](const cam::PlayerProblem& p) {
    return p.kind != QStringLiteral("loose");
  });
  if (first == found.end()) {
    return;
  }
  const double time = first->time;
  const QString message = first->message;
  m_camPlayer->setTime(time);
  qInfo().noquote() << QStringLiteral("CAM post held: Simulate at the first problem, %1 s: %2")
                           .arg(time, 0, 'f', 1)
                           .arg(logname::text(message));
}


void MainWindow::postCamSplit(int setup, const QString& setupName, const QJsonObject& asked) {
  const QString title = tr("Post Process");
  // The programs in the order they run, each posted and checked before any
  // is written.
  struct Program {
    QString tool;
    QJsonObject posted;
  };
  std::vector<Program> programs;
  const auto wroteNothing = [this, &setupName] {
    qInfo().noquote() << QStringLiteral("CAM post split: nothing written");
    showStatus(tr("Did not write the programs of %1.").arg(setupName), NoticeLevel::Information);
  };
  QString asking = setupName; // what a refusal is about
  try {
    QJsonObject plan{{QStringLiteral("query"), QStringLiteral("cam_post_split")}, {QStringLiteral("setup"), setup}};
    if (asked.contains(QStringLiteral("copies"))) {
      plan.insert(QStringLiteral("copies"), asked.value(QStringLiteral("copies")));
    }
    const QJsonArray files = jobQuery(plan, tr("Checking the programs of %1").arg(setupName))
                                 .value(QStringLiteral("files"))
                                 .toArray();
    for (const QJsonValue& value : files) {
      const QJsonObject file = value.toObject();
      QStringList names;
      for (const QJsonValue& operation : file.value(QStringLiteral("names")).toArray()) {
        names << operation.toString();
      }
      asking = tr("%1 of %2").arg(names.join(QStringLiteral(", ")), setupName);
      QJsonObject one = asked;
      one.insert(QStringLiteral("operations"), file.value(QStringLiteral("operations")));
      one.insert(QStringLiteral("after"), file.value(QStringLiteral("after")));
      const QString stage = tr("Checking the program of %1").arg(asking);
      QJsonObject posted = jobQuery(one, stage);
      if (posted.value(QStringLiteral("blocked")).toBool()) {
        switch (askHeldProgram(this, asking, posted, lengthUnit())) {
        case HeldProgram::Cancel:
          wroteNothing();
          return;
        case HeldProgram::Show: {
          QList<int> operations;
          for (const QJsonValue& id : file.value(QStringLiteral("operations")).toArray()) {
            operations << id.toInt();
          }
          simulateCam(setup, operations, false, file.value(QStringLiteral("after")).toArray());
          showCamHeldProblem();
          return;
        }
        case HeldProgram::WriteAnyway:
          // This file's alone: the next one is asked about by itself.
          one.insert(QStringLiteral("write_anyway"), true);
          posted = jobQuery(one, stage);
          break;
        }
      }
      programs.push_back({QStringLiteral("T%1").arg(file.value(QStringLiteral("tool")).toInt()), posted});
    }
  } catch (const ComputationCancelled&) {
    qInfo().noquote() << QStringLiteral("CAM post cancelled: %1").arg(asking);
    showHint(tr("Post Process was canceled."));
    return;
  } catch (const std::exception& e) {
    const QString error = QString::fromUtf8(e.what());
    qInfo().noquote() << QStringLiteral("CAM post refused: %1").arg(logname::text(agentText(error)));
    sheetWarning(this, title,
                 tr("Could not write the program of %1:\n%2").arg(asking, cam::camMessage(userText(error), lengthUnit())));
    return;
  }
  if (programs.empty()) {
    wroteNothing();
    return;
  }
  // One folder and one name for all: the number in the order they run and
  // the tool are added to it, so the name itself is no file that is written
  // and the dialog does not ask about it.
  const QJsonObject& front = programs.front().posted;
  const QString extension = str(front, "extension");
  const QString ending = QLatin1Char('.') + extension;
  const QString base =
      m_filePath.isEmpty() ? setupName : QFileInfo(m_filePath).completeBaseName() + QLatin1Char('-') + setupName;
  QString path = dialogSaveBaseName(this, tr("Save G-code"),
                                    QDir(dialogFolder(DialogGroup::Export)).filePath(base + ending),
                                    tr("G-code for %1 (*.%2)").arg(str(front, "label"), extension));
  if (path.isEmpty()) {
    wroteNothing();
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  if (path.endsWith(ending, Qt::CaseInsensitive)) {
    path.chop(ending.size());
  }
  const QDir folder = QFileInfo(path).dir();
  const QString chosen = QFileInfo(path).fileName();
  QStringList names;
  QStringList existing;
  for (std::size_t i = 0; i < programs.size(); ++i) {
    const QString number = QString::number(i + 1).rightJustified(2, QLatin1Char('0'));
    names << chosen + QLatin1Char('_') + number + QLatin1Char('_') + programs[i].tool + ending;
    if (QFileInfo::exists(folder.filePath(names.last()))) {
      existing << names.last();
    }
  }
  const QString shownFolder = QDir::toNativeSeparators(folder.path());
  if (!existing.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM post split: there already: %1")
                             .arg(logname::file(existing).join(QStringLiteral(", ")));
    const QString there = existing.join(QStringLiteral(", "));
    if (sheetQuestion(this, title,
                      existing.size() == 1 ? tr("%1 in %2 exists. Replace it?").arg(there, shownFolder)
                                           : tr("%1 in %2 exist. Replace them?").arg(there, shownFolder),
                      QMessageBox::Yes | QMessageBox::No, QMessageBox::No) != QMessageBox::Yes) {
      wroteNothing();
      return;
    }
  }
  for (std::size_t i = 0; i < programs.size(); ++i) {
    const QJsonObject& posted = programs[i].posted;
    const auto at = static_cast<qsizetype>(i);
    const QString text = str(posted, "text");
    QSaveFile file(folder.filePath(names[at]));
    if (!file.open(QIODevice::WriteOnly | QIODevice::Text) || file.write(text.toUtf8()) < 0 || !file.commit()) {
      const QStringList written = names.first(at);
      qInfo().noquote() << QStringLiteral("CAM post not written: %1: %2; written before it: %3")
                               .arg(logname::file(file.fileName()), file.errorString(),
                                    written.isEmpty() ? QStringLiteral("none")
                                                      : logname::file(written).join(QStringLiteral(", ")));
      const QString failed = tr("Could not write %1:\n%2")
                                 .arg(QDir::toNativeSeparators(file.fileName()), file.errorString());
      sheetCritical(this, title,
                    failed + QStringLiteral("\n\n") +
                        (written.isEmpty() ? tr("No program was written.")
                                           : tr("Written before it: %1. The programs after it were not written.")
                                                 .arg(written.join(QStringLiteral(", ")))));
      return;
    }
    qInfo().noquote() << QStringLiteral("CAM post written: %1: %2, %3, %4 lines")
                             .arg(logname::file(file.fileName()), str(posted, "dialect"), str(posted, "units"))
                             .arg(text.count(QLatin1Char('\n')));
  }
  qInfo().noquote() << QStringLiteral("CAM post split written: %1")
                           .arg(logname::file(names).join(QStringLiteral(", ")));
  // The Sanity Check says of these that there is no one file to compare.
  keepCamPosted(setup, folder.filePath(names.first()), asked, front, static_cast<int>(names.size()));
  // What each file is written with, the same words of several files once.
  QStringList said;
  QHash<QString, QStringList> files;
  NoticeLevel level = NoticeLevel::Information;
  const auto say = [&said, &files](const QString& what, const QString& file) {
    if (!files.contains(what)) {
      said << what;
    }
    files[what] << file;
  };
  for (std::size_t i = 0; i < programs.size(); ++i) {
    const QJsonObject& posted = programs[i].posted;
    const QString& tool = programs[i].tool;
    if (const auto failed = posted.value(QStringLiteral("checks")).toArray().size(); failed > 0) {
      level = NoticeLevel::Warning;
      say(tr("%n problem(s) listed at its start: check each in Simulate before it runs.", nullptr,
             static_cast<int>(failed)),
          tool);
    }
    for (const QJsonValue& warning : posted.value(QStringLiteral("warnings")).toArray()) {
      level = NoticeLevel::Warning;
      say(cam::camMessage(userText(warning.toString()), lengthUnit()), tool);
    }
    if (const QString unchecked = uncheckedToolChanges(posted).trimmed(); !unchecked.isEmpty()) {
      level = NoticeLevel::Warning;
      say(unchecked, tool);
    }
    if (!posted.value(QStringLiteral("manual")).toArray().isEmpty()) {
      say(tr("Its manual G-code is neither simulated nor read back."), tool);
    }
  }
  QString message = tr("Wrote the programs of %1 to %2, to run in this order: %3.")
                        .arg(setupName, shownFolder, names.join(QStringLiteral(", ")));
  for (const QString& what : std::as_const(said)) {
    message += QLatin1Char(' ') + files.value(what).join(QStringLiteral(", ")) + QStringLiteral(": ") + what;
  }
  showStatus(message, level);
}

// ---------------------------------------------------------------------------
// Machines and Tools…

void MainWindow::openCamMachines() {
  CamMachinesDialog::Host host;
  host.query = [this](const QJsonObject& asked) { return query(asked); };
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.lastError = [this] { return m_lastError; };
  host.lengthText = [this](double millimetres) { return lengthToRead(millimetres, lengthUnit()); };
  host.lengthUnit = lengthUnit();
  host.projectFolder = projectFolder();
  // The CNC Libraries window on its Machines tab, the design's first.
  CamLibrariesDialog dialog(std::move(host), CamLibrariesDialog::Tab::Machines, this);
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
  host.lengthText = [this](double millimetres) { return lengthToRead(millimetres, lengthUnit()); };
  host.lengthUnit = lengthUnit();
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
    // A bare number typed there is in the unit the window shows (mitcad#6456).
    libraries->runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_units")},
                                           {QStringLiteral("length"), host.lengthUnit}});
    host.query = [libraries](const QJsonObject& asked) { return libraries->model().query(asked); };
    host.run = [libraries](const QJsonObject& command, QJsonObject* result) {
      return libraries->runModelCommand(command, result);
    };
    host.lastError = [libraries] { return libraries->lastError(); };
    host.design = false;
  }
  // The CNC Libraries window on its Machines tab (ML1).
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
  host.lengthText = [this](double millimetres) { return lengthToRead(millimetres, lengthUnit()); };
  host.projectFolder = projectFolder();
  const QJsonArray machines = camPanelData().value(QStringLiteral("machines")).toArray();
  return campick::machineFromLibrary(this, host, machines);
}

int MainWindow::pickCamLibraryTool(const QString& machine, const QString& type, const QString& side,
                                   double diameter) {
  if (!designOpen() || windowReadOnly()) {
    return 0;
  }
  campick::Host host;
  host.query = [this](const QJsonObject& asked) { return query(asked); };
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.lastError = [this] { return m_lastError; };
  host.lengthText = [this](double millimetres) { return lengthToRead(millimetres, lengthUnit()); };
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
    qWarning().noquote() << QStringLiteral("CAM pick tool: machines not read: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
  }
  if (entry.isEmpty()) {
    return 0;
  }
  const cam::Cutters cutters = cam::cuttersOf(type, side);
  return campick::toolFromLibrary(this, host, entry, [cutters, diameter](const QJsonObject& tool) {
    return cam::toolFits(tool, cutters) &&
           (diameter <= 0.0 || std::abs(tool.value(QStringLiteral("diameter")).toDouble() - diameter) < 1e-3);
  });
}

void MainWindow::editCamDesignMachine(const QString& machine) {
  if (!designOpen() || windowReadOnly()) {
    return;
  }
  CamMachinesDialog::Host host;
  host.lengthText = [this](double millimetres) { return lengthToRead(millimetres, lengthUnit()); };
  host.projectFolder = projectFolder();
  host.query = [this](const QJsonObject& asked) { return query(asked); };
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.lastError = [this] { return m_lastError; };
  host.lengthUnit = lengthUnit();
  host.library = QString(); // This design
  CamLibrariesDialog dialog(std::move(host), CamLibrariesDialog::Tab::Machines, this);
  if (!machine.isEmpty()) {
    dialog.showDesignMachine(machine);
  }
  qInfo().noquote() << QStringLiteral("CAM machine library opened: design machine %1").arg(machine);
  prepareModal(&dialog);
  execDialog(&dialog);
  qInfo().noquote() << QStringLiteral("CAM machine library closed: design machine");
  readCribChanges(true);
  refreshScene();
}

void MainWindow::openCamFixtureLibrary(int setup) {
  if (!designOpen() || m_mode != Mode::Idle || windowReadOnly()) {
    return;
  }
  CamMachinesDialog::Host host;
  host.lengthText = [this](double millimetres) { return lengthToRead(millimetres, lengthUnit()); };
  host.projectFolder = projectFolder();
  host.query = [this](const QJsonObject& asked) { return query(asked); };
  host.run = [this](const QJsonObject& command, QJsonObject* result) { return runModelCommand(command, result); };
  host.lastError = [this] { return m_lastError; };
  host.lengthUnit = lengthUnit();
  CamLibrariesDialog dialog(std::move(host), CamLibrariesDialog::Tab::Fixtures, this);
  dialog.setFixtureSetup(setup);
  prepareModal(&dialog);
  execDialog(&dialog);
  readCribChanges(true);
  refreshScene();
}

void MainWindow::openCamToolLibrary(const QString& machine, bool update) {
  CamMachinesDialog::Host host;
  host.lengthText = [this](double millimetres) { return lengthToRead(millimetres, lengthUnit()); };
  host.lengthUnit = lengthUnit();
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
    // A bare number typed there is in the unit the window shows (mitcad#6456).
    libraries->runModelCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_units")},
                                           {QStringLiteral("length"), host.lengthUnit}});
    host.query = [libraries](const QJsonObject& asked) { return libraries->model().query(asked); };
    host.run = [libraries](const QJsonObject& command, QJsonObject* result) {
      return libraries->runModelCommand(command, result);
    };
    host.lastError = [libraries] { return libraries->lastError(); };
    host.design = false;
  }
  // The CNC Libraries window on its Tools tab (ML1).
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

// Copy and Paste of CAM operations (idea C2) between open designs: what was
// copied, kept for every window of the application.
namespace {
struct CamCopied {
  const void* design = nullptr; // the design they were copied in
  QList<int> ids;               // their ids there
  QJsonArray operations;        // each as the design has it
  QJsonArray tools;             // each one's tool (empty when not found)
  QJsonObject setup;            // a whole setup copied (C2b), else empty
  QJsonObject machine;          // its machine, for another design
  QJsonArray biggerTools;       // each one's Bigger Tool (empty: none, or not found)
};

CamCopied& camCopied() {
  static CamCopied copied;
  return copied;
}

// Whether two tools are the same cutter: shape, diameter and flutes'
// length.
bool sameCutter(const QJsonObject& a, const QJsonObject& b) {
  const auto sameValue = [](double x, double y) { return std::abs(x - y) < 1e-6; };
  return a.value(QStringLiteral("shape")) == b.value(QStringLiteral("shape")) &&
         sameValue(a.value(QStringLiteral("diameter")).toDouble(), b.value(QStringLiteral("diameter")).toDouble()) &&
         sameValue(a.value(QStringLiteral("flute_length")).toDouble(),
                   b.value(QStringLiteral("flute_length")).toDouble());
}
} // namespace

// New Operation on a setup's row (HR0): the ribbon's
// operations (MAKE_CNC's 2D and 3D Milling, or Turning), each with its own
// name and icon.
QVector<DocumentHost::CamCommandEntry> MainWindow::camNewOperationCommands(bool turning) const {
  static const char* const mill[] = {"facing",   "contour", "trace",      "chamfer_2d",  "v_carve", "inlay",
                                     "texture", "pocket",   "adaptive", "rest",       "drill",
                                     "helical_bore", "thread_mill", "router_edge", "roughing_3d", "raster_finish", "waterline_finish",
                                     "horizontal_finish", "round_finish", "slope_finish", "deburr", "adaptive_3d"};
  static const char* const turn[] = {"turn_face",  "turn_rough",    "turn_finish",
                                     "turn_drill", "turn_groove", "turn_part_off", "turn_thread"};
  QVector<CamCommandEntry> entries;
  const auto add = [this, &entries](const char* type) {
    const QString id = commandOf(QString::fromLatin1(type));
    if (const CommandDef* def = m_registry->find(id)) {
      QString name = def->name;
      name.replace(QLatin1Char('\n'), QLatin1Char(' '));
      entries.append({id, name, def->icon});
    }
  };
  if (turning) {
    for (const char* type : turn) {
      add(type);
    }
  } else {
    for (const char* type : mill) {
      add(type);
    }
  }
  return entries;
}

void MainWindow::newCamOperationIn(int setup, const QString& command) {
  const CommandDef* def = m_registry->find(command);
  if (m_mode != Mode::Idle || def == nullptr || m_snapshot.camSetup(setup).isEmpty()) {
    return;
  }
  // The setup new operations go into: this one, last in it.
  m_camNextOp.reset();
  m_camCurrentSetup = setup;
  qInfo().noquote() << QStringLiteral("CAM new operation %1 in setup %2").arg(command, str(m_snapshot.camSetup(setup), "name"));
  startFeatureCommand(*def, QString(), QJsonObject());
}

namespace {
// A copied operation's tool in another design's machine (`list`, its
// tools): the same cutter there, else the tool added, with the next free
// number when its own is taken (said in `notes`); an operation whose tool
// was not found keeps its number.
int toolIn(QJsonArray& list, const QJsonObject& tool, int number, QStringList& notes, bool& changed) {
  if (tool.isEmpty()) {
    return number;
  }
  // Once for a tool that several of the operations name.
  const auto say = [&notes](const QString& note) {
    if (!notes.contains(note)) {
      notes << note;
    }
  };
  // The same cutter in the same holder first; the same cutter in another holder said so.
  int other = -1;
  for (const QJsonValue& t : list) {
    if (sameCutter(t.toObject(), tool)) {
      if (t.toObject().value(QStringLiteral("holder")) == tool.value(QStringLiteral("holder"))) {
        return t.toObject().value(QStringLiteral("number")).toInt();
      }
      if (other < 0) {
        other = t.toObject().value(QStringLiteral("number")).toInt();
      }
    }
  }
  if (other >= 0) {
    say(QCoreApplication::translate("MainWindow", "%1 is T%2 here, in another holder: check its stick-out.")
            .arg(str(tool, "name"))
            .arg(other));
    return other;
  }
  int free = tool.value(QStringLiteral("number")).toInt();
  int highest = 0;
  bool taken = false;
  for (const QJsonValue& t : list) {
    const int n = t.toObject().value(QStringLiteral("number")).toInt();
    highest = std::max(highest, n);
    taken = taken || n == free;
  }
  if (taken) {
    say(QCoreApplication::translate("MainWindow", "T%1 is taken in this design: %2 is T%3 here.")
            .arg(free)
            .arg(str(tool, "name"))
            .arg(highest + 1));
    free = highest + 1;
  } else {
    say(QCoreApplication::translate("MainWindow", "%1 added as T%2.").arg(str(tool, "name")).arg(free));
  }
  QJsonObject added = tool;
  added.insert(QStringLiteral("number"), free);
  list.append(added);
  changed = true;
  return free;
}

// Gives an operation from another design its Bigger Tool here (a Rest
// Machining's, mitcad#6637): `bigger`, that tool in its own design, found
// or added in `list` as its own tool is (toolIn); without a `list` (its
// machine comes along, or it has none) the number stays. A tool its own
// design did not have is not named, as that number may be another cutter
// here: the operation goes into `toChoose`.
void bringBiggerTool(QJsonObject& op, const QJsonObject& bigger, QJsonArray* list, QStringList& notes, bool& changed,
                     QStringList& toChoose) {
  QJsonObject kind = op.value(QStringLiteral("kind")).toObject();
  if (str(kind, "type") != QStringLiteral("rest")) {
    return;
  }
  const QString source = str(kind.value(QStringLiteral("source")).toObject(), "kind");
  const bool afterTool = source.isEmpty() || source == QStringLiteral("bigger_tool");
  if (!afterTool || bigger.isEmpty()) {
    kind.remove(QStringLiteral("from_tool"));
    if (afterTool) {
      toChoose << str(op, "name");
    }
  } else if (list != nullptr) {
    const int number = kind.value(QStringLiteral("from_tool")).toInt();
    kind.insert(QStringLiteral("from_tool"), toolIn(*list, bigger, number, notes, changed));
  }
  op.insert(QStringLiteral("kind"), kind);
}

QString chooseBiggerToolNote(const QStringList& operations) {
  return QCoreApplication::translate("MainWindow", "Choose the Bigger Tool in: %1.")
      .arg(operations.join(QStringLiteral(", ")));
}

// What a paste leaves to the user, from the model's answer
// (`cam_operations_paste`, `cam_setup_paste`), by the copies' names.
QStringList pasteNotes(const QJsonObject& result) {
  const auto names = [&result](const char* key) {
    QStringList out;
    for (const QJsonValue& name : result.value(QLatin1String(key)).toArray()) {
      out << name.toString();
    }
    return out.join(QStringLiteral(", "));
  };
  QStringList notes;
  if (const QString left = names("left_out"); !left.isEmpty()) {
    notes << QCoreApplication::translate("MainWindow", "Left out, as they cut a Router Edge of the other design: %1.")
                 .arg(left);
  }
  if (const QString patterns = names("patterns_left_out"); !patterns.isEmpty()) {
    notes << QCoreApplication::translate("MainWindow",
                                         "Left out, as the axis they go round was not found in the other design: %1.")
                 .arg(patterns);
  }
  if (const QString follow = names("follows_none"); !follow.isEmpty()) {
    notes << QCoreApplication::translate("MainWindow", "Choose the operation to follow in: %1.").arg(follow);
  }
  if (const QString pick = names("needs_picks"); !pick.isEmpty()) {
    notes << QCoreApplication::translate("MainWindow", "Pick the geometry of: %1.").arg(pick);
  }
  if (const QString tabs = names("needs_tabs"); !tabs.isEmpty()) {
    notes << QCoreApplication::translate("MainWindow", "Place the holding tabs again in: %1.").arg(tabs);
  }
  return notes;
}

// Logs what each pasted rest machining after a chosen operation and each
// V-Carve Clearance follows.
void logFollowed(const DocumentSnapshot& snapshot, const QJsonObject& result) {
  for (const QJsonValue& value : result.value(QStringLiteral("operations")).toArray()) {
    const QJsonObject op = snapshot.camOperation(value.toInt());
    const QJsonObject kind = op.value(QStringLiteral("kind")).toObject();
    const QString type = str(kind, "type");
    int followed = 0;
    if (type == QStringLiteral("v_carve_clearance")) {
      followed = kind.value(QStringLiteral("v_carve")).toInt();
    } else {
      const QJsonObject source =
          kind.value(type == QStringLiteral("rest") ? QStringLiteral("source") : QStringLiteral("rest")).toObject();
      if (str(source, "kind") != QStringLiteral("operation")) {
        continue;
      }
      followed = source.value(QStringLiteral("operation")).toInt();
    }
    const QString name = str(snapshot.camOperation(followed), "name");
    qInfo().noquote() << QStringLiteral("CAM pasted operation %1 follows %2")
                             .arg(str(op, "name"), !name.isEmpty() ? name
                                                   : followed == 0 ? QStringLiteral("none")
                                                                   : QStringLiteral("a missing operation"));
  }
}
} // namespace

void MainWindow::copyCamOperations(const QList<int>& operations) {
  CamCopied copied{m_documentSession, operations, {}, {}, {}, {}, {}};
  QJsonArray machines;
  try {
    machines = query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                   .toObject()
                   .value(QStringLiteral("machines"))
                   .toArray();
  } catch (const std::exception&) {
  }
  for (const int id : operations) {
    QJsonObject setup;
    const QJsonObject op = m_snapshot.camOperation(id, &setup);
    if (op.isEmpty()) {
      continue;
    }
    QJsonArray tools;
    for (const QJsonValue& m : machines) {
      if (str(m.toObject(), "id") == str(setup, "machine")) {
        tools = m.toObject().value(QStringLiteral("tools")).toObject().value(QStringLiteral("tools")).toArray();
      }
    }
    const QJsonValue bigger = op.value(QStringLiteral("kind")).toObject().value(QStringLiteral("from_tool"));
    copied.operations.append(op);
    copied.tools.append(cam::toolOf(tools, op.value(QStringLiteral("tool")).toInt()));
    copied.biggerTools.append(bigger.isDouble() ? cam::toolOf(tools, bigger.toInt()) : QJsonObject());
  }
  camCopied() = copied;
}

bool MainWindow::hasCamOperationsCopied() const {
  return !camCopied().ids.isEmpty();
}

void MainWindow::pasteCamOperations(int setup, int index) {
  const CamCopied& copied = camCopied();
  if (copied.ids.isEmpty()) {
    return;
  }
  // One command, so that copies pasted together follow each other.
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_operations_paste")},
                      {QStringLiteral("setup"), setup}};
  if (index != std::numeric_limits<int>::max()) {
    command.insert(QStringLiteral("index"), index);
  }
  QJsonObject result;
  // In the design they came from: copies at their place, picks and all.
  if (copied.design == m_documentSession) {
    QJsonArray ids;
    for (const int operation : copied.ids) {
      ids.append(operation);
    }
    command.insert(QStringLiteral("operations"), ids);
    if (runModelCommand(command, &result)) {
      const QStringList notes = pasteNotes(result);
      qInfo().noquote() << QStringLiteral("CAM operations pasted: %1 into setup %2; %3")
                               .arg(result.value(QStringLiteral("operations")).toArray().size())
                               .arg(setup)
                               .arg(notes.join(QLatin1Char(' ')));
      logFollowed(m_snapshot, result);
      if (!notes.isEmpty()) {
        showStatus(notes.join(QLatin1Char(' ')), NoticeLevel::Warning);
      }
    }
    return;
  }
  // From another design: the same cutter of this setup's machine, else
  // the tool copied over (a new number when its own is taken); the picks
  // left for this design's geometry.
  QJsonObject target;
  for (const QJsonValue& value : m_snapshot.camSetups) {
    if (idOf(value.toObject()) == setup) {
      target = value.toObject();
    }
  }
  const QString machineId = str(target, "machine");
  QJsonObject machine;
  try {
    for (const QJsonValue& m : query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                                   .toObject()
                                   .value(QStringLiteral("machines"))
                                   .toArray()) {
      if (str(m.toObject(), "id") == machineId) {
        machine = m.toObject();
      }
    }
  } catch (const std::exception&) {
  }
  if (machine.isEmpty()) {
    showStatus(tr("Paste: give the setup a machine first; the operations' tools go into it."), NoticeLevel::Warning);
    return;
  }
  QJsonObject tools = machine.value(QStringLiteral("tools")).toObject();
  QJsonArray list = tools.value(QStringLiteral("tools")).toArray();
  bool toolsChanged = false;
  QStringList notes;
  QStringList toChoose; // operations whose Bigger Tool did not come along
  QJsonArray operations;
  for (int k = 0; k < copied.operations.size(); ++k) {
    QJsonObject op = copied.operations.at(k).toObject();
    op.insert(QStringLiteral("tool"), toolIn(list, copied.tools.at(k).toObject(), op.value(QStringLiteral("tool")).toInt(),
                                             notes, toolsChanged));
    bringBiggerTool(op, copied.biggerTools.at(k).toObject(), &list, notes, toolsChanged, toChoose);
    operations.append(op);
  }
  command.insert(QStringLiteral("copied"), operations);
  if (toolsChanged) {
    tools.insert(QStringLiteral("tools"), list);
    machine.insert(QStringLiteral("tools"), tools);
    machine.remove(QStringLiteral("used_by"));
    command.insert(QStringLiteral("machine"), machine);
  }
  if (!toChoose.isEmpty()) {
    notes << chooseBiggerToolNote(toChoose);
  }
  if (runModelCommand(command, &result)) {
    notes << pasteNotes(result);
    const int count = static_cast<int>(result.value(QStringLiteral("operations")).toArray().size());
    showStatus(tr("Pasted %n operation(s) from another design. ", nullptr, count) + notes.join(QLatin1Char(' ')),
               notes.isEmpty() ? NoticeLevel::Success : NoticeLevel::Warning);
    qInfo().noquote() << QStringLiteral("CAM operations pasted from another design: %1 into setup %2; %3")
                             .arg(count)
                             .arg(setup)
                             .arg(notes.join(QLatin1Char(' ')));
    logFollowed(m_snapshot, result);
  }
}

// Copy and Paste of a whole setup (C2b).
void MainWindow::copyCamSetup(int setup) {
  const QJsonObject json = m_snapshot.camSetup(setup);
  if (json.isEmpty()) {
    return;
  }
  QList<int> ids;
  for (const QJsonValue& op : json.value(QStringLiteral("operations")).toArray()) {
    ids.append(idOf(op.toObject()));
  }
  // Its operations as Copy on their rows keeps them (Paste Operations
  // still pastes them), then the setup and its machine.
  copyCamOperations(ids);
  CamCopied& copied = camCopied();
  copied.ids = ids;
  copied.setup = json;
  copied.machine = QJsonObject();
  try {
    for (const QJsonValue& m : query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                                   .toObject()
                                   .value(QStringLiteral("machines"))
                                   .toArray()) {
      if (str(m.toObject(), "id") == str(json, "machine")) {
        copied.machine = m.toObject();
        copied.machine.remove(QStringLiteral("used_by"));
      }
    }
  } catch (const std::exception&) {
  }
}

bool MainWindow::hasCamSetupCopied() const {
  return !camCopied().setup.isEmpty();
}

void MainWindow::pasteCamSetup() {
  const CamCopied& copied = camCopied();
  if (copied.setup.isEmpty() || m_mode != Mode::Idle) {
    return;
  }
  const bool here = copied.design == m_documentSession;
  // A name no setup of this design has.
  QStringList names;
  for (const QJsonValue& value : m_snapshot.camSetups) {
    names << str(value.toObject(), "name");
  }
  const QString base = str(copied.setup, "name");
  QString name = base;
  for (int n = 1; names.contains(name); ++n) {
    name = n == 1 ? tr("%1 (copy)").arg(base) : tr("%1 (copy %2)").arg(base).arg(n);
  }
  QStringList notes;
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_setup_paste")}, {QStringLiteral("name"), name}};
  if (here) {
    command.insert(QStringLiteral("setup"), idOf(copied.setup));
  } else {
    // The model leaves behind what is the other part's: the bodies,
    // fixtures, work zero and picks.
    QJsonObject machine;
    const QString machineId = str(copied.setup, "machine");
    if (!machineId.isEmpty()) {
      try {
        for (const QJsonValue& m : query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                                       .toObject()
                                       .value(QStringLiteral("machines"))
                                       .toArray()) {
          if (str(m.toObject(), "id") == machineId) {
            machine = m.toObject();
            machine.remove(QStringLiteral("used_by"));
          }
        }
      } catch (const std::exception&) {
      }
    }
    const bool known = !machine.isEmpty();
    if (!known && !copied.machine.isEmpty()) {
      // This design has no such machine: it comes with its tools.
      command.insert(QStringLiteral("machine"), copied.machine);
      notes << tr("Machine %1 added with its tools.").arg(machineId);
    }
    QJsonObject tools = machine.value(QStringLiteral("tools")).toObject();
    QJsonArray list = tools.value(QStringLiteral("tools")).toArray();
    bool toolsChanged = false;
    QStringList toChoose; // operations whose Bigger Tool did not come along
    QJsonArray operations;
    for (int k = 0; k < copied.operations.size(); ++k) {
      QJsonObject op = copied.operations.at(k).toObject();
      if (known) {
        op.insert(QStringLiteral("tool"), toolIn(list, copied.tools.at(k).toObject(),
                                                 op.value(QStringLiteral("tool")).toInt(), notes, toolsChanged));
      }
      bringBiggerTool(op, copied.biggerTools.at(k).toObject(), known ? &list : nullptr, notes, toolsChanged, toChoose);
      operations.append(op);
    }
    if (!toChoose.isEmpty()) {
      notes << chooseBiggerToolNote(toChoose);
    }
    if (toolsChanged) {
      tools.insert(QStringLiteral("tools"), list);
      machine.insert(QStringLiteral("tools"), tools);
      command.insert(QStringLiteral("machine"), machine);
    }
    QJsonObject setup = copied.setup;
    setup.insert(QStringLiteral("operations"), operations);
    command.insert(QStringLiteral("copied"), setup);
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    return;
  }
  notes << pasteNotes(result);
  qInfo().noquote() << QStringLiteral("CAM setup pasted: %1 with %2 operation(s)%3; %4")
                           .arg(name)
                           .arg(result.value(QStringLiteral("operations")).toArray().size())
                           .arg(here ? QString() : QStringLiteral(" from another design"))
                           .arg(notes.join(QLatin1Char(' ')));
  logFollowed(m_snapshot, result);
  if (here) {
    showStatus(tr("Pasted setup %1. ").arg(name) + notes.join(QLatin1Char(' ')),
               notes.isEmpty() ? NoticeLevel::Success : NoticeLevel::Warning);
    return;
  }
  // From another design: its bodies and work zero to choose here, in its
  // panel.
  notes << tr("Choose its bodies and work zero.");
  showStatus(tr("Pasted setup %1 from another design. ").arg(name) + notes.join(QLatin1Char(' ')),
             NoticeLevel::Warning);
  editCamSetup(result.value(QStringLiteral("setup")).toInt());
}

// CAM templates (idea C1, docs/cam.md "Templates"): some operations, or a
// whole setup, saved in the user's library; inserted into another job.
void MainWindow::saveCamTemplate(int setup, const QList<int>& operations) {
  const QJsonObject json = m_snapshot.camSetup(setup);
  if (json.isEmpty() || !designOpen()) {
    return;
  }
  const bool whole = operations.isEmpty();
  QString name = str(json, "name");
  if (!whole) {
    const QJsonObject first = m_snapshot.camOperation(operations.first());
    name = operations.size() == 1 ? str(first, "name") : tr("%1 operations").arg(str(json, "name"));
  }
  const QString title = whole ? tr("Save Setup as Template") : tr("Save as Template");
  const std::optional<cam::SavePlace> asked = cam::askSavePlace(
      this, title,
      whole ? tr("The setup and everything in it, saved in a library: right-click the CAM folder › Insert Setup "
                 "Template… to make it a new setup in any job. No geometry of this part is kept.\n\nName:")
            : tr("The operations, saved in a library: right-click a setup or an operation › Insert Template… to put "
                 "them into any job. Picks that are rules (the stock, Hole Selection) are kept; other picks are made "
                 "again.\n\nName:"),
      name, !projectFolder().isEmpty());
  if (!asked) {
    return;
  }
  name = asked->name;
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_template_save")},
                      {QStringLiteral("name"), name},
                      {QStringLiteral("library"), asked->library}};
  QJsonObject listed{{QStringLiteral("query"), QStringLiteral("cam_templates")},
                     {QStringLiteral("library"), asked->library}};
  if (!projectFolder().isEmpty()) {
    command.insert(QStringLiteral("project"), projectFolder());
    listed.insert(QStringLiteral("project"), projectFolder());
  }
  if (whole) {
    command.insert(QStringLiteral("setup"), setup);
  } else {
    QJsonArray ids;
    for (const int id : operations) {
      ids.append(id);
    }
    command.insert(QStringLiteral("operations"), ids);
  }
  // A template of that name: replaced when the user says so.
  try {
    const QJsonObject library = query(listed).toObject();
    for (const QJsonValue& entry : library.value(QStringLiteral("templates")).toArray()) {
      const QJsonObject t = entry.toObject();
      if (str(t, "name").simplified().compare(name, Qt::CaseInsensitive) == 0) {
        if (sheetQuestion(this, title,
                          tr("There is a template named %1 %2. Replace it?")
                              .arg(str(t, "name"), cam::savedWhere(asked->library)),
                          QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
          return;
        }
        command.insert(QStringLiteral("replace"), str(t, "id"));
        command.insert(QStringLiteral("version"), t.value(QStringLiteral("version")).toInt());
      }
    }
  } catch (const std::exception&) {
  }
  QJsonObject saved;
  if (!runCommand(command, &saved)) {
    return;
  }
  QStringList needs;
  for (const char* key : {"needs_picks", "patterns_left_out"}) {
    for (const QJsonValue& n : saved.value(QLatin1String(key)).toArray()) {
      needs << n.toString();
    }
  }
  qInfo().noquote() << QStringLiteral("CAM template saved: %1 (%2), %3 operation(s), needs picks: %4; %5")
                           .arg(str(saved, "name"), str(saved, "kind"))
                           .arg(saved.value(QStringLiteral("operations")).toInt())
                           .arg(needs.join(QStringLiteral(", ")), str(saved, "path"));
  showStatus(needs.isEmpty()
                 ? tr("Template %1 saved %2.").arg(str(saved, "name"), cam::savedWhere(asked->library))
                 : tr("Template %1 saved %2. Picked geometry is not kept for: %3.")
                       .arg(str(saved, "name"), cam::savedWhere(asked->library), needs.join(QStringLiteral(", "))),
             NoticeLevel::Success);
}

void MainWindow::insertCamTemplate(int setup, int index) {
  if (m_mode != Mode::Idle || !designOpen() || windowReadOnly()) {
    return;
  }
  CamTemplateDialog::Host host;
  host.query = [this](const QJsonObject& asked) { return query(asked).toObject(); };
  host.command = [this](const QJsonObject& command) { return runCommand(command); };
  host.lengthUnit = lengthUnit();
  host.projectFolder = projectFolder();
  CamTemplateDialog dialog(std::move(host), setup, this);
  qInfo().noquote() << QStringLiteral("CAM Insert Template opened: setup %1, index %2").arg(setup).arg(index);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted || dialog.templateId().isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM Insert Template cancelled");
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("cam_template_insert")},
                      {QStringLiteral("template"), dialog.templateId()},
                      {QStringLiteral("library"), dialog.templateLibrary()},
                      {QStringLiteral("tools"), dialog.answers()}};
  if (!projectFolder().isEmpty()) {
    command.insert(QStringLiteral("project"), projectFolder());
  }
  if (setup > 0) {
    command.insert(QStringLiteral("setup"), setup);
    if (index != std::numeric_limits<int>::max()) {
      command.insert(QStringLiteral("index"), index);
    }
  }
  QJsonObject result;
  if (!runModelCommand(command, &result)) {
    return;
  }
  const auto names = [&result](const char* key) {
    QStringList out;
    for (const QJsonValue& n : result.value(QLatin1String(key)).toArray()) {
      out << n.toString();
    }
    return out;
  };
  QStringList notes;
  const QJsonArray added = result.value(QStringLiteral("tools_added")).toArray();
  if (!added.isEmpty()) {
    QStringList numbers;
    for (const QJsonValue& n : added) {
      numbers << QStringLiteral("T%1").arg(n.toInt());
    }
    notes << tr("Tools added to the machine: %1.").arg(numbers.join(QStringLiteral(", ")));
  }
  if (result.value(QStringLiteral("machine_added")).toBool()) {
    notes << tr("Its machine was added with its tools.");
  }
  if (!names("left_out").isEmpty()) {
    notes << tr("Left out: %1.").arg(names("left_out").join(QStringLiteral(", ")));
  }
  if (!names("needs_picks").isEmpty()) {
    notes << tr("Pick the geometry of: %1.").arg(names("needs_picks").join(QStringLiteral(", ")));
  }
  const int count = static_cast<int>(result.value(QStringLiteral("operations")).toArray().size());
  qInfo().noquote() << QStringLiteral("CAM template inserted: %1, %2 operation(s) into setup %3; %4")
                           .arg(dialog.templateId())
                           .arg(count)
                           .arg(result.value(QStringLiteral("setup")).toInt())
                           .arg(notes.join(QLatin1Char(' ')));
  showStatus(tr("Inserted %n operation(s) from template %1. ", nullptr, count).arg(dialog.templateName()) +
                 notes.join(QLatin1Char(' ')),
             names("needs_picks").isEmpty() && names("left_out").isEmpty() ? NoticeLevel::Success
                                                                            : NoticeLevel::Warning);
  // A new setup: its bodies and work zero to choose here, in its panel.
  if (setup == 0) {
    editCamSetup(result.value(QStringLiteral("setup")).toInt());
  }
}

// A new drilling's tool from its holes (HR1): the suggested drill when it
// is one of the machine's, until the user chooses a tool; a saved
// drilling's never.
void MainWindow::autoHoleTool(CommandState& state, const CommandContext& context, const QString& type) {
  if (type != QStringLiteral("drill") || state.text(QStringLiteral("tool_auto")).isEmpty() ||
      state.text(QStringLiteral("tool_auto")) != state.choice(QStringLiteral("tool")) ||
      !state.object(QStringLiteral("edited")).isEmpty() || !state.checked(QStringLiteral("suggest_tool"))) {
    qDebug().noquote() << QStringLiteral("CAM Drill tool from holes: not now (auto %1, tool %2)")
                              .arg(state.text(QStringLiteral("tool_auto")), state.choice(QStringLiteral("tool")));
    return;
  }
  CamHoleCount count;
  camHoleCount(count, state, context, type);
  const QJsonObject pick =
      count.answer.value(QStringLiteral("tool")).toObject().value(QStringLiteral("pick")).toObject();
  const QString from = str(pick, "from");
  if (from != QStringLiteral("setup") && from != QStringLiteral("machine")) {
    qDebug().noquote() << QStringLiteral("CAM Drill tool from holes: none from the machine: %1")
                              .arg(QString::fromUtf8(compactJson(count.answer.value(QStringLiteral("tool")).toObject())).left(300));
    return;
  }
  const QString number = QString::number(pick.value(QStringLiteral("number")).toInt());
  if (number != state.choice(QStringLiteral("tool"))) {
    state.setChoice(QStringLiteral("tool"), number);
    state.setText(QStringLiteral("tool_kept"), number);
    state.setText(QStringLiteral("tool_auto"), number);
    qInfo().noquote() << QStringLiteral("CAM Drill tool from holes: T%1").arg(number);
  }
}

void MainWindow::camHoleToolAction(const QString& action, const QJsonObject& answer, CommandState& state,
                                   const CommandContext& context, const QString& type) {
  Q_UNUSED(context);
  const QJsonObject tool = answer.value(QStringLiteral("tool")).toObject();
  const QJsonObject pick = tool.value(QStringLiteral("pick")).toObject();
  const QJsonObject setup = setupOf(camData(state), state.choice(QStringLiteral("setup")).toInt());
  const QString machineId = str(setup, "machine");
  const auto choose = [&state](int number) {
    state.setChoice(QStringLiteral("tool"), QString::number(number));
    state.setText(QStringLiteral("tool_kept"), QString::number(number));
    state.setText(QStringLiteral("tool_auto"), QString());
  };
  // A tool put in the design's machine: its own number when free, else the
  // next one.
  const auto addToMachine = [this, &machineId, &state](QJsonObject added) -> int {
    QJsonObject machine;
    try {
      for (const QJsonValue& m : query({{QStringLiteral("query"), QStringLiteral("cam_machines")}})
                                     .toObject()
                                     .value(QStringLiteral("machines"))
                                     .toArray()) {
        if (str(m.toObject(), "id") == machineId) {
          machine = m.toObject();
        }
      }
    } catch (const std::exception&) {
    }
    if (machine.isEmpty()) {
      showStatus(tr("The setup has no machine to add the tool to."), NoticeLevel::Warning);
      return 0;
    }
    machine.remove(QStringLiteral("used_by"));
    QJsonObject tools = machine.value(QStringLiteral("tools")).toObject();
    QJsonArray list = tools.value(QStringLiteral("tools")).toArray();
    int number = added.value(QStringLiteral("number")).toInt();
    int highest = 0;
    bool taken = number <= 0;
    for (const QJsonValue& t : list) {
      const int n = t.toObject().value(QStringLiteral("number")).toInt();
      highest = std::max(highest, n);
      taken = taken || n == number;
    }
    if (taken) {
      number = highest + 1;
    }
    added.insert(QStringLiteral("number"), number);
    list.append(added);
    tools.insert(QStringLiteral("tools"), list);
    machine.insert(QStringLiteral("tools"), tools);
    if (!runModelCommand(
            {{QStringLiteral("cmd"), QStringLiteral("cam_machine_put")}, {QStringLiteral("machine"), machine}})) {
      showStatus(tr("Could not add the tool: %1").arg(modelMessage(userText(m_lastError))), NoticeLevel::Warning);
      return 0;
    }
    state.setObject(QStringLiteral("cam"), camPanelData());
    return number;
  };
  if (action == QStringLiteral("use")) {
    choose(pick.value(QStringLiteral("number")).toInt());
  } else if (action == QStringLiteral("crib")) {
    if (const int n = addToMachine(pick.value(QStringLiteral("tool")).toObject()); n > 0) {
      choose(n);
      showStatus(tr("Added the crib's %1 as T%2.").arg(str(pick, "name")).arg(n), NoticeLevel::Success);
    }
  } else if (action == QStringLiteral("library") || action == QStringLiteral("pick")) {
    // The library's tools of that diameter (any drill for Pick a Tool…),
    // added to the machine and its crib as From Tool Library… adds them.
    const double diameter = action == QStringLiteral("library") ? pick.value(QStringLiteral("diameter")).toDouble() : 0.0;
    const int added = machineId.isEmpty() ? 0 : pickCamLibraryTool(machineId, type, QString(), diameter);
    state.setObject(QStringLiteral("cam"), camPanelData());
    if (added > 0) {
      choose(added);
    }
  } else if (action == QStringLiteral("make")) {
    // The drill the holes need: their diameter, flutes long enough, 118°
    // point; its other values to check in the Libraries window.
    const QJsonObject make = tool.value(QStringLiteral("make")).toObject();
    const double d = make.value(QStringLiteral("diameter")).toDouble();
    const double flutes = make.value(QStringLiteral("flute_length")).toDouble();
    const QJsonObject made{{QStringLiteral("number"), 0},
                           {QStringLiteral("name"), cam::madeDrillName(d, lengthUnit())},
                           {QStringLiteral("shape"), QJsonObject{{QStringLiteral("kind"), QStringLiteral("drill")},
                                                                 {QStringLiteral("point_angle"), 118.0}}},
                           {QStringLiteral("diameter"), d},
                           {QStringLiteral("flute_length"), flutes},
                           {QStringLiteral("length"), std::ceil(flutes + 20.0)},
                           {QStringLiteral("flutes"), 2}};
    if (const int n = addToMachine(made); n > 0) {
      choose(n);
      showStatus(cam::madeDrillStatus(n, d, flutes, lengthUnit()), NoticeLevel::Warning);
    }
  } else if (action == QStringLiteral("hole_operations")) {
    // The panel's range to Make Hole Operations (HR2): this panel closes,
    // the dialog opens on its setup.
    const int setupId = state.choice(QStringLiteral("setup")).toInt();
    std::optional<double> low;
    std::optional<double> high;
    if (state.choice(QStringLiteral("hole_mode")) == QStringLiteral("diameter_range")) {
      if (std::isfinite(state.value(QStringLiteral("hole_min")))) {
        low = state.value(QStringLiteral("hole_min"));
      }
      if (std::isfinite(state.value(QStringLiteral("hole_max")))) {
        high = state.value(QStringLiteral("hole_max"));
      }
    }
    afterEventWhenReadable(*this, this, [this, setupId, low, high] {
      cancelCommands();
      makeHoleOperations(setupId, low, high);
    });
  } else if (action == QStringLiteral("search")) {
    // The places looked in, ticked; kept for every design.
    QMenu menu(this);
    QStringList skip = holeToolSkip();
    for (const QJsonValue& value : tool.value(QStringLiteral("sources")).toArray()) {
      const QJsonObject source = value.toObject();
      QAction* entry = menu.addAction(str(source, "name"));
      entry->setCheckable(true);
      entry->setChecked(!skip.contains(str(source, "key")));
      entry->setData(str(source, "key"));
    }
    if (QAction* chosen = execMenu(&menu, QCursor::pos())) {
      const QString key = chosen->data().toString();
      if (chosen->isChecked()) {
        skip.removeAll(key);
      } else if (!skip.contains(key)) {
        skip << key;
      }
      QSettings().setValue(QStringLiteral("cam/holeToolSkip"), skip);
      qInfo().noquote() << QStringLiteral("CAM Drill tool search skips: %1").arg(skip.join(QStringLiteral(", ")));
    }
  }
}

} // namespace mitcad
