// SPDX-License-Identifier: MIT
// Every label under a toolbar icon is whole in every language where its
// English label is whole (mitcad#4800, mitcad#4842, mitcad#5039): the label
// of every command of the default layout (app/resources/layout/default.json:
// its tabs, its menus and the commands on no toolbar), each of which a user
// can pin to the toolbar and a split button shows as its variant once
// chosen; each short label of the table (RibbonLabels.cpp, among them
// Sketch's Finish, Drawing's Finish and Sheet Parts' Bead of mitcad#4598);
// the buttons the code adds to the layout's groups (the cut sheet's Close
// Drawing and its Export entries, the Select group's filters); and the
// Render workspace's own buttons. A command's label is its own short label
// (CommandDef::shortLabel), else the table's, else its name, as
// shortLabelOf in Ribbon.cpp takes it: read from the list of every
// command's name and own short label that tools/command-labels writes at
// the build from the commands' definitions, or from kCommandTexts for a
// command whose definition the scan does not read. A label is measured as
// the toolbar shows it (shownButtonLabel in Ribbon.cpp): in the labels'
// font, 0.85 of the 9 pt interface font at the default Icon and Text sizes,
// elided past ribbonLabelWidthLimit of the Floating layout's 30 px, the
// narrower of the two layouts (the Docked layout's icons are 32 px). The
// sheet-metal Bead and the Rib have names of their own in every language.
// On Windows the labels are measured in Windows' interface font, Segoe UI,
// read from the system's font folder: Qt's offscreen platform there lists
// only the fonts of Qt's own lib/fonts folder, none, so the labels were
// measured in whatever font another test had added (the drawings'
// lettering).
#include "TranslationCatalogues.hpp"
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/RibbonLabels.hpp"

#include <cstddef>
#include <cstdio>
#include <map>
#include <optional>
#include <utility>
#include <vector>

#include <QApplication>
#include <QByteArray>
#include <QCoreApplication>
#include <QDir>
#include <QFile>
#include <QFont>
#include <QFontDatabase>
#include <QFontMetrics>
#include <QGuiApplication>
#include <QJsonDocument>
#include <QJsonObject>
#include <QScreen>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace {

#ifdef MITCAD_TEST_TRANSLATIONS_DIR

int failures = 0;

void check(bool condition, const QString& what) {
  if (!condition) {
    std::fprintf(stderr, "ribbon_label_fit.cpp: %s\n", what.toUtf8().constData());
    ++failures;
  }
}

// The Floating layout's icon at Icon size 100 % (kMacIconSize in
// Ribbon.cpp).
constexpr int kFloatingIconPixels = 30;

// The Docked layout's icon at Icon size 100 % (kIconSize in Ribbon.cpp):
// the Annotate group's labels are checked in both layouts (mitcad#5919).
constexpr int kDockedIconPixels = 32;

// A text of a catalogue: its context and its English source.
struct Text {
  const char* context;
  const char* source;
};

// The label of a command the list of tools/command-labels does not have,
// or has otherwise than the toolbar shows it: its own short label (context
// RibbonLabel, CommandDef::shortLabel, set where the command is defined) or
// else its name, as its definition looks it up; a name made of a text and
// a part (`argument`, its %1) is looked up as both. A name made at run time
// from a table (the CAM operations, the primitives, the standard views,
// the Preferences pages) is no definition the scan reads.
struct CommandText {
  const char* command;
  Text text;
  Text argument;
};

const CommandText kCommandTexts[] = {
    // Own short labels.
    {"sketch.create", {"RibbonLabel", "Sketch"}, {}},
    {"solid.appearances", {"RibbonLabel", "Appearances"}, {}},
    {"solid.press_pull", {"RibbonLabel", "Press Pull"}, {}},
    {"solid.new_component", {"RibbonLabel", "Component"}, {}},
    {"inspect.section", {"RibbonLabel", "Section"}, {}},
    {"build.fasteners", {"RibbonLabel", "Fasteners"}, {}},
    {"build.joint", {"RibbonLabel", "Wood Joint"}, {}},
    {"make.print3d", {"RibbonLabel", "Send to Slicer"}, {}},
    {"make.cam_setup", {"RibbonLabel", "New Setup"}, {}},
    {"make.cam_roughing_3d", {"RibbonLabel", "3D Roughing"}, {}},
    {"make.cam_adaptive_3d", {"RibbonLabel", "3D Adaptive"}, {}},
    {"make.cam_turn_rough", {"RibbonLabel", "Turn Roughing"}, {}},
    {"sketch.auto_constrain", {"RibbonLabel", "Auto Constrain"}, {}},
    {"surface.offset_curve", {"RibbonLabel", "Offset Curve"}, {}},
    {"sheet.finger_joint", {"RibbonLabel", "Finger Joint"}, {}},
    // Names.
    {"solid.extrude", {"QObject", "Extrude"}, {}},
    {"solid.hole", {"QObject", "Hole"}, {}},
    {"solid.shell", {"QObject", "Shell"}, {}},
    {"solid.knurl", {"QObject", "Knurl"}, {}},
    {"solid.material", {"QObject", "Material"}, {}},
    {"surface.trim", {"QObject", "Trim"}, {}},
    {"surface.thicken", {"QObject", "Thicken"}, {}},
    {"sheet.face", {"QObject", "Face"}, {}},
    {"sheet.flange", {"QObject", "Flange"}, {}},
    {"sheet.bend", {"QObject", "Bend"}, {}},
    {"sheet.unfold", {"QObject", "Unfold"}, {}},
    {"assemble.constraint_one", {"QObject", "Constraint"}, {}},
    {"inspect.measure", {"QObject", "Measure"}, {}},
    {"build.profile", {"QObject", "Profile"}, {}},
    {"build.panel", {"QObject", "Panel"}, {}},
    {"build.wall", {"QObject", "Wall"}, {}},
    {"build.weld", {"QObject", "Weld"}, {}},
    {"build.length", {"QObject", "Length"}, {}},
    {"build.ends", {"QObject", "Ends"}, {}},
    {"make.printers", {"mitcad::MainWindow", "Printers…"}, {}},
    {"make.processes", {"mitcad::MainWindow", "Processes…"}, {}},
    {"make.dimension", {"mitcad::MainWindow", "Dimension"}, {}},
    {"make.note", {"RibbonLabel", "Add"}, {}},
    {"make.cam_generate", {"mitcad::MainWindow", "Generate"}, {}},
    {"make.cam_simulate", {"mitcad::MainWindow", "Simulate"}, {}},
    {"sketch.line", {"QObject", "Line"}, {}},
    {"sketch.point", {"QObject", "Point"}, {}},
    {"sketch.trim", {"QObject", "Trim"}, {}},
    {"sketch.offset", {"QObject", "Offset"}, {}},
    {"sketch.constraint.equal", {"QObject", "Equal"}, {}},
    {"drawing.edit_sheet", {"mitcad::MainWindow", "Sheet…"}, {}},
    {"drawing.dimension", {"DrawingTools", "Dimension"}, {}},
    {"drawing.text", {"DrawingTools", "Text"}, {}},
    {"drawing.note", {"DrawingTools", "Note"}, {}},
    {"file.print", {"mitcad::MainWindow", "Prin&t…"}, {}},
    {"view.render_environment", {"mitcad::ViewController", "Render Environment…"}, {}},
    // Names made from tables (mitcad#5039).
    {"make.cam_facing", {"mitcad::MainWindow", "Facing"}, {}},
    {"make.cam_chamfer_2d", {"mitcad::MainWindow", "2D Chamfer"}, {}},
    {"make.cam_pocket", {"mitcad::MainWindow", "Pocket"}, {}},
    {"make.cam_adaptive", {"mitcad::MainWindow", "Adaptive Clearing"}, {}},
    {"make.cam_rest", {"mitcad::MainWindow", "Rest Machining"}, {}},
    {"make.cam_raster_finish", {"mitcad::MainWindow", "Raster Finishing"}, {}},
    {"make.cam_waterline_finish", {"mitcad::MainWindow", "Waterline Finishing"}, {}},
    {"make.cam_horizontal_finish", {"mitcad::MainWindow", "Horizontal Finishing"}, {}},
    {"make.cam_round_finish", {"mitcad::MainWindow", "Round Finishing"}, {}},
    {"make.cam_deburr", {"mitcad::MainWindow", "Deburr"}, {}},
    {"make.cam_drill", {"mitcad::MainWindow", "Drill"}, {}},
    {"make.cam_trace", {"mitcad::MainWindow", "Trace"}, {}},
    {"make.cam_helical_bore", {"mitcad::MainWindow", "Helical Bore"}, {}},
    {"make.cam_turn_drill", {"mitcad::MainWindow", "Turn Drill"}, {}},
    {"make.cam_thread_mill", {"mitcad::MainWindow", "Thread Milling"}, {}},
    {"make.cam_turn_face", {"mitcad::MainWindow", "Turn Facing"}, {}},
    {"make.cam_turn_finish", {"mitcad::MainWindow", "Turn Finishing"}, {}},
    {"make.cam_turn_groove", {"mitcad::MainWindow", "Grooving"}, {}},
    {"make.cam_turn_part_off", {"mitcad::MainWindow", "Parting Off"}, {}},
    {"make.cam_turn_thread", {"mitcad::MainWindow", "Threading"}, {}},
    {"sketch.constraint.collinear", {"QObject", "Collinear"}, {}},
    {"sketch.constraint.concentric", {"QObject", "Concentric"}, {}},
    {"sketch.constraint.midpoint", {"QObject", "Midpoint"}, {}},
    {"sketch.constraint.smooth", {"QObject", "Curvature"}, {}},
    {"sketch.constraint.symmetric", {"QObject", "Symmetry"}, {}},
    {"sketch.insert_points", {"mitcad::MainWindow", "Insert Points"}, {}},
    {"sketch.insert_svg", {"mitcad::MainWindow", "Insert SVG"}, {}},
    {"solid.box", {"QObject", "Box"}, {}},
    {"solid.cylinder", {"QObject", "Cylinder"}, {}},
    {"solid.sphere", {"QObject", "Sphere"}, {}},
    {"solid.cone", {"QObject", "Cone"}, {}},
    {"solid.tube", {"QObject", "Tube"}, {}},
    {"solid.wing", {"QObject", "Wing"}, {}},
    {"solid.torus", {"QObject", "Torus"}, {}},
    {"view.front", {"View", "Front View"}, {}},
    {"view.back", {"View", "Back View"}, {}},
    {"view.left", {"View", "Left View"}, {}},
    {"view.right", {"View", "Right View"}, {}},
    {"view.top", {"View", "Top View"}, {}},
    {"view.bottom", {"View", "Bottom View"}, {}},
    {"view.iso", {"View", "Isometric View"}, {}},
    {"view.body_cycle_highlight", {"mitcad::MainWindow", "Highlight Only"}, {}},
    {"view.body_cycle_focused_see_through", {"mitcad::MainWindow", "Focused See-Through"}, {}},
    {"view.body_cycle_others_see_through", {"mitcad::MainWindow", "Others See-Through"}, {}},
    {"inspect.zebra", {"QObject", "Zebra"}, {}},
    {"inspect.curvature_map", {"QObject", "Curvature Map"}, {}},
    // Its short label of kEdgeNameLabels (RibbonLabels.cpp), which the
    // scan lists only for a command whose name it finds.
    {"inspect.isocurve_analysis", {"RibbonLabel", "Isocurve Analysis"}, {}},
    {"inspect.environment_map", {"QObject", "Environment Map"}, {}},
    {"drawing.export_pdf", {"mitcad::MainWindow", "PDF…"}, {}},
    {"drawing.export_svg", {"mitcad::MainWindow", "SVG…"}, {}},
    {"drawing.export_dxf", {"mitcad::MainWindow", "DXF…"}, {}},
    {"drawing.export_dwg", {"mitcad::MainWindow", "DWG…"}, {}},
    {"tools.preferences.general", {"mitcad::ViewController", "Preferences: %1"}, {"View", "General"}},
    {"tools.preferences.navigation", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Navigation"}},
    // No page since mitcad#5812: a hidden command, run by its id.
    {"tools.preferences.display", {"mitcad::ViewController", "Preferences"}, {}},
    {"tools.preferences.cache", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Cache"}},
    {"tools.preferences.cloud", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Git"}},
    {"tools.preferences.updates", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Updates"}},
    {"tools.preferences.print", {"mitcad::ViewController", "Preferences: %1"}, {"View", "3D Print"}},
    {"tools.preferences.diagnostics", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Diagnostics"}},
    {"tools.preferences.textures", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Textures"}},
    {"tools.preferences.agents", {"mitcad::ViewController", "Preferences: %1"}, {"View", "AI Assistants"}},
    {"tools.preferences.fonts", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Fonts"}},
    {"tools.preferences.sketch", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Sketch"}},
    {"tools.preferences.suppliers", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Suppliers"}},
    {"tools.preferences.assembly", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Assembly"}},
    {"tools.preferences.links", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Links"}},
    {"tools.preferences.sync", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Sync"}},
    // The Simulate workspace's supports, loads and thermal conditions, defined
    // from tables of types (mitcad#1335, MainWindowSimulate.cpp and
    // MainWindowSimulateThermal.cpp): their names, or the short labels of
    // kEdgeNameLabels (RibbonLabels.cpp) of those longer in some languages.
    {"simulate.fixed", {"mitcad::MainWindow", "Fixed"}, {}},
    {"simulate.frictionless", {"RibbonLabel", "Frictionless"}, {}},
    {"simulate.displacement", {"RibbonLabel", "Displacement"}, {}},
    {"simulate.pin", {"RibbonLabel", "Pin"}, {}},
    {"simulate.force", {"mitcad::MainWindow", "Force"}, {}},
    {"simulate.pressure", {"mitcad::MainWindow", "Pressure"}, {}},
    {"simulate.gravity", {"mitcad::MainWindow", "Gravity"}, {}},
    {"simulate.moment", {"mitcad::MainWindow", "Moment"}, {}},
    {"simulate.remote", {"RibbonLabel", "Remote Load"}, {}},
    {"simulate.bearing", {"RibbonLabel", "Bearing Load"}, {}},
    {"simulate.temperature", {"mitcad::MainWindow", "Temperature"}, {}},
    {"simulate.convection", {"mitcad::MainWindow", "Convection"}, {}},
    {"simulate.heat_flux", {"RibbonLabel", "Heat Flux"}, {}},
    {"simulate.heat_generation", {"mitcad::MainWindow", "Heat Generation"}, {}},
    {"simulate.radiation", {"RibbonLabel", "Radiation"}, {}},
    // The pages of mitcad#5812.
    {"tools.preferences.appearance", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Appearance"}},
    {"tools.preferences.view3d", {"mitcad::ViewController", "Preferences: %1"}, {"View", "3D View"}},
    {"tools.preferences.browser", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Browser and Timeline"}},
    {"tools.preferences.graphics", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Graphics"}},
    {"tools.preferences.design", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Design"}},
    {"tools.preferences.drawings", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Drawings"}},
    {"tools.preferences.extrude", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Extrude"}},
    {"tools.preferences.selection_card", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Selection card"}},
    {"tools.preferences.files", {"mitcad::ViewController", "Preferences: %1"}, {"View", "Files and Saving"}},
    // The Mode's Full (mitcad#5279): named by movementLevelName. Play and
    // Joints have short labels of the table (RibbonLabels.cpp).
    {"assemble.mode_full", {"mitcad::MovementLevels", "Full"}, {}},
    // The drawing Model tab's Drafting tab (mitcad#5348,
    // app/drawings/MainWindowDrafting.cpp).
    {"drafting.line", {"mitcad::MainWindow", "Line"}, {}},
    {"drafting.polyline", {"mitcad::MainWindow", "Polyline"}, {}},
    {"drafting.rectangle", {"mitcad::MainWindow", "Rectangle"}, {}},
    {"drafting.circle", {"mitcad::MainWindow", "Circle"}, {}},
    {"drafting.arc", {"mitcad::MainWindow", "Arc"}, {}},
    {"drafting.move", {"mitcad::MainWindow", "Move"}, {}},
    {"drafting.copy", {"mitcad::MainWindow", "Copy"}, {}},
    {"drafting.trim", {"mitcad::MainWindow", "Trim"}, {}},
    {"drafting.offset", {"mitcad::MainWindow", "Offset"}, {}},
    {"drafting.dim_linear", {"RibbonLabel", "Dimension"}, {}},
    {"drafting.leader", {"RibbonLabel", "Leader"}, {}},
    {"drafting.layer", {"mitcad::MainWindow", "Layer"}, {}},
    {"drafting.insert", {"RibbonLabel", "Insert"}, {}},
    {"drafting.block", {"RibbonLabel", "Create"}, {}},
    {"drafting.add_symbol", {"RibbonLabel", "Symbol"}, {}}, // mitcad#6225
    // Plot to Sheet in the Drafting tab's Output group (mitcad#5584).
    {"drafting.plot_to_sheet", {"RibbonLabel", "To Sheet"}, {}},
    // The rest of its commands, by their names (MainWindowDrafting.cpp).
    {"drafting.spline", {"mitcad::MainWindow", "Spline"}, {}},
    {"drafting.hatch", {"mitcad::MainWindow", "Hatch"}, {}},
    {"drafting.text", {"mitcad::MainWindow", "Text"}, {}},
    {"drafting.mtext", {"RibbonLabel", "Multiline"}, {}},
    {"drafting.rotate", {"mitcad::MainWindow", "Rotate"}, {}},
    {"drafting.scale", {"mitcad::MainWindow", "Scale"}, {}},
    {"drafting.mirror", {"RibbonLabel", "Mirror"}, {}},
    {"drafting.extend", {"mitcad::MainWindow", "Extend"}, {}},
    {"drafting.fillet", {"RibbonLabel", "Fillet"}, {}},
    {"drafting.erase", {"mitcad::MainWindow", "Erase"}, {}},
    {"drafting.dim_aligned", {"mitcad::MainWindow", "Aligned Dimension"}, {}},
    {"drafting.dim_angular", {"mitcad::MainWindow", "Angular Dimension"}, {}},
    {"drafting.dim_radius", {"mitcad::MainWindow", "Radius Dimension"}, {}},
    {"drafting.dim_diameter", {"mitcad::MainWindow", "Diameter Dimension"}, {}},
    {"drafting.dim_arc", {"mitcad::MainWindow", "Arc Length Dimension"}, {}},
    {"drafting.dim_ordinate", {"mitcad::MainWindow", "Ordinate Dimension"}, {}},
    {"drafting.dim_baseline", {"mitcad::MainWindow", "Baseline Dimension"}, {}},
    {"drafting.dim_continue", {"mitcad::MainWindow", "Continue Dimension"}, {}},
    {"drafting.mleader", {"RibbonLabel", "Multileader"}, {}},
    {"drafting.table", {"mitcad::MainWindow", "Table"}, {}},
    {"drafting.layoff", {"RibbonLabel", "Layer Off"}, {}},
    {"drafting.layfrz", {"RibbonLabel", "Freeze"}, {}},
    {"drafting.laylck", {"RibbonLabel", "Lock"}, {}},
    {"drafting.layulk", {"RibbonLabel", "Unlock"}, {}},
    {"drafting.laycur", {"mitcad::MainWindow", "Change to Current Layer"}, {}},
    {"drafting.laymrg", {"RibbonLabel", "Merge"}, {}},
    {"drafting.laydel", {"RibbonLabel", "Delete"}, {}},
    {"drafting.laythw", {"RibbonLabel", "Thaw All"}, {}},
    {"drafting.layon", {"mitcad::MainWindow", "Turn All Layers On"}, {}},
    // V-Carve Clearance's panel (mitcad#5844): a CAM operation's name from
    // the table.
    {"make.cam_v_carve_clearance", {"mitcad::MainWindow", "V-Carve Clearance"}, {}},
    // The Model tab's Sketch Mode (mitcad#5926, kSketchModeTools in
    // MainWindowDrafting.cpp).
    {"drafting.sketch_dimension", {"RibbonLabel", "Dimension"}, {}},
    {"drafting.constraint_coincident", {"mitcad::MainWindow", "Coincident"}, {}},
    {"drafting.constraint_horizontal", {"mitcad::MainWindow", "Horizontal"}, {}},
    {"drafting.constraint_vertical", {"mitcad::MainWindow", "Vertical"}, {}},
    {"drafting.constraint_tangent", {"mitcad::MainWindow", "Tangent"}, {}},
    {"drafting.constraint_equal", {"mitcad::MainWindow", "Equal"}, {}},
    {"drafting.constraint_parallel", {"mitcad::MainWindow", "Parallel"}, {}},
    {"drafting.constraint_perpendicular", {"mitcad::MainWindow", "Perpendicular"}, {}},
    {"drafting.constraint_fix", {"mitcad::MainWindow", "Fix"}, {}},
    {"drafting.constraint_concentric", {"mitcad::MainWindow", "Concentric"}, {}},
    {"drafting.constraint_collinear", {"mitcad::MainWindow", "Collinear"}, {}},
    {"drafting.constraint_symmetric", {"mitcad::MainWindow", "Symmetric"}, {}},
    {"drafting.delete_constraints", {"mitcad::MainWindow", "Delete Constraints"}, {}},
    // Quick Select's dialog in the Modify group's menu (mitcad#5453): its
    // own short label, the name's verb (the name was too wide in six
    // languages).
    {"drafting.qselect", {"RibbonLabel", "Select"}, {}},
};

// The buttons the code adds where the layout names an extra
// (Ribbon::addGroupExtras): the commands whose buttons they are, or whose
// entries in the group's menu a user can pin. The cut sheet's Close Drawing
// is Close Drawing's button with its short label; its Export group's DXF
// and SVG entries are commands (its Component Names on the LABEL Layer is
// a setting, not one a user can pin). The Select group's filter is a
// button of its own (kOwnButtons).
struct ExtraCommands {
  const char* extra;
  QStringList commands;
};

const ExtraCommands kExtraCommands[] = {
    {"cut_sheet.close", {QStringLiteral("drawing.close")}},
    {"cut_sheet.export", {QStringLiteral("drawing.export_dxf"), QStringLiteral("drawing.export_svg")}},
    // The Drafting tab's Current Layer (MainWindowDrafting.cpp): a choice,
    // no command; its short label is among kOwnButtons.
    {"drafting.layers", {}},
    {"solid.selection", {}},
    {"sketch.selection", {}},
    {"recent", {}},
    {"panels", {}},
    {"window", {}},
    {"about", {}},
    {"about_qt", {}},
};

// The buttons that are no command's: the Select group's filters (pinned
// in its row, their short labels in kRibbonActionShortLabel), and the
// Render workspace's own buttons (RenderWorkspace, through
// Ribbon::createContentButton): their short labels, else their names.
// The Select group's filters are whole in English too (kWholeInEnglish).
const Text kOwnButtons[] = {
    {"RibbonLabel", "Filters"}, {"RibbonLabel", "Filter"},
    {"mitcad::RenderWorkspace", "Pause"},  {"mitcad::RenderWorkspace", "Resume"},
    {"mitcad::RenderWorkspace", "GPU"},    {"mitcad::RenderWorkspace", "CPU"},
    {"mitcad::RenderWorkspace", "Body"},   {"mitcad::RenderWorkspace", "Face"},
    {"mitcad::RenderWorkspace", "Component"}, {"mitcad::RenderWorkspace", "Paint"},
    {"RibbonLabel", "Pick Up"},            {"RibbonLabel", "Add Light"},
    {"mitcad::RenderWorkspace", "Reset"},  {"RibbonLabel", "Save Shot"},
    {"mitcad::RenderWorkspace", "Update"}, {"RibbonLabel", "Look Through"},
    {"mitcad::RenderWorkspace", "Check"},  {"mitcad::RenderWorkspace", "Render All"},
    // The Drafting tab's Current Layer (mitcad#5618).
    {"RibbonLabel", "Current"},
};

// Own buttons whose English label is whole under the icon, as a table's
// short label is (mitcad#5574): the Select group's filters, which read
// "Selection Filt…" in the Solid tab.
const Text kWholeInEnglish[] = {
    {"RibbonLabel", "Filters"},
    {"RibbonLabel", "Filter"},
};

// Windows' interface font (Segoe UI, as the toolbar's labels are drawn
// there: "labels Segoe UI 0.85 Regular" in the Docked toolbar's log line),
// added from the system's font folder for the test's run; empty elsewhere,
// where the offscreen platform has the system's fonts.
QString interfaceFamily;

// The labels' font: the interface font at 9 pt (Linux's and Windows'
// size; Qt's offscreen platform of the tests says 12 pt), 0.85 of it at
// the default Icon and Text sizes (ribbonLabelFont in Ribbon.cpp). macOS'
// system font is 13 pt of 72 to the inch, the offscreen screen has its own
// resolution (mitcad#5196). Windows' font is measured at its design
// advances, as Linux's, not hinted to whole pixels at a whole pixel size
// (FreeType's default on Windows, narrower than the toolbar draws it).
QFont labelFont() {
#ifdef Q_OS_MACOS
  QFont font = QFontDatabase::systemFont(QFontDatabase::GeneralFont);
  const double points = 13.0 * 72.0 / QGuiApplication::primaryScreen()->logicalDotsPerInchY();
#else
  QFont font = QApplication::font();
  if (!interfaceFamily.isEmpty()) {
    font = QFont(interfaceFamily);
    font.setHintingPreference(QFont::PreferNoHinting);
  }
  const double points = 9.0;
#endif
  font.setPointSizeF(points * mitcad::ribbonLabelFontScale(100, 100));
  return font;
}

// That font's metrics, made once by the entry point: the font stays the
// same for the whole test, and every label of every language is measured.
std::optional<QFontMetrics> labelMetrics;

// The label whole within the room under an icon.
bool whole(const QString& label) {
  return labelMetrics->elidedText(label, Qt::ElideRight, mitcad::ribbonLabelWidthLimit(kFloatingIconPixels)) == label;
}

// The label whole under an icon of each layout, Floating and Docked
// (mitcad#5919), as shownButtonLabel elides it there.
bool wholeInBothLayouts(const QString& label) {
  for (const int icon : {kFloatingIconPixels, kDockedIconPixels}) {
    if (labelMetrics->elidedText(label, Qt::ElideRight, mitcad::ribbonLabelWidthLimit(icon)) != label) {
      return false;
    }
  }
  return true;
}

// Whether the languages are held to an English label: the ones that are
// whole on every platform. The shortest that Linux and Windows elide take 84
// px of macOS' font, where they are whole (mitcad#5196).
bool wholeEverywhere(const QString& english) {
#ifdef Q_OS_MACOS
  constexpr int kOtherPlatformsRoom = 83;
  return labelMetrics->horizontalAdvance(english) <= kOtherPlatformsRoom;
#else
  return whole(english);
#endif
}

// A text of a catalogue as a label looks it up: its context (empty: the
// table's short label of the command `table`), source and disambiguation,
// and its part (%1) if it has one.
struct Lookup {
  QString context;
  QByteArray source;
  QByteArray disambiguation;
  QString argumentContext;
  QByteArray argument;
  QString table;
};

// A label to check: what it is (for the message) and how it is looked up.
struct Label {
  QString what;
  Lookup lookup;
};

QString lookUp(const Label& label) {
  const Lookup& text = label.lookup;
  if (text.context.isEmpty()) {
    return mitcad::ribbonButtonLabel(QString(), mitcad::defaultShortLabel(text.table));
  }
  QString found = QCoreApplication::translate(text.context.toUtf8().constData(), text.source.constData(),
                                              text.disambiguation.isEmpty() ? nullptr
                                                                            : text.disambiguation.constData());
  if (!text.argumentContext.isEmpty()) {
    found = found.arg(
        QCoreApplication::translate(text.argumentContext.toUtf8().constData(), text.argument.constData()));
  }
  return mitcad::ribbonButtonLabel(QString(), found);
}

Lookup lookupOf(const Text& text, const Text& argument = {}) {
  Lookup made;
  made.context = QString::fromLatin1(text.context);
  made.source = QByteArray(text.source);
  if (argument.context != nullptr) {
    made.argumentContext = QString::fromLatin1(argument.context);
    made.argument = QByteArray(argument.source);
  }
  return made;
}

// A command's name and own short label as the list of tools/command-labels
// has them.
struct Listed {
  std::optional<Lookup> name;
  std::optional<Lookup> shortLabel;
};

#ifdef MITCAD_TEST_COMMAND_LABELS
QString unescaped(const QString& field) {
  QString text;
  for (int i = 0; i < field.size(); ++i) {
    if (field.at(i) == QLatin1Char('\\') && i + 1 < field.size()) {
      const QChar next = field.at(++i);
      text.append(next == QLatin1Char('t') ? QChar(QLatin1Char('\t'))
                  : next == QLatin1Char('n') ? QChar(QLatin1Char('\n'))
                                             : next);
    } else {
      text.append(field.at(i));
    }
  }
  return text;
}
#endif

// The list: a line per command, its id, its name's context, source and
// disambiguation and its own short label's (empty without one).
std::map<QString, Listed> listedCommands() {
  std::map<QString, Listed> listed;
#ifdef MITCAD_TEST_COMMAND_LABELS
  QFile file(QStringLiteral(MITCAD_TEST_COMMAND_LABELS));
  check(file.open(QIODevice::ReadOnly), QStringLiteral("the list of the commands' labels loads"));
  const QStringList lines = QString::fromUtf8(file.readAll()).split(QLatin1Char('\n'), Qt::SkipEmptyParts);
  for (const QString& line : lines) {
    const QStringList fields = line.split(QLatin1Char('\t'));
    if (fields.size() != 7) {
      check(false, QStringLiteral("the list's line \"%1\" has seven fields").arg(line));
      continue;
    }
    const auto lookup = [&fields](int at) -> std::optional<Lookup> {
      if (fields.at(at + 1).isEmpty()) {
        return std::nullopt;
      }
      Lookup made;
      made.context = unescaped(fields.at(at));
      made.source = unescaped(fields.at(at + 1)).toUtf8();
      made.disambiguation = unescaped(fields.at(at + 2)).toUtf8();
      return made;
    };
    listed[fields.at(0)] = {lookup(1), lookup(4)};
  }
  check(listed.size() > 500, QStringLiteral("the list has the commands (%1 found)").arg(listed.size()));
#endif
  return listed;
}

// A command's label as the toolbar takes it (shortLabelOf in Ribbon.cpp):
// its own short label, else the table's, else its name; none when neither
// list knows it.
std::optional<Lookup> commandLabel(const QString& id, const std::map<QString, Listed>& listed,
                                   const QStringList& shortIds) {
  const CommandText* known = nullptr;
  for (const CommandText& entry : kCommandTexts) {
    if (id == QLatin1String(entry.command)) {
      known = &entry;
    }
  }
  const auto found = listed.find(id);
  if (found != listed.end() && found->second.shortLabel) {
    return found->second.shortLabel;
  }
  if (known != nullptr && QLatin1String(known->text.context) == QLatin1String("RibbonLabel")) {
    return lookupOf(known->text);
  }
  if (shortIds.contains(id)) {
    Lookup table;
    table.table = id;
    return table;
  }
  if (known != nullptr) {
    return lookupOf(known->text, known->argument);
  }
  if (found != listed.end() && found->second.name) {
    return found->second.name;
  }
  return std::nullopt;
}

// The application's default layout.
mitcad::CommandLayout defaultLayout() {
  QFile file(QStringLiteral(":/layout/default.json"));
  check(file.open(QIODevice::ReadOnly), QStringLiteral("the default layout loads"));
  QString error;
  const mitcad::CommandLayout layout =
      mitcad::CommandLayout::fromJson(QJsonDocument::fromJson(file.readAll()).object(), &error);
  check(error.isEmpty(), QStringLiteral("the default layout reads: %1").arg(error));
  return layout;
}

// Every label to check, in English (no catalogue installed): every
// command's, the table's short labels, the extras' and the own buttons'.
std::vector<Label> labels(const mitcad::CommandLayout& layout) {
  std::vector<Label> all;
  const QStringList shortIds = mitcad::shortLabelIds();
  for (const QString& id : shortIds) {
    Lookup table;
    table.table = id;
    all.push_back({id, table});
  }
  QStringList commands = layout.placedCommands() + layout.unplaced + layout.optional;
  commands.removeDuplicates();
  check(commands.size() > 600, QStringLiteral("the default layout has its commands (%1 found)").arg(commands.size()));
  const std::map<QString, Listed> listed = listedCommands();
  for (const QString& id : std::as_const(commands)) {
    // The test driver's own commands (test.*) are none of the user's.
    if (id.startsWith(QLatin1String("test.")) || shortIds.contains(id)) {
      continue;
    }
    const std::optional<Lookup> label = commandLabel(id, listed, shortIds);
#ifdef MITCAD_TEST_COMMAND_LABELS
    check(label.has_value(),
          QStringLiteral("%1: a command whose label the test knows (tools/command-labels does not read its "
                         "definition: add it to kCommandTexts)")
              .arg(id));
#endif
    if (label) {
      all.push_back({id, *label});
    }
  }
  for (const QString& extra : layout.extraKeys()) {
    const ExtraCommands* known = nullptr;
    for (const ExtraCommands& entry : kExtraCommands) {
      if (extra == QLatin1String(entry.extra)) {
        known = &entry;
      }
    }
    check(known != nullptr, QStringLiteral("%1: an extra whose buttons the test knows (kExtraCommands)").arg(extra));
    if (known == nullptr) {
      continue;
    }
    for (const QString& id : known->commands) {
      const std::optional<Lookup> label = commandLabel(id, listed, shortIds);
      if (label) {
        all.push_back({QStringLiteral("the extra %1's %2").arg(extra, id), *label});
      }
    }
  }
  for (const Text& text : kOwnButtons) {
    all.push_back({QStringLiteral("the button %1").arg(QString::fromUtf8(text.source)), lookupOf(text)});
  }
  return all;
}

// Add Annotation…'s label (make.note, mitcad#5919) and the Annotations
// window's (view.annotations) beside it in the Make tabs' Annotate group:
// each whole in both layouts and the two apart, so that the group does not
// read as one command twice. `code` names the language for the message.
void annotateGroupTests(const QString& code, const std::vector<Label>& all) {
  Lookup annotationsTable;
  annotationsTable.table = QStringLiteral("view.annotations");
  const QString annotations = lookUp({QString(), annotationsTable});
  for (const Label& entry : all) {
    if (entry.what != QLatin1String("make.note")) {
      continue;
    }
    const QString add = lookUp(entry);
    check(!add.isEmpty() && wholeInBothLayouts(add),
          QStringLiteral("%1: Add Annotation…'s label \"%2\" is whole under its icon, Floating and Docked")
              .arg(code, add));
    check(!annotations.isEmpty() && wholeInBothLayouts(annotations),
          QStringLiteral("%1: the Annotations window's label \"%2\" is whole under its icon, Floating and Docked")
              .arg(code, annotations));
    check(add.compare(annotations, Qt::CaseInsensitive) != 0,
          QStringLiteral("%1: Add Annotation…'s label and the Annotations window's differ (both \"%2\")")
              .arg(code, add));
  }
}

// The labels of the CNC tab's commands but Round Finishing's (mitcad#6279).
std::vector<Label> otherCncLabels(const mitcad::CommandLayout& layout, const std::vector<Label>& all) {
  std::vector<Label> others;
  for (const Label& entry : all) {
    if (entry.what != QLatin1String("make.cam_round_finish") &&
        !layout.placesOf(entry.what).filter(QStringLiteral("MAKE_CNC/")).isEmpty()) {
      others.push_back(entry);
    }
  }
  check(others.size() > 20, QStringLiteral("the CNC tab's other labels are found (%1)").arg(others.size()));
  return others;
}

// Round Finishing's caption, one word of its name (mitcad#6279), is no
// other command's label on the CNC tab. `code` names the language for the
// message.
void roundFinishingTests(const QString& code, const std::vector<Label>& others) {
  Lookup table;
  table.table = QStringLiteral("make.cam_round_finish");
  const QString caption = lookUp({QString(), table});
  check(!caption.isEmpty(), QStringLiteral("%1: Round Finishing has a caption").arg(code));
  for (const Label& entry : others) {
    check(lookUp(entry).compare(caption, Qt::CaseInsensitive) != 0,
          QStringLiteral("%1: Round Finishing's caption \"%2\" is not %3's too").arg(code, caption, entry.what));
  }
}

// The labels of the DRAWING tab's commands (mitcad#6451) and of a drawing
// sketch's own tools, which stand in for them on the SKETCH tab
// (mitcad#6869), in the order of `all`.
std::vector<Label> drawingTabLabels(const mitcad::CommandLayout& layout, const std::vector<Label>& all) {
  std::vector<Label> drawing;
  for (const Label& entry : all) {
    for (const QString& place : layout.placesOf(entry.what)) {
      if (place.startsWith(QLatin1String("DRAWING/")) || entry.what.startsWith(QLatin1String("drawing.sketch_"))) {
        drawing.push_back(entry);
        break;
      }
    }
  }
#ifdef MITCAD_TEST_COMMAND_LABELS
  check(drawing.size() > 60, QStringLiteral("the Drawing tab's labels are found (%1)").arg(drawing.size()));
#endif
  return drawing;
}

// No two commands of the Drawing tab have the same caption (mitcad#6451:
// a sketch tool read as the drawing's own tool does, under the same icon,
// in twelve languages). `code` names the language for the message.
void drawingTabTests(const QString& code, const std::vector<Label>& drawing) {
  std::map<QString, QString> commands;
  for (const Label& entry : drawing) {
    const QString caption = lookUp(entry);
    const auto [found, added] = commands.emplace(caption.toCaseFolded(), entry.what);
    check(added, QStringLiteral("%1: %2's caption \"%3\" is not %4's too on the Drawing tab")
                     .arg(code, entry.what, caption, found->second));
  }
}

// The drafting labels of mitcad#6414, the captions mitcad#6451 told apart
// and the Simulate workspace's six: whole with a tenth of the room to
// spare, so that another platform's wider interface font does not elide
// them.
const char* const kRoomyLabels[] = {
    "drawing.plot_style_tables", "drawing.sketch_line_type", "drawing.sketch_delete",
    "drafting.sketch_mode",      "drafting.constraint_horizontal", "drafting.constraint_vertical",
    "simulate.thermal_settings", "simulate.heat_generation",
    "simulate.nonlinear_settings", "simulate.topology_settings",
    "simulate.load_displacement", "simulate.temperature_history",
    "drawing.projected_view",    "drawing.sketch_hatch",
};

// Each of kRoomyLabels within nine tenths of the room. `code` names the
// language for the message. macOS's room is measured for its own wider font
// (ribbonLabelWidthLimit): there the labels are whole (languageTests), the
// spare tenth is not asked.
void roomyLabelTests(const QString& code) {
#ifndef Q_OS_MACOS
  const int room = mitcad::ribbonLabelWidthLimit(kFloatingIconPixels);
  for (const char* command : kRoomyLabels) {
    Lookup table;
    table.table = QString::fromLatin1(command);
    const QString label = lookUp({QString(), table});
    const int width = labelMetrics->horizontalAdvance(label);
    check(!label.isEmpty() && width * 10 <= room * 9,
          QStringLiteral("%1: %2's label \"%3\" leaves a tenth of its room free (%4 px of %5)")
              .arg(code, table.table, label)
              .arg(width)
              .arg(room));
  }
#else
  (void)code;
  (void)kRoomyLabels;
#endif
}

// Search Symbols' caption in a sketch and in a drawing (mitcad#6444: it read
// Find Symbol): one or two words of the command's label, whole in both
// layouts, and no other symbol command's caption.
void symbolSearchTests() {
  const auto captionOf = [](const QString& id) {
    Lookup table;
    table.table = id;
    return lookUp({QString(), table});
  };
  const QStringList words{QStringLiteral("Search"), QStringLiteral("Symbols")}; // MainWindowSymbols.cpp
  for (const QString& mode : {QStringLiteral("sketch"), QStringLiteral("drafting")}) {
    const QString id = mode + QStringLiteral(".symbol_search");
    const QString caption = captionOf(id);
    bool ofTheLabel = !caption.isEmpty();
    for (const QString& word : caption.split(QLatin1Char(' '))) {
      ofTheLabel = ofTheLabel && words.contains(word);
    }
    check(ofTheLabel, QStringLiteral("en: %1's caption \"%2\" is made of the label's words").arg(id, caption));
    check(wholeInBothLayouts(caption),
          QStringLiteral("en: %1's caption \"%2\" is whole under its icon, Floating and Docked").arg(id, caption));
    for (const QString& other : {QStringLiteral(".export_symbol"), QStringLiteral(".update_symbol")}) {
      check(captionOf(mode + other) != caption,
            QStringLiteral("en: %1's caption \"%2\" is not %3's too").arg(id, caption, mode + other));
    }
  }
}

// The labels of the 3D Print tab's commands but Print Appearance's.
std::vector<Label> otherPrintLabels(const mitcad::CommandLayout& layout, const std::vector<Label>& all) {
  std::vector<Label> others;
  for (const Label& entry : all) {
    if (entry.what != QLatin1String("make.print_appearance") &&
        !layout.placesOf(entry.what).filter(QStringLiteral("MAKE_PRINT/")).isEmpty()) {
      others.push_back(entry);
    }
  }
#ifdef MITCAD_TEST_COMMAND_LABELS
  check(others.size() > 12, QStringLiteral("the 3D Print tab's other labels are found (%1)").arg(others.size()));
#endif
  return others;
}

// Print Appearance's caption (mitcad#6519: it read Relief): in English one
// or two words of the command's label; in every language whole in both
// layouts and no other command's label on the 3D Print tab. `code` names
// the language for the message.
void printAppearanceTests(const QString& code, const std::vector<Label>& others) {
  Lookup table;
  table.table = QStringLiteral("make.print_appearance");
  const QString caption = lookUp({QString(), table});
  if (code == QLatin1String("en")) {
    const QStringList words{QStringLiteral("Print"), QStringLiteral("Appearance")}; // MainWindowPrintAppearance.cpp
    bool ofTheLabel = !caption.isEmpty();
    for (const QString& word : caption.split(QLatin1Char(' '))) {
      ofTheLabel = ofTheLabel && words.contains(word);
    }
    check(ofTheLabel, QStringLiteral("en: Print Appearance's caption \"%1\" is made of the label's words").arg(caption));
  }
  check(!caption.isEmpty() && wholeInBothLayouts(caption),
        QStringLiteral("%1: Print Appearance's caption \"%2\" is whole under its icon, Floating and Docked")
            .arg(code, caption));
  for (const Label& entry : others) {
    check(lookUp(entry).compare(caption, Qt::CaseInsensitive) != 0,
          QStringLiteral("%1: Print Appearance's caption \"%2\" is not %3's too").arg(code, caption, entry.what));
  }
}

// The labels of the installed catalogue (code) against their English
// labels, those `held` that are whole in English (wholeEverywhere).
void languageTests(const QString& code, const std::vector<Label>& all, const QStringList& english,
                   const std::vector<bool>& held) {
  const int room = mitcad::ribbonLabelWidthLimit(kFloatingIconPixels);
  for (std::size_t i = 0; i < all.size(); ++i) {
    if (!held[i]) {
      continue;
    }
    const QString label = lookUp(all[i]);
    const QString source = english.at(static_cast<int>(i));
    check(!label.isEmpty() && whole(label),
          QStringLiteral("%1: %2's label \"%3\" is whole under its icon (%4 px of %5), as \"%6\" is in English")
              .arg(code, all[i].what, label)
              .arg(labelMetrics->horizontalAdvance(label))
              .arg(room)
              .arg(source));
  }
  // The sheet-metal Bead is not the Rib (mitcad#4842: one name for both
  // in Lithuanian).
  const QString bead = QCoreApplication::translate("QObject", "Bead");
  check(bead != QCoreApplication::translate("QObject", "Rib"),
        QStringLiteral("%1: Bead and Rib have names of their own (\"%2\")").arg(code, bead));
  // Irish End Cap's label follows the command's name (mitcad#5039, after
  // mitcad#4876 renamed it).
  if (code == QLatin1String("ga")) {
    check(QCoreApplication::translate("RibbonLabel", "End Cap") == QCoreApplication::translate("QObject", "End Cap"),
          QStringLiteral("ga: End Cap's label \"%1\" is its name \"%2\"")
              .arg(QCoreApplication::translate("RibbonLabel", "End Cap"),
                   QCoreApplication::translate("QObject", "End Cap")));
  }
}

#endif

} // namespace

int ribbonLabelFitTests() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  failures = 0;
  interfaceFamily.clear();
#ifdef Q_OS_WIN
  const QString windows = QDir::fromNativeSeparators(qEnvironmentVariable("SystemRoot", QStringLiteral("C:/Windows")));
  const QString segoe = QDir(windows).filePath(QStringLiteral("Fonts/segoeui.ttf"));
  const int segoeId = QFontDatabase::addApplicationFont(segoe);
  const QStringList segoeFamilies = segoeId >= 0 ? QFontDatabase::applicationFontFamilies(segoeId) : QStringList();
  check(!segoeFamilies.isEmpty(), QStringLiteral("Windows' interface font loads from %1").arg(segoe));
  if (segoeFamilies.isEmpty()) {
    return failures;
  }
  interfaceFamily = segoeFamilies.first();
#endif
  labelMetrics.emplace(labelFont());
  const mitcad::CommandLayout layout = defaultLayout();
  const std::vector<Label> all = labels(layout);
  QStringList english;
  for (const Label& label : all) {
    english.append(lookUp(label));
  }
  // English's own labels: none empty; those not whole are left to the
  // languages (none of them is checked).
  for (std::size_t i = 0; i < all.size(); ++i) {
    check(!english.at(static_cast<int>(i)).isEmpty(), QStringLiteral("en: %1 has a label").arg(all[i].what));
    // A short label of the table is whole in English (a name too long
    // there is shortened in English too).
    if (!all[i].lookup.table.isEmpty()) {
      check(whole(english.at(static_cast<int>(i))),
            QStringLiteral("en: %1's short label \"%2\" is whole under its icon (%3 px of %4)")
                .arg(all[i].what, english.at(static_cast<int>(i)))
                .arg(labelMetrics->horizontalAdvance(english.at(static_cast<int>(i))))
                .arg(mitcad::ribbonLabelWidthLimit(kFloatingIconPixels)));
    }
  }
  // The Select group's filters whole in English (mitcad#5574).
  for (const Text& text : kWholeInEnglish) {
    const QString label = lookUp({QString(), lookupOf(text)});
    check(!label.isEmpty() && whole(label),
          QStringLiteral("en: the Select group's button \"%1\" is whole under its icon (%2 px of %3)")
              .arg(label)
              .arg(labelMetrics->horizontalAdvance(label))
              .arg(mitcad::ribbonLabelWidthLimit(kFloatingIconPixels)));
  }
  // The Annotations window's button reads Annotations, apart from the
  // Annotate group's other buttons beside it (mitcad#5574: it read Notes
  // beside Note; Add Annotation… reads Add since mitcad#5919).
  Lookup annotationsTable;
  annotationsTable.table = QStringLiteral("view.annotations");
  const QString annotations = lookUp({QString(), annotationsTable});
  check(annotations == QStringLiteral("Annotations"),
        QStringLiteral("en: the Annotations window's button reads Annotations (\"%1\")").arg(annotations));
  // Add Annotation… (mitcad#5780, was Note) under its icon: Add
  // (mitcad#5919), a word of its own name, not the group's name Annotate;
  // whole in the Floating and the Docked layout and another word than the
  // Annotations window's button beside it in the Annotate group.
  bool addAnnotationListed = false;
  for (std::size_t i = 0; i < all.size(); ++i) {
    if (all[i].what != QLatin1String("make.note")) {
      continue;
    }
    addAnnotationListed = true;
    const QString label = english.at(static_cast<int>(i));
    check(label == QStringLiteral("Add") && wholeInBothLayouts(label) && label != annotations,
          QStringLiteral("en: Add Annotation…'s button reads Add, whole in both layouts and apart from \"%1\" (\"%2\")")
              .arg(annotations, label));
  }
  annotateGroupTests(QStringLiteral("en"), all);
  roomyLabelTests(QStringLiteral("en"));
  const std::vector<Label> cncLabels = otherCncLabels(layout, all);
  roundFinishingTests(QStringLiteral("en"), cncLabels);
  symbolSearchTests();
  const std::vector<Label> printLabels = otherPrintLabels(layout, all);
  printAppearanceTests(QStringLiteral("en"), printLabels);
  const std::vector<Label> drawingLabels = drawingTabLabels(layout, all);
  drawingTabTests(QStringLiteral("en"), drawingLabels);
#ifdef MITCAD_TEST_COMMAND_LABELS
  check(addAnnotationListed, QStringLiteral("en: Add Annotation… (make.note) has a label"));
#else
  (void)addAnnotationListed;
#endif
  // Which labels the languages are held to: the same for each of them.
  std::vector<bool> held;
  for (const QString& label : std::as_const(english)) {
    held.push_back(wholeEverywhere(label));
  }
  const QDir folder(QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR));
  const QStringList codes = mitcad::tests::languageCodes();
  check(!codes.isEmpty(), QStringLiteral("languages.txt lists the languages"));
  for (const QString& code : codes) {
    QTranslator translator;
    if (!translator.load(folder.filePath(QStringLiteral("mitcad_%1.qm").arg(code)))) {
      check(false, QStringLiteral("%1: the catalogue loads").arg(code));
      continue;
    }
    QCoreApplication::installTranslator(&translator);
    languageTests(code, all, english, held);
    annotateGroupTests(code, all);
    roomyLabelTests(code);
    roundFinishingTests(code, cncLabels);
    drawingTabTests(code, drawingLabels);
    printAppearanceTests(code, printLabels);
    QCoreApplication::removeTranslator(&translator);
  }
  labelMetrics.reset();
#ifdef Q_OS_WIN
  // The later tests see the platform's fonts as before.
  check(QFontDatabase::removeApplicationFont(segoeId),
        QStringLiteral("Windows' interface font is removed again"));
  interfaceFamily.clear();
#endif
  return failures;
#else
  std::fprintf(stderr, "ribbon_label_fit.cpp: note: the build has no catalogues; nothing to check\n");
  return 0;
#endif
}

MITCAD_UNIT_TEST(ribbonLabelFitTests);
