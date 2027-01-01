// SPDX-License-Identifier: MIT
// The command layout (mitcad#1951): the shipped default reads without a
// problem and places each command once per place; the user's layer moves,
// hides, adds, switches buttons and orders, and is kept as a difference; a
// command shows in two groups; an unknown id is dropped with a log line and
// an alias becomes its command; a malformed user layer falls back to the
// default with a notice. The layout is read and validated at the start and
// again only when it changes: asking it (as a menu, a group's menu, a tab or
// the command search does) reads nothing (the load counter). An earlier version's toolbar pins move
// into the user layer once. A repeat (mitcad#1975: a command's second place, marked "repeat") is
// never the command's home while it has another place. The tabs the user hid and
// Reset Toolbar of one tab (mitcad#1975) are kept in the same layer. A layer
// saved under the Sheet Parts tab's earlier key (SHEET METAL, mitcad#2602) is
// read under its key now. A layer saved while the Assemble group was on the
// Solid tab keeps its changes of the group on the Assembly tab (mitcad#2690),
// and on the Solid tab, whose Assemble group is back (mitcad#2859). What the
// user did with Motion Study in the Assemble groups goes with it to the
// Inspect groups once (mitcad#7585).
#include "UnitTests.hpp"
#include "framework/CommandLayout.hpp"
#include "framework/Unfinished.hpp"

#include <algorithm>
#include <cstdio>
#include <initializer_list>
#include <utility>

#include <QByteArray>
#include <QCoreApplication>
#include <QFile>
#include <QHash>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QtLogging>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "command_layout.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace unfinished = mitcad::unfinished;
using mitcad::CommandLayout;
using mitcad::CommandLayoutStore;
using mitcad::LayoutChange;
using mitcad::LayoutEntry;
using mitcad::LayoutUserLayer;

// The log lines (the dropped ids).
QStringList logged;
void collect(QtMsgType, const QMessageLogContext&, const QString& message) { logged.append(message); }

// The command ids of a place, in order, submenus' inline.
QStringList idsOf(const std::vector<LayoutEntry>* entries) {
  QStringList ids;
  if (entries == nullptr) {
    return ids;
  }
  for (const LayoutEntry& entry : *entries) {
    if (entry.kind == LayoutEntry::Kind::Command) {
      ids.append(entry.id);
    } else if (entry.kind == LayoutEntry::Kind::Submenu) {
      ids += idsOf(&entry.entries);
    }
  }
  return ids;
}

bool hasButton(const std::vector<LayoutEntry>* entries, const QString& id) {
  if (entries == nullptr) {
    return false;
  }
  for (const LayoutEntry& entry : *entries) {
    if (entry.kind == LayoutEntry::Kind::Command && entry.id == id) {
      return entry.button;
    }
  }
  return false;
}

const char* const kSmallLayout = R"({
  "version": 1,
  "tabs": [
    {"tab": "SOLID", "groups": [
      {"group": "CREATE", "entries": [{"command": "solid.extrude", "button": true}, "solid.sweep", "-",
        {"submenu": "Pattern", "entries": ["solid.rectangular_pattern", "solid.circular_pattern"]}, "solid.loft"]},
      {"group": "MODIFY", "entries": [{"command": "solid.fillet", "button": true}, "solid.shell", "solid.gone",
        "solid.render"]},
      {"group": "SELECT", "entries": [{"extra": "solid.selection"}]}]}],
  "menus": [{"menu": "FILE", "entries": ["file.open", "-", "file.old_save"]}],
  "unplaced": ["solid.hidden_tool"],
  "optional": ["solid.render"]
})";

QString writeLayout(const QTemporaryDir& directory) {
  const QString path = directory.filePath(QStringLiteral("default.json"));
  QFile file(path);
  if (file.open(QIODevice::WriteOnly | QIODevice::Truncate)) {
    file.write(kSmallLayout);
  }
  return path;
}

void shippedDefaultTests() {
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  QJsonParseError parse;
  const QJsonDocument document = QJsonDocument::fromJson(file.readAll(), &parse);
  CHECK(parse.error == QJsonParseError::NoError);
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(document.object(), &error);
  CHECK(error.isEmpty());
  // The tabs and their groups as the toolbar had them in code.
  QStringList tabs;
  for (const mitcad::LayoutTab& tab : layout.tabs) {
    tabs.append(tab.key);
  }
  // The tabs of mitcad#1975: Surface and Sheet Parts (Sheet Metal until
  // mitcad#2602) after Solid, Manage after Make's; the Make tab split into
  // 3D Print, Laser and CNC (the owner, 18.11.2026); the Render workspace's
  // tab last (mitcad#1990); Assembly after Sheet Parts (mitcad#2690); Mesh
  // after Surface (mitcad#5250, tests/mesh_tab.cpp); the Simulate
  // workspace's study types after Build (mitcad#1335, mitcad#5712); a
  // drawing's Model tab's DRAFTING after CUT SHEET (mitcad#5348), its
  // SKETCH MODE after it (mitcad#5926).
  CHECK(tabs == (QStringList{QStringLiteral("START"), QStringLiteral("SOLID"), QStringLiteral("SURFACE"),
                             QStringLiteral("MESH"), QStringLiteral("SHEET PARTS"), QStringLiteral("ASSEMBLY"), QStringLiteral("BUILD"),
                             QStringLiteral("SIMULATE_STATIC"), QStringLiteral("SIMULATE_MODAL"),
                             QStringLiteral("SIMULATE_BUCKLING"), QStringLiteral("SIMULATE_THERMAL"),
                             QStringLiteral("SIMULATE_THERMAL_STRESS"), QStringLiteral("SIMULATE_NONLINEAR"),
                             QStringLiteral("SIMULATE_FATIGUE"), QStringLiteral("SIMULATE_DROP"),
                             QStringLiteral("SIMULATE_VIBRATION"),
                             QStringLiteral("SIMULATE_TOPOLOGY"),
                             QStringLiteral("SIMULATE_PRINT_STRENGTH"),
                             QStringLiteral("SIMULATE_AERODYNAMICS"), QStringLiteral("SIMULATE_PROPELLER"),
                             QStringLiteral("SIMULATE_WIND_TURBINE"), QStringLiteral("SIMULATE_FAN"),
                             QStringLiteral("SIMULATE_PUMP"), QStringLiteral("SIMULATE_AIRFLOW"),
                             QStringLiteral("SIMULATE_LOUDSPEAKER"),
                             QStringLiteral("MAKE_PRINT"), QStringLiteral("MAKE_LASER"), QStringLiteral("MAKE_SAW"),
                             QStringLiteral("MAKE_CNC"),
                             QStringLiteral("MANAGE"), QStringLiteral("SKETCH"), QStringLiteral("DRAWING"),
                             QStringLiteral("CUT SHEET"), QStringLiteral("DRAFTING"), QStringLiteral("SKETCH MODE"),
                             QStringLiteral("RENDER")}));
  // The Model tab's groups (mitcad#5348): Draw, Modify, Annotate, Layers and
  // Blocks after Close Drawing; Close Drawing and Write Block… are the
  // DRAWING tab's, repeated, so that their home stays there. Output last,
  // with Plot to Sheet (mitcad#5584).
  {
    QStringList groups;
    for (const mitcad::LayoutTab& tab : layout.tabs) {
      if (tab.key == QStringLiteral("DRAFTING")) {
        for (const mitcad::LayoutGroup& group : tab.groups) {
          groups.append(group.key);
        }
      }
    }
    CHECK(groups == (QStringList{QStringLiteral("CLOSE DRAWING"), QStringLiteral("DRAW"), QStringLiteral("MODIFY"),
                                 QStringLiteral("ANNOTATE"), QStringLiteral("LAYERS"), QStringLiteral("BLOCKS"),
                                 QStringLiteral("OUTPUT")}));
    CHECK(layout.home(QStringLiteral("drawing.close")).tab == QStringLiteral("DRAWING"));
    CHECK(layout.home(QStringLiteral("drawing.write_block")).tab == QStringLiteral("DRAWING"));
    CHECK(layout.home(QStringLiteral("drafting.line")).tab == QStringLiteral("DRAFTING"));
    CHECK(layout.home(QStringLiteral("drafting.plot_to_sheet")).tab == QStringLiteral("DRAFTING"));
    CHECK(layout.home(QStringLiteral("drawing.model_space_view")).tab == QStringLiteral("DRAWING"));
  }
  // The Model tab's Sketch Mode (mitcad#5926): its button in DRAFTING's
  // Draw group; its tab's groups as the Design sketch's (Create, Modify,
  // Constraints, Finish Sketch last), the drawing and modify tools the
  // DRAFTING tab's repeated, so that their homes stay there.
  {
    QStringList groups;
    for (const mitcad::LayoutGroup& group : layout.tab(QStringLiteral("SKETCH MODE"))->groups) {
      groups.append(group.key);
    }
    CHECK(groups == (QStringList{QStringLiteral("CREATE"), QStringLiteral("MODIFY"), QStringLiteral("CONSTRAINTS"),
                                 QStringLiteral("FINISH SKETCH")}));
    CHECK(layout.home(QStringLiteral("drafting.sketch_mode")).tab == QStringLiteral("DRAFTING"));
    CHECK(layout.home(QStringLiteral("drafting.sketch_mode")).group == QStringLiteral("DRAW"));
    CHECK(layout.home(QStringLiteral("drafting.sketch_dimension")).tab == QStringLiteral("SKETCH MODE"));
    CHECK(layout.home(QStringLiteral("drafting.constraint_coincident")).tab == QStringLiteral("SKETCH MODE"));
    CHECK(layout.home(QStringLiteral("drafting.sketch_finish")).group == QStringLiteral("FINISH SKETCH"));
  }
  // The Assemble group on the Assembly tab (mitcad#2690, GitHub #773),
  // laid out wide there (mitcad#2859): its main commands buttons, the rest
  // in its menu; then Insert, the components put in from files and
  // libraries; the Solid tab's Create menu has no New Component. On Solid
  // the group as in 0.77, after Modify, on by default again (mitcad#2859,
  // GitHub #910).
  CHECK(layout.group(QStringLiteral("SOLID"), QStringLiteral("ASSEMBLE")) != nullptr);
  const mitcad::LayoutGroup* assemble = layout.group(QStringLiteral("ASSEMBLY"), QStringLiteral("ASSEMBLE"));
  QStringList assembly;
  for (const mitcad::LayoutGroup& group : layout.tab(QStringLiteral("ASSEMBLY"))->groups) {
    assembly << group.key;
  }
  CHECK(assembly == (QStringList{QStringLiteral("ASSEMBLE"), QStringLiteral("INSPECT"), QStringLiteral("INSERT"),
                                 QStringLiteral("SELECT")}));
  if (assemble != nullptr) {
    QStringList buttons;
    for (const LayoutEntry& entry : assemble->entries) {
      if (entry.kind == LayoutEntry::Kind::Command && entry.button) {
        buttons << entry.id;
      }
    }
    CHECK(buttons == (QStringList{QStringLiteral("solid.new_component"), QStringLiteral("assemble.joint"),
                                  QStringLiteral("assemble.as_built_joint"), QStringLiteral("assemble.joint_origin"),
                                  QStringLiteral("assemble.rigid_group"), QStringLiteral("assemble.constraint_one"),
                                  QStringLiteral("assemble.drive_joint"), QStringLiteral("assemble.animate_joint"),
                                  QStringLiteral("assemble.explode"), QStringLiteral("assemble.mode")}));
    const QStringList ids = idsOf(&assemble->entries);
    for (const char* id : {"assemble.replace_component", "assemble.as_built_joint", "assemble.joint_origin",
                           "assemble.rigid_group", "assemble.constraint", "assemble.drive_joint",
                           "assemble.motion_link", "assemble.contact_set", "assemble.flex_hang",
                           "assemble.animate_joint", "assemble.explode"}) {
      CHECK(ids.contains(QString::fromLatin1(id)));
    }
  }
  // Inspect on the Assembly tab (mitcad#7585): the inspection tools of an
  // assembly in their sections, Motion Study at home among them; Measure and
  // Motion Study are its buttons, the ones the tab has room for in every
  // language (tests/ribbon_label_fit.cpp). Solid's Inspect has Motion Study
  // after Interference, without a button; the other commands stay at home
  // there, and neither Assemble group has it.
  {
    const QString study = QStringLiteral("assemble.motion_study");
    const std::vector<LayoutEntry>* inspect = layout.entries(QStringLiteral("ASSEMBLY/INSPECT"));
    CHECK(inspect != nullptr);
    if (inspect != nullptr) {
      QStringList shown;
      QStringList buttons;
      for (const LayoutEntry& entry : *inspect) {
        shown << (entry.kind == LayoutEntry::Kind::Separator ? QStringLiteral("-") : entry.id);
        if (entry.kind == LayoutEntry::Kind::Command && entry.button) {
          buttons << entry.id;
        }
        if (entry.kind == LayoutEntry::Kind::Command && entry.id != study) {
          CHECK(layout.home(entry.id).tab == QStringLiteral("SOLID") &&
                layout.home(entry.id).group == QStringLiteral("INSPECT"));
        }
      }
      CHECK(shown == (QStringList{QStringLiteral("inspect.measure"), QStringLiteral("inspect.interference"), study,
                                  QStringLiteral("inspect.minimum_distance"), QStringLiteral("inspect.tolerance_stack"),
                                  QStringLiteral("inspect.manufacturing_check"), QStringLiteral("-"),
                                  QStringLiteral("inspect.section"), QStringLiteral("-"),
                                  QStringLiteral("inspect.properties"), QStringLiteral("inspect.center_of_mass"),
                                  QStringLiteral("-"), QStringLiteral("comment.add")}));
      CHECK(buttons == (QStringList{QStringLiteral("inspect.measure"), study}));
    }
    CHECK(layout.placesOf(study) ==
          (QStringList{QStringLiteral("ASSEMBLY/INSPECT"), QStringLiteral("SOLID/INSPECT")}));
    CHECK(!layout.hasButton(QStringLiteral("SOLID/INSPECT"), study));
  }
  CHECK(!idsOf(layout.entries(QStringLiteral("SOLID/CREATE"))).contains(QStringLiteral("solid.new_component")));
  CHECK(layout.group(QStringLiteral("SOLID"), QStringLiteral("CREATE")) != nullptr);
  CHECK(layout.menu(QStringLiteral("FILE")) != nullptr);
  // A command once per place; nothing both placed and unplaced.
  for (const QString& place : layout.places()) {
    const std::vector<LayoutEntry>* entries = layout.entries(place);
    QStringList seen;
    for (const LayoutEntry& entry : *entries) {
      if (entry.kind == LayoutEntry::Kind::Command) {
        CHECK(!seen.contains(entry.id));
        seen.append(entry.id);
      }
    }
  }
  const QStringList placed = layout.placedCommands();
  for (const QString& id : layout.unplaced) {
    CHECK(!placed.contains(id));
  }
  // Homes: the first group a command is in.
  CHECK(layout.home(QStringLiteral("solid.extrude")).group == QStringLiteral("CREATE"));
  CHECK(layout.home(QStringLiteral("solid.new_component")).group == QStringLiteral("ASSEMBLE"));
  CHECK(layout.home(QStringLiteral("solid.gear")).group == QStringLiteral("CREATE")); // in a submenu
  CHECK(layout.home(QStringLiteral("build.profile")).tab == QStringLiteral("BUILD"));
  CHECK(layout.home(QStringLiteral("file.open")).isEmpty()); // the File menu only
  // homes(): the same for every command, in one walk (mitcad#7101).
  const QHash<QString, mitcad::LayoutPlace> homes = layout.homes();
  for (const QString& id : placed) {
    const mitcad::LayoutPlace place = layout.home(id);
    CHECK(homes.contains(id) == !place.isEmpty());
    CHECK(homes.value(id).tab == place.tab);
    CHECK(homes.value(id).group == place.group);
  }
  // Second places (mitcad#1975) leave the home where it was: Thicken also
  // in Solid › Create, Material and
  // Appearance also in Solid › Modify and the Make tabs' Materials, the sheet rules
  // also on the Sheet Parts tab, Export Flat Pattern… also there, Print
  // Analysis also in Solid › Inspect, Create Sketch also on Surface and
  // Sheet Parts, Measure also in the sketch.
  const auto home = [&layout](const char* id) {
    const mitcad::LayoutPlace place = layout.home(QString::fromLatin1(id));
    return place.tab + QLatin1Char('/') + place.group;
  };
  // New Component at home in Assembly › Assemble since mitcad#2690; again
  // in Solid › Assemble (mitcad#2859), a repeat.
  CHECK(home("solid.new_component") == QStringLiteral("ASSEMBLY/ASSEMBLE"));
  CHECK(layout.placesOf(QStringLiteral("solid.new_component")) ==
        (QStringList{QStringLiteral("ASSEMBLY/ASSEMBLE"), QStringLiteral("SOLID/ASSEMBLE")}));
  // The Assembly tab's Insert (mitcad#2859): the same commands as Solid ›
  // Insert's and Manage › Libraries', repeats there, so their homes stay;
  // Place Component's one toolbar place.
  CHECK(home("insert.library_component") == QStringLiteral("SOLID/INSERT"));
  CHECK(home("insert.component") == QStringLiteral("SOLID/INSERT"));
  CHECK(layout.placesOf(QStringLiteral("insert.library_component")) ==
        (QStringList{QStringLiteral("SOLID/INSERT"), QStringLiteral("ASSEMBLY/INSERT")}));
  CHECK(home("insert.mount_part") == QStringLiteral("ASSEMBLY/INSERT"));
  CHECK(!layout.unplaced.contains(QStringLiteral("insert.mount_part")));
  CHECK(layout.hasButton(QStringLiteral("ASSEMBLY/INSERT"), QStringLiteral("insert.library_component")));
  CHECK(layout.hasButton(QStringLiteral("ASSEMBLY/INSERT"), QStringLiteral("insert.component")));
  // Solid › Insert (mitcad#4193): Insert from Library its one button, the
  // menu in five sections: the components, Import and Insert Mesh, the
  // drawings and points, the references, Decal.
  if (const std::vector<mitcad::LayoutEntry>* solidInsert = layout.entries(QStringLiteral("SOLID/INSERT"))) {
    QStringList menu;
    QStringList buttons;
    for (const mitcad::LayoutEntry& entry : *solidInsert) {
      menu << (entry.kind == mitcad::LayoutEntry::Kind::Separator ? QStringLiteral("-") : entry.id);
      if (entry.button) {
        buttons << entry.id;
      }
    }
    CHECK(menu == (QStringList{QStringLiteral("insert.library_component"), QStringLiteral("insert.component"),
                               QStringLiteral("insert.open_design"), QStringLiteral("insert.component_web"),
                               QStringLiteral("insert.board"), QStringLiteral("-"), QStringLiteral("file.import"),
                               QStringLiteral("insert.mesh"), QStringLiteral("-"), QStringLiteral("insert.dxf"),
                               QStringLiteral("insert.svg"), QStringLiteral("insert.points"), QStringLiteral("-"),
                               QStringLiteral("insert.image_reference"), QStringLiteral("insert.point_cloud"),
                               QStringLiteral("-"), QStringLiteral("insert.decal")}));
    CHECK(buttons == QStringList{QStringLiteral("insert.library_component")});
  } else {
    CHECK(false);
  }
  CHECK(home("assemble.joint") == QStringLiteral("ASSEMBLY/ASSEMBLE"));
  CHECK(home("assemble.explode") == QStringLiteral("ASSEMBLY/ASSEMBLE"));
  CHECK(home("surface.thicken") == QStringLiteral("SURFACE/MODIFY"));
  // Point Along Path (mitcad#8121): at home in Solid › Construct, again in
  // both Curves menus.
  CHECK(home("construct.point_along_path") == QStringLiteral("SOLID/CONSTRUCT"));
  const QStringList alongPath = layout.placesOf(QStringLiteral("construct.point_along_path"));
  CHECK(alongPath.contains(QStringLiteral("SURFACE/CURVES")));
  CHECK(!alongPath.filter(QStringLiteral("SOLID/CREATE/")).isEmpty());
  // Boundary Fill (mitcad#2149): at home in Solid › Create, again in
  // Surface › Modify after Thicken.
  CHECK(home("solid.boundary_fill") == QStringLiteral("SOLID/CREATE"));
  CHECK(layout.placesOf(QStringLiteral("solid.boundary_fill")) ==
        (QStringList{QStringLiteral("SOLID/CREATE"), QStringLiteral("SURFACE/MODIFY")}));
  // Material and Appearance are tools (the owner, 17.11.2026): at home in
  // Solid › Modify, Material also in Make; Manage holds the managers.
  CHECK(home("solid.material") == QStringLiteral("SOLID/MODIFY"));
  CHECK(home("solid.appearance") == QStringLiteral("SOLID/MODIFY"));
  CHECK(home("solid.materials") == QStringLiteral("MANAGE/MATERIALS"));
  // Also in the Render workspace's Look (mitcad#1990), a repeat.
  CHECK(layout.placesOf(QStringLiteral("solid.appearance")) ==
        (QStringList{QStringLiteral("SOLID/MODIFY"), QStringLiteral("RENDER/LOOK")}));
  CHECK(home("solid.appearances") == QStringLiteral("MANAGE/MATERIALS"));
  // The Render workspace (mitcad#1990): Render Image at home in its Output,
  // and on no other tab (the owner, 18.11.2026: the Solid tab has no Render
  // group); the rendered view and its environment buttons of their own there.
  CHECK(home("file.render_image") == QStringLiteral("RENDER/OUTPUT"));
  CHECK(layout.placesOf(QStringLiteral("file.render_image")) ==
        (QStringList{QStringLiteral("RENDER/OUTPUT"), QStringLiteral("menu/VIEW/VISUAL STYLE")}));
  CHECK(home("view.rendered") == QStringLiteral("RENDER/VIEW"));
  // Print on the drawing's toolbar (mitcad#1990), beside its exports.
  CHECK(home("file.print") == QStringLiteral("DRAWING/EXPORT"));
  // Every command of the Manage tab is a button of its own but Edit Sheet
  // Rules, the same panel as Sheet Rules, and the Share group's web viewer
  // commands under Publish Design (mitcad#2777, checked below).
  for (const mitcad::LayoutGroup& group : layout.tab(QStringLiteral("MANAGE"))->groups) {
    for (const LayoutEntry& entry : group.entries) {
      if (entry.kind == LayoutEntry::Kind::Command) {
        const bool small = entry.id == QStringLiteral("sheet.edit_rules") ||
                           entry.id == QStringLiteral("file.web_viewer") ||
                           entry.id == QStringLiteral("file.update_web_viewer") ||
                           entry.id == QStringLiteral("build.cut_list") ||
                           entry.id == QStringLiteral("build.welds");
        CHECK(entry.button == !small);
      }
    }
  }
  CHECK(home("sheet.rules") == QStringLiteral("MANAGE/RULES"));
  CHECK(home("sheet.edit_rules") == QStringLiteral("MANAGE/RULES"));
  // Manage › Libraries after Materials (mitcad#2774): the commands that start
  // from the open design, also kept in Tools › Libraries; the libraries
  // themselves and their sources only there (docs/ui-conventions.md 13).
  {
    QStringList groups;
    for (const mitcad::LayoutGroup& group : layout.tab(QStringLiteral("MANAGE"))->groups) {
      groups << group.key;
    }
    CHECK(groups.indexOf(QStringLiteral("LIBRARIES")) == groups.indexOf(QStringLiteral("MATERIALS")) + 1);
  }
  // The Library Manager after them (mitcad#2776): it reaches the user's
  // libraries from the open design; Submit to Community Library acts on a
  // library, so it is in the Tools menu (and the manager) only.
  for (const char* id : {"tools.library_parts", "tools.publish_library", "tools.library_manager"}) {
    CHECK(home(id) == QStringLiteral("MANAGE/LIBRARIES"));
  }
  // Components in This Design… also in the Assembly tab's Insert
  // (mitcad#2859), a repeat.
  CHECK(layout.placesOf(QStringLiteral("tools.library_parts")) ==
        (QStringList{QStringLiteral("MANAGE/LIBRARIES"), QStringLiteral("ASSEMBLY/INSERT"),
                     QStringLiteral("menu/TOOLS/LIBRARIES")}));
  CHECK(layout.placesOf(QStringLiteral("tools.publish_library")) ==
        (QStringList{QStringLiteral("MANAGE/LIBRARIES"), QStringLiteral("menu/TOOLS/LIBRARIES")}));
  for (const char* id : {"tools.libraries", "tools.browse_components", "tools.material_library",
                         "tools.printer_library", "tools.process_library", "tools.submit_community_library"}) {
    CHECK(home(id) == QStringLiteral("/"));
  }
  // Manage › Share after Libraries (mitcad#2777): publishing the open
  // design, Publish Design to MitCad Cloud… its button, the web viewer's two
  // rows of its menu (so that the tab keeps fitting a 1024 px window with
  // labels); all three still in File › Share.
  {
    QStringList groups;
    for (const mitcad::LayoutGroup& group : layout.tab(QStringLiteral("MANAGE"))->groups) {
      groups << group.key;
    }
    CHECK(groups.indexOf(QStringLiteral("SHARE")) == groups.indexOf(QStringLiteral("LIBRARIES")) + 1);
  }
  // A static study compares its results (mitcad#8144): the flow studies'
  // commands in the same groups, rows of their menus, so that the Static tab
  // keeps fitting a 1024 px window; Aircraft Load beside Propeller Load.
  for (const auto& [group, id] : {std::pair{"STUDY", "simulate.flow_parameters"}, std::pair{"SOLVE", "simulate.flow_range"},
                                  std::pair{"SOLVE", "simulate.cancel_range"}, std::pair{"RESULTS", "simulate.keep_result"},
                                  std::pair{"RESULTS", "simulate.compare_results"}}) {
    const QString command = QString::fromLatin1(id);
    CHECK(home(id) == QStringLiteral("SIMULATE_AERODYNAMICS/") + QLatin1String(group));
    CHECK(idsOf(layout.entries(QStringLiteral("SIMULATE_STATIC/") + QLatin1String(group))).contains(command));
  }
  for (const QString& place : layout.placesOf(QStringLiteral("simulate.propeller_load"))) {
    const QStringList loads = idsOf(layout.entries(place));
    CHECK(loads.indexOf(QStringLiteral("simulate.aircraft_load")) ==
          loads.indexOf(QStringLiteral("simulate.propeller_load")) + 1);
  }
  // Manage › Output after Share (mitcad#3336): BUILD's Output group
  // repeated, Bill of Materials its button and Cut List and Welds rows of
  // its menu (the tab keeps fitting a 1024 px window); the homes stay on
  // BUILD.
  {
    QStringList groups;
    for (const mitcad::LayoutGroup& group : layout.tab(QStringLiteral("MANAGE"))->groups) {
      groups << group.key;
    }
    CHECK(groups.indexOf(QStringLiteral("OUTPUT")) == groups.indexOf(QStringLiteral("SHARE")) + 1);
  }
  CHECK(idsOf(layout.entries(QStringLiteral("MANAGE/OUTPUT"))) ==
        (QStringList{QStringLiteral("build.parts_list"), QStringLiteral("build.cut_list"),
                     QStringLiteral("build.welds")}));
  CHECK(layout.hasButton(QStringLiteral("MANAGE/OUTPUT"), QStringLiteral("build.parts_list")));
  for (const char* id : {"build.parts_list", "build.cut_list", "build.welds"}) {
    CHECK(home(id) == QStringLiteral("BUILD/OUTPUT"));
    CHECK(layout.placesOf(QString::fromLatin1(id)).contains(QStringLiteral("MANAGE/OUTPUT")));
  }
  CHECK(idsOf(layout.entries(QStringLiteral("MANAGE/SHARE"))) ==
        (QStringList{QStringLiteral("cloud.publish_design"), QStringLiteral("file.web_viewer"),
                     QStringLiteral("file.update_web_viewer")}));
  CHECK(layout.hasButton(QStringLiteral("MANAGE/SHARE"), QStringLiteral("cloud.publish_design")));
  CHECK(!layout.hasButton(QStringLiteral("MANAGE/SHARE"), QStringLiteral("file.web_viewer")));
  CHECK(!layout.hasButton(QStringLiteral("MANAGE/SHARE"), QStringLiteral("file.update_web_viewer")));
  for (const char* id : {"cloud.publish_design", "file.web_viewer", "file.update_web_viewer"}) {
    CHECK(home(id) == QStringLiteral("MANAGE/SHARE"));
    CHECK(layout.placesOf(QString::fromLatin1(id)) ==
          (QStringList{QStringLiteral("MANAGE/SHARE"), QStringLiteral("menu/FILE/SHARE")}));
  }
  CHECK(home("sheet.export_dxf") == QStringLiteral("MAKE_LASER/EXPORT"));
  CHECK(home("inspect.print_analysis") == QStringLiteral("MAKE_PRINT/PREPARE"));
  // The analyses at home in Solid's Inspect group (mitcad#2166, #2240,
  // #2517 to #2521, #2638, #2639, #3113, #3867, #5960).
  for (const char* id :
       {"inspect.draft_analysis", "inspect.symmetry_check", "inspect.point_cloud_deviation", "inspect.min_radius",
        "inspect.continuity_analysis", "inspect.minimum_distance", "inspect.accessibility_analysis",
        "inspect.thickness_analysis", "inspect.zebra", "inspect.curvature_map", "inspect.isocurve_analysis",
        "inspect.environment_map", "inspect.surface_type_analysis", "inspect.curvature_comb",
        "inspect.check_geometry", "inspect.tolerance_stack", "inspect.manufacturing_check"}) {
    CHECK(home(id) == QStringLiteral("SOLID/INSPECT"));
  }
  {
    // Symmetry Check right after Draft Analysis (mitcad#3867), Surface Type
    // Analysis right after Environment Map (mitcad#5960).
    const QStringList inspect = idsOf(layout.entries(QStringLiteral("SOLID/INSPECT")));
    const qsizetype draft = inspect.indexOf(QStringLiteral("inspect.draft_analysis"));
    CHECK(draft >= 0 && inspect.value(draft + 1) == QStringLiteral("inspect.symmetry_check"));
    const qsizetype environment = inspect.indexOf(QStringLiteral("inspect.environment_map"));
    CHECK(environment >= 0 && inspect.value(environment + 1) == QStringLiteral("inspect.surface_type_analysis"));
    // Motion Study right after Interference (mitcad#7585), then Tolerance
    // Stack (mitcad#7237) and Manufacturing Check (mitcad#7292).
    const qsizetype interference = inspect.indexOf(QStringLiteral("inspect.interference"));
    CHECK(interference >= 0 && inspect.value(interference + 1) == QStringLiteral("assemble.motion_study"));
    CHECK(inspect.value(interference + 2) == QStringLiteral("inspect.tolerance_stack"));
    CHECK(inspect.value(interference + 3) == QStringLiteral("inspect.manufacturing_check"));
  }
  // Point Cloud in Insert; Move Point Cloud from a cloud's row only
  // (mitcad#2240).
  CHECK(home("insert.point_cloud") == QStringLiteral("SOLID/INSERT"));
  CHECK(layout.unplaced.contains(QStringLiteral("insert.move_point_cloud")));
  // The point cloud tools from a cloud's row too (mitcad#2516).
  CHECK(layout.unplaced.contains(QStringLiteral("insert.align_point_cloud")));
  CHECK(layout.unplaced.contains(QStringLiteral("insert.filter_point_cloud")));
  CHECK(layout.unplaced.contains(QStringLiteral("insert.reconstruct_point_cloud")));
  // A survey's ground from a cloud's row and the command search
  // (mitcad#3363).
  CHECK(layout.unplaced.contains(QStringLiteral("insert.extract_contours")));
  CHECK(layout.unplaced.contains(QStringLiteral("inspect.terrain_volume")));
  // The Make workspace's tabs (the owner, 18.11.2026): each method's
  // commands at home on its own tab, every command of 3D Print's own groups
  // and of Laser's Export a button of its own; Materials, Annotate and
  // Inspect on each, repeats on Laser and CNC.
  CHECK(home("make.printers") == QStringLiteral("MAKE_PRINT/PRINTERS"));
  CHECK(home("make.plates") == QStringLiteral("MAKE_PRINT/PRINTERS"));
  // Send to Slicer first on 3D Print, alone in its Slice group (the owner,
  // 18.11.2026).
  CHECK(home("make.print3d") == QStringLiteral("MAKE_PRINT/SLICE"));
  CHECK(layout.tab(QStringLiteral("MAKE_PRINT")) != nullptr &&
        layout.tab(QStringLiteral("MAKE_PRINT"))->groups.front().key == QStringLiteral("SLICE"));
  CHECK(home("make.export_face_dxf") == QStringLiteral("MAKE_LASER/EXPORT"));
  // Nesting and the cutting program (mitcad#2553).
  CHECK(home("make.nest_flat_patterns") == QStringLiteral("MAKE_LASER/NEST"));
  // Solids to sheet parts on both, the saw plan and its cut sheet's tools
  // (app/command-notes/saw-plan.md).
  CHECK(home("make.convert_sheet_parts") == QStringLiteral("MAKE_SAW/CONVERT"));
  CHECK(layout.placesOf(QStringLiteral("make.convert_sheet_parts")).contains(QStringLiteral("MAKE_LASER/CONVERT")));
  CHECK(home("make.saw_plan") == QStringLiteral("MAKE_SAW/SAW PLAN"));
  CHECK(home("cut_sheet.saw_edit") == QStringLiteral("CUT SHEET/SAW PLAN"));
  CHECK(home("cut_sheet.nest") == QStringLiteral("CUT SHEET/PARTS"));
  CHECK(home("cut_sheet.post") == QStringLiteral("CUT SHEET/CUTTING"));
  CHECK(home("make.cam_setup") == QStringLiteral("MAKE_CNC/SETUP"));
  CHECK(home("make.cam_machines") == QStringLiteral("MAKE_CNC/SETUP"));
  // New Pattern beside New Setup (PT2).
  CHECK(home("make.cam_pattern") == QStringLiteral("MAKE_CNC/SETUP"));
  // Nest Parts… and Export Nest PDF… (mitcad#3362).
  CHECK(home("make.cam_nest_parts") == QStringLiteral("MAKE_CNC/SETUP"));
  CHECK(home("make.cam_nest_pdf") == QStringLiteral("MAKE_CNC/SETUP"));
  CHECK(home("make.cam_contour") == QStringLiteral("MAKE_CNC/2D MILLING"));
  CHECK(home("make.cam_waterline_finish") == QStringLiteral("MAKE_CNC/3D MILLING"));
  CHECK(home("make.cam_horizontal_finish") == QStringLiteral("MAKE_CNC/3D MILLING"));
  CHECK(home("make.cam_round_finish") == QStringLiteral("MAKE_CNC/3D MILLING"));
  CHECK(home("make.cam_slope_finish") == QStringLiteral("MAKE_CNC/3D MILLING"));
  CHECK(home("make.cam_deburr") == QStringLiteral("MAKE_CNC/3D MILLING"));
  CHECK(home("make.cam_adaptive_3d") == QStringLiteral("MAKE_CNC/3D MILLING"));
  // Router Edge milling beside the 2D milling (mitcad#2604, step 7).
  CHECK(home("make.cam_router_edge") == QStringLiteral("MAKE_CNC/2D MILLING"));
  CHECK(home("make.cam_turn_thread") == QStringLiteral("MAKE_CNC/TURNING"));
  CHECK(home("make.cam_post") == QStringLiteral("MAKE_CNC/TOOLPATH"));
  // Send to a manufacturing service (mitcad#2043), in Setup's menu: a ninth
  // group on the CNC tab does not fit a 1024 px window.
  CHECK(home("make.send_to_jlccnc") == QStringLiteral("MAKE_CNC/SETUP"));
  CHECK(home("sheet.send_to_jlccnc") == QStringLiteral("SHEET PARTS/MODIFY"));
  CHECK(home("make.dimension") == QStringLiteral("MAKE_PRINT/ANNOTATE"));
  CHECK(layout.placesOf(QStringLiteral("make.note")) ==
        (QStringList{QStringLiteral("MAKE_PRINT/ANNOTATE"), QStringLiteral("MAKE_LASER/ANNOTATE"),
                     QStringLiteral("MAKE_SAW/ANNOTATE"), QStringLiteral("MAKE_CNC/ANNOTATE")}));
  for (const char* group : {"SLICE", "PRINTERS", "PREPARE"}) {
    for (const LayoutEntry& entry : layout.group(QStringLiteral("MAKE_PRINT"), QString::fromLatin1(group))->entries) {
      CHECK(entry.kind != LayoutEntry::Kind::Command || entry.button);
    }
  }
  for (const LayoutEntry& entry : layout.group(QStringLiteral("MAKE_LASER"), QStringLiteral("EXPORT"))->entries) {
    CHECK(entry.kind != LayoutEntry::Kind::Command || entry.button);
  }
  for (const char* tab : {"MAKE_LASER", "MAKE_SAW", "MAKE_CNC"}) {
    for (const char* group : {"MATERIALS", "ANNOTATE", "INSPECT"}) {
      const mitcad::LayoutGroup* shared = layout.group(QString::fromLatin1(tab), QString::fromLatin1(group));
      CHECK(shared != nullptr);
      for (const LayoutEntry& entry : shared->entries) {
        CHECK(entry.kind != LayoutEntry::Kind::Command || entry.repeat);
      }
    }
  }
  CHECK(home("sketch.create") == QStringLiteral("SOLID/CREATE"));
  CHECK(home("inspect.measure") == QStringLiteral("SOLID/INSPECT"));
  CHECK(home("construct.offset_plane") == QStringLiteral("SOLID/CONSTRUCT"));
  CHECK(home("sheet.face") == QStringLiteral("SHEET PARTS/CREATE"));
  CHECK(home("solid.parameters") == QStringLiteral("MANAGE/PARAMETERS"));
  CHECK(home("file.design_properties") == QStringLiteral("MANAGE/DESIGN"));
  // Optimize Design… beside it (mitcad#5143).
  CHECK(home("file.optimize_design") == QStringLiteral("MANAGE/DESIGN"));
  // Off the toolbar (mitcad#1975): acted on through their objects' menus.
  for (const char* id : {"inspect.remove_section", "inspect.flip_section", "insert.calibrate_image_reference",
                         "sketch.edit_text", "sketch.edit_equal_spacing", "sketch.explode_text",
                         // The Text tool's own panel (mitcad#6990).
                         "sketch.place_text"}) {
    CHECK(layout.unplaced.contains(QString::fromLatin1(id)));
  }
  // The menus of mitcad#1975 (P4, P7): the sketch's Cut, Copy, Paste and
  // Delete in the Edit menu; the panels and Comments… in View › Panels;
  // Export Snapshot… through File › Export… (mitcad#2628), in no menu of
  // its own; Render Environment… once in View.
  const QStringList edit = idsOf(layout.entries(QStringLiteral("menu/EDIT")));
  for (const char* id : {"sketch.cut", "sketch.copy", "sketch.paste", "sketch.delete"}) {
    CHECK(edit.contains(QString::fromLatin1(id)));
  }
  // Invert Selection after Delete (mitcad#2647), in the Edit menu only.
  CHECK(edit.indexOf(QStringLiteral("edit.invert_selection")) > edit.indexOf(QStringLiteral("sketch.delete")));
  CHECK(layout.placesOf(QStringLiteral("edit.invert_selection")) == QStringList{QStringLiteral("menu/EDIT")});
  CHECK(idsOf(layout.entries(QStringLiteral("menu/VIEW/PANELS"))) == QStringList{QStringLiteral("view.comments")});
  CHECK(!idsOf(layout.entries(QStringLiteral("menu/VIEW"))).contains(QStringLiteral("view.export_snapshot")));
  CHECK(layout.unplaced.contains(QStringLiteral("view.export_snapshot")));
  // Export Turntable… beside it (mitcad#2523): offered by Export… as the
  // snapshot is (MainWindow::otherExports).
  CHECK(layout.unplaced.contains(QStringLiteral("view.export_turntable")));
  CHECK(layout.placesOf(QStringLiteral("view.render_environment")) ==
        (QStringList{QStringLiteral("RENDER/ENVIRONMENT"), QStringLiteral("menu/VIEW/VISUAL STYLE")}));
  // Message History at the end of the View menu, in either layout
  // (mitcad#2864): the history whatever the message band shows.
  CHECK(layout.placesOf(QStringLiteral("view.message_history")) == QStringList{QStringLiteral("menu/VIEW")});
  CHECK(idsOf(layout.entries(QStringLiteral("menu/VIEW"))).endsWith(QStringLiteral("view.message_history")));
  // View › Body Cycle (mitcad#3251): Cycle Bodies, End Cycle and the step
  // choice, there alone.
  CHECK(idsOf(layout.entries(QStringLiteral("menu/VIEW/BODY CYCLE"))) ==
        (QStringList{QStringLiteral("view.cycle_bodies"), QStringLiteral("view.end_body_cycle"),
                     QStringLiteral("view.body_cycle_highlight"), QStringLiteral("view.body_cycle_focused_see_through"),
                     QStringLiteral("view.body_cycle_others_see_through")}));
  CHECK(layout.placesOf(QStringLiteral("view.cycle_bodies")) == QStringList{QStringLiteral("menu/VIEW/BODY CYCLE")});
  // View › Component Colors (mitcad#5523): the toggle, keeping its id, and
  // its four groupings.
  CHECK(idsOf(layout.entries(QStringLiteral("menu/VIEW/COMPONENT COLORS"))) ==
        (QStringList{QStringLiteral("view.component_colors"), QStringLiteral("view.component_colors_by_component"),
                     QStringLiteral("view.component_colors_by_occurrence"),
                     QStringLiteral("view.component_colors_by_top_level_component"),
                     QStringLiteral("view.component_colors_by_top_level_occurrence")}));
  CHECK(layout.placesOf(QStringLiteral("view.component_colors")) ==
        QStringList{QStringLiteral("menu/VIEW/COMPONENT COLORS")});
  // The extras the code provides, by key.
  CHECK(layout.extraKeys() ==
        (QStringList{QStringLiteral("solid.selection"), QStringLiteral("sketch.selection"),
                     QStringLiteral("cut_sheet.close"), QStringLiteral("cut_sheet.export"),
                     QStringLiteral("drafting.layers"), QStringLiteral("recent"), QStringLiteral("panels"),
                     QStringLiteral("window"), QStringLiteral("about"), QStringLiteral("about_qt")}));
  // Written back as read.
  CHECK(CommandLayout::fromJson(layout.toJson(), &error).toJson() == layout.toJson());
}

void resolveTests() {
  QString error;
  const CommandLayout layout =
      CommandLayout::fromJson(QJsonDocument::fromJson(QByteArray(kSmallLayout)).object(), &error);
  CHECK(error.isEmpty());
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  const CommandLayout resolved = layout.resolved([](const QString& id) {
    if (id == QStringLiteral("solid.gone") || id == QStringLiteral("solid.render")) {
      return QString();
    }
    return id == QStringLiteral("file.old_save") ? QStringLiteral("file.save") : id;
  });
  qInstallMessageHandler(previous);
  // An unknown id dropped with a log line; an optional one quietly; an
  // alias its command.
  CHECK(idsOf(resolved.entries(QStringLiteral("SOLID/MODIFY"))) ==
        (QStringList{QStringLiteral("solid.fillet"), QStringLiteral("solid.shell")}));
  CHECK(logged.contains(QStringLiteral("Layout: dropped solid.gone from SOLID › MODIFY: no such command")));
  CHECK(logged.filter(QStringLiteral("solid.render")).isEmpty());
  CHECK(idsOf(resolved.entries(QStringLiteral("menu/FILE"))) ==
        (QStringList{QStringLiteral("file.open"), QStringLiteral("file.save")}));
}

void userLayerTests() {
  QString error;
  const CommandLayout base =
      CommandLayout::fromJson(QJsonDocument::fromJson(QByteArray(kSmallLayout)).object(), &error);
  const QString create = QStringLiteral("SOLID/CREATE");
  const QString modify = QStringLiteral("SOLID/MODIFY");
  const QString sweep = QStringLiteral("solid.sweep");

  // A move: gone from CREATE, in MODIFY after Fillet.
  LayoutUserLayer layer;
  layer.move(create, modify, sweep, QStringLiteral("solid.fillet"));
  CommandLayout moved = layer.applied(base);
  CHECK(!idsOf(moved.entries(create)).contains(sweep));
  CHECK(idsOf(moved.entries(modify)).mid(0, 2) == (QStringList{QStringLiteral("solid.fillet"), sweep}));
  CHECK(moved.home(sweep).group == QStringLiteral("MODIFY"));
  // The default is untouched.
  CHECK(idsOf(base.entries(create)).contains(sweep));

  // One command in two groups: added to MODIFY, kept in CREATE; its home is
  // the first.
  LayoutUserLayer twice;
  twice.add(modify, sweep);
  const CommandLayout both = twice.applied(base);
  CHECK(idsOf(both.entries(create)).contains(sweep));
  CHECK(idsOf(both.entries(modify)).last() == sweep);
  CHECK(both.home(sweep).group == QStringLiteral("CREATE"));

  // Buttons on and off, an order, a hide in a submenu.
  LayoutUserLayer other;
  other.setButton(create, sweep, true);
  other.setButton(create, QStringLiteral("solid.extrude"), false);
  other.setOrder(create, {QStringLiteral("solid.loft"), QStringLiteral("solid.extrude")});
  other.hide(QStringLiteral("SOLID/CREATE/Pattern"), QStringLiteral("solid.circular_pattern"));
  const CommandLayout changed = other.applied(base);
  CHECK(hasButton(changed.entries(create), sweep));
  CHECK(!hasButton(changed.entries(create), QStringLiteral("solid.extrude")));
  CHECK(idsOf(changed.entries(create)) ==
        (QStringList{QStringLiteral("solid.loft"), sweep, QStringLiteral("solid.rectangular_pattern"),
                     QStringLiteral("solid.extrude")}));

  // Kept as a difference: read back as written; an add undoes a hide.
  CHECK(LayoutUserLayer::fromJson(other.toJson(), &error).toJson() == other.toJson());
  CHECK(error.isEmpty());
  LayoutUserLayer undone;
  undone.hide(create, sweep);
  undone.add(create, sweep);
  CHECK(undone.isEmpty());
  // A place the layout does not have is skipped.
  LayoutUserLayer nowhere;
  nowhere.add(QStringLiteral("SOLID/NOWHERE"), sweep);
  CHECK(nowhere.applied(base).toJson() == base.toJson());
  // Malformed.
  LayoutUserLayer::fromJson(QJsonObject{{QStringLiteral("changes"), QStringLiteral("no")}}, &error);
  CHECK(!error.isEmpty());
}

void repeatTests() {
  // A repeat (mitcad#1975) before the command's own place: the home is the
  // place without the mark; a command with repeats only is at home in the
  // first; the mark is written back.
  const char* const json = R"({
    "tabs": [
      {"tab": "SOLID", "groups": [
        {"group": "CREATE", "entries": [{"command": "surface.thicken", "repeat": true},
          {"command": "sketch.create", "button": true, "repeat": true}]}]},
      {"tab": "SURFACE", "groups": [
        {"group": "MODIFY", "entries": [{"command": "surface.thicken", "button": true}]}]}],
    "menus": []
  })";
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(QJsonDocument::fromJson(QByteArray(json)).object(), &error);
  CHECK(error.isEmpty());
  CHECK(layout.home(QStringLiteral("surface.thicken")).tab == QStringLiteral("SURFACE"));
  CHECK(layout.home(QStringLiteral("sketch.create")).group == QStringLiteral("CREATE"));
  const std::vector<LayoutEntry>* create = layout.entries(QStringLiteral("SOLID/CREATE"));
  CHECK(create != nullptr && create->size() == 2 && create->at(0).repeat && !create->at(0).button &&
        create->at(1).repeat && create->at(1).button);
  const CommandLayout again = CommandLayout::fromJson(layout.toJson(), &error);
  CHECK(again.toJson() == layout.toJson());
  CHECK(again.home(QStringLiteral("surface.thicken")).tab == QStringLiteral("SURFACE"));
}

// The group's submenus' keys.
QStringList submenusOf(const std::vector<LayoutEntry>* entries) {
  QStringList keys;
  if (entries != nullptr) {
    for (const LayoutEntry& entry : *entries) {
      if (entry.kind == LayoutEntry::Kind::Submenu) {
        keys.append(entry.id);
      }
    }
  }
  return keys;
}

void draftingSpaceTests() {
  // The DRAFTING tab in both of a drawing's spaces (mitcad#6208), from the
  // one definition of the shipped default: on the Model tab with Sketch
  // Mode, the drafting dimensions and Plot to Sheet; on a sheet without
  // them and with the DRAWING tab's Dimension.
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(QJsonDocument::fromJson(file.readAll()).object(), &error);
  CHECK(error.isEmpty());
  const CommandLayout model = layout.forSpace(LayoutEntry::kModelSpace);
  const CommandLayout sheet = layout.forSpace(LayoutEntry::kSheetSpace);
  const QString draw = QStringLiteral("DRAFTING/DRAW");
  const QString annotate = QStringLiteral("DRAFTING/ANNOTATE");
  const QString output = QStringLiteral("DRAFTING/OUTPUT");
  const QString sketchMode = QStringLiteral("drafting.sketch_mode");
  const QString dimension = QStringLiteral("drawing.dimension");
  const QString linear = QStringLiteral("drafting.dim_linear");
  const QString toSheet = QStringLiteral("drafting.plot_to_sheet");

  CHECK(hasButton(model.entries(draw), sketchMode));
  CHECK(submenusOf(model.entries(annotate)) == QStringList{QStringLiteral("Dimensions")});
  CHECK(idsOf(model.entries(annotate)).contains(linear));
  CHECK(!idsOf(model.entries(annotate)).contains(dimension));
  CHECK(idsOf(model.entries(output)) == QStringList{toSheet});

  CHECK(!idsOf(sheet.entries(draw)).contains(sketchMode));
  CHECK(submenusOf(sheet.entries(annotate)).isEmpty());
  CHECK(hasButton(sheet.entries(annotate), dimension));
  CHECK(idsOf(sheet.entries(annotate)).filter(QStringLiteral("drafting.dim_")).isEmpty());
  CHECK(hasButton(sheet.entries(annotate), QStringLiteral("drafting.leader")));
  CHECK(idsOf(sheet.entries(output)).isEmpty());

  // The groups' commands are otherwise the same in both.
  for (const char* const group : {"CLOSE DRAWING", "MODIFY", "LAYERS", "BLOCKS"}) {
    const QString place = QStringLiteral("DRAFTING/") + QLatin1String(group);
    CHECK(!idsOf(sheet.entries(place)).isEmpty());
    CHECK(idsOf(sheet.entries(place)) == idsOf(model.entries(place)));
  }
  QStringList drawOfModel = idsOf(model.entries(draw));
  drawOfModel.removeAll(sketchMode);
  CHECK(idsOf(sheet.entries(draw)) == drawOfModel);

  // The homes stay: the space is where an entry shows, not where it is.
  CHECK(layout.home(dimension).tab == QStringLiteral("DRAWING"));
  CHECK(layout.home(sketchMode).group == QStringLiteral("DRAW"));
  CHECK(layout.spaceOf(sketchMode) == LayoutEntry::kModelSpace);
  CHECK(layout.spaceOf(linear) == LayoutEntry::kModelSpace); // its submenu's
  CHECK(layout.spaceOf(QStringLiteral("drafting.line")).isEmpty());
  CHECK(layout.spaceOf(dimension).isEmpty()); // the DRAWING tab's own entry
  // No other tab has entries of one space.
  for (const mitcad::LayoutTab& tab : layout.tabs) {
    if (tab.key == QStringLiteral("DRAFTING")) {
      continue;
    }
    for (const mitcad::LayoutGroup& group : tab.groups) {
      const QString place = tab.key + QLatin1Char('/') + group.key;
      CHECK(idsOf(sheet.entries(place)) == idsOf(layout.entries(place)));
      CHECK(idsOf(model.entries(place)) == idsOf(layout.entries(place)));
    }
  }

  // Written back as read, and a wrong word refused.
  CHECK(CommandLayout::fromJson(layout.toJson(), &error).toJson() == layout.toJson());
  CHECK(error.isEmpty());
  const char* const wrong = R"({
    "tabs": [{"tab": "DRAFTING", "groups": [
      {"group": "DRAW", "entries": [{"command": "drafting.line", "space": "paper"}]}]}],
    "menus": []
  })";
  CommandLayout::fromJson(QJsonDocument::fromJson(QByteArray(wrong)).object(), &error);
  CHECK(!error.isEmpty());

  // A command of the Model tab that the user moved to another group stays
  // the Model tab's.
  LayoutUserLayer layer;
  const QString modify = QStringLiteral("DRAFTING/MODIFY");
  layer.move(draw, modify, sketchMode);
  const CommandLayout moved = layer.applied(layout);
  CHECK(idsOf(moved.forSpace(LayoutEntry::kModelSpace).entries(modify)).contains(sketchMode));
  CHECK(!idsOf(moved.forSpace(LayoutEntry::kSheetSpace).entries(modify)).contains(sketchMode));
}

void keepTests() {
  // A group kept in sight in a narrow window (mitcad#6479): read, written
  // back, kept through the user's changes; not marked, not written.
  const char* const json = R"({
    "tabs": [
      {"tab": "SOLID", "groups": [
        {"group": "CREATE", "entries": [{"command": "sketch.create", "button": true}]},
        {"group": "SOLVE", "keep": true, "entries": [{"command": "simulate.solve", "button": true}]}]}],
    "menus": []
  })";
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(QJsonDocument::fromJson(QByteArray(json)).object(), &error);
  CHECK(error.isEmpty());
  CHECK(layout.tabs.size() == 1 && layout.tabs[0].groups.size() == 2);
  CHECK(!layout.tabs[0].groups[0].keep && layout.tabs[0].groups[1].keep);
  const CommandLayout again = CommandLayout::fromJson(layout.toJson(), &error);
  CHECK(!again.tabs[0].groups[0].keep && again.tabs[0].groups[1].keep);
  CHECK(QJsonDocument(layout.toJson()).toJson(QJsonDocument::Compact).count("\"keep\"") == 1);
  // The default layout keeps Solve, with its button, on every Simulate tab,
  // Delete as the Build tab's last group (mitcad#7845), and no other group.
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  const CommandLayout shipped = CommandLayout::fromJson(QJsonDocument::fromJson(file.readAll()).object(), &error);
  CHECK(error.isEmpty());
  int simulateTabs = 0;
  for (const mitcad::LayoutTab& tab : shipped.tabs) {
    const bool simulate = tab.key.startsWith(QStringLiteral("SIMULATE_"));
    simulateTabs += simulate ? 1 : 0;
    if (tab.key == QStringLiteral("BUILD")) {
      const mitcad::LayoutGroup& last = tab.groups.back();
      CHECK(last.key == QStringLiteral("DELETE") && last.keep && last.entries.size() == 1);
      CHECK(last.entries.back().id == QStringLiteral("build.delete") && last.entries.back().button);
      CHECK(std::count_if(tab.groups.begin(), tab.groups.end(),
                          [](const mitcad::LayoutGroup& group) { return group.keep; }) == 1);
      continue;
    }
    int kept = 0;
    for (const mitcad::LayoutGroup& group : tab.groups) {
      if (!group.keep) {
        continue;
      }
      ++kept;
      CHECK(group.key == QStringLiteral("SOLVE"));
      CHECK(std::any_of(group.entries.begin(), group.entries.end(), [](const LayoutEntry& entry) {
        return entry.id == QStringLiteral("simulate.solve") && entry.button;
      }));
    }
    CHECK(kept == (simulate ? 1 : 0));
  }
  // Some there are; which ones, the list of all tabs above says.
  CHECK(simulateTabs > 0);
}

void customizeTests() {
  // The tabs' menu and Customize Toolbar… (mitcad#1975): a hidden tab is
  // kept in the layer and read back; Reset Toolbar drops one tab's changes
  // and pins only; a button set back as the default leaves no change.
  QString error;
  LayoutUserLayer layer;
  layer.setTabHidden(QStringLiteral("SURFACE"), true);
  layer.setTabHidden(QStringLiteral("SURFACE"), true);
  CHECK(layer.hiddenTabs == QStringList{QStringLiteral("SURFACE")});
  CHECK(!layer.isEmpty());
  const LayoutUserLayer read = LayoutUserLayer::fromJson(layer.toJson(), &error);
  CHECK(error.isEmpty() && read.hiddenTabs == layer.hiddenTabs);
  layer.setTabHidden(QStringLiteral("SURFACE"), false);
  CHECK(layer.isEmpty());

  const QString insert = QStringLiteral("SKETCH/INSERT");
  const QString create = QStringLiteral("SOLID/CREATE");
  layer.setGroupHidden(insert, true);
  layer.setGroupHidden(insert, true);
  CHECK(!layer.isEmpty());
  CHECK(layer.hiddenGroups == QStringList{insert});
  CHECK(LayoutUserLayer::fromJson(layer.toJson(), &error).hiddenGroups == layer.hiddenGroups);
  CHECK(error.isEmpty());
  layer.setGroupHidden(insert, false);
  CHECK(layer.isEmpty());

  LayoutUserLayer tabs;
  tabs.setButton(QStringLiteral("SOLID/CREATE"), QStringLiteral("solid.sweep"), true);
  tabs.hide(QStringLiteral("SOLID/CREATE/Pattern"), QStringLiteral("solid.circular_pattern"));
  tabs.setButton(QStringLiteral("SURFACE/MODIFY"), QStringLiteral("surface.stitch"), true);
  tabs.add(QStringLiteral("menu/TOOLS"), QStringLiteral("solid.sweep"));
  tabs.pins.insert(QStringLiteral("SOLID"), {QStringLiteral("solid.loft")});
  tabs.pins.insert(QStringLiteral("MAKE_PRINT"), {QStringLiteral("make.plates")});
  tabs.setTabHidden(QStringLiteral("MANAGE"), true);
  tabs.setGroupHidden(create, true);
  tabs.setGroupHidden(insert, true);
  tabs.resetTab(QStringLiteral("SOLID"));
  CHECK(tabs.changes.size() == 2);
  CHECK(tabs.changes.front().place == QStringLiteral("SURFACE/MODIFY"));
  CHECK(tabs.changes.back().place == QStringLiteral("menu/TOOLS"));
  CHECK(!tabs.pins.contains(QStringLiteral("SOLID")) && tabs.pins.contains(QStringLiteral("MAKE_PRINT")));
  CHECK(tabs.hiddenTabs == QStringList{QStringLiteral("MANAGE")});
  CHECK(tabs.hiddenGroups == QStringList{insert});
  tabs.resetTab(QStringLiteral("SURFACE"));
  CHECK(tabs.changes.size() == 1);

  // A tab whose name begins another tab's: Sketch's reset leaves Sketch
  // Mode as it is.
  LayoutUserLayer sketch;
  sketch.setButton(QStringLiteral("SKETCH/CREATE"), QStringLiteral("solid.sweep"), true);
  sketch.setButton(QStringLiteral("SKETCH MODE/CREATE"), QStringLiteral("solid.sweep"), true);
  sketch.setGroupHidden(insert, true);
  sketch.setGroupHidden(QStringLiteral("SKETCH MODE/MODIFY"), true);
  sketch.resetTab(QStringLiteral("SKETCH"));
  CHECK(sketch.changes.size() == 1 && sketch.changes.front().place == QStringLiteral("SKETCH MODE/CREATE"));
  CHECK(sketch.hiddenGroups == QStringList{QStringLiteral("SKETCH MODE/MODIFY")});

  LayoutUserLayer button;
  button.setButton(QStringLiteral("SOLID/CREATE"), QStringLiteral("solid.sweep"), true);
  button.resetButton(QStringLiteral("SOLID/CREATE"), QStringLiteral("solid.sweep"));
  CHECK(button.isEmpty());
}

void renamedTabTests() {
  // A layer saved while the Sheet Parts tab was SHEET METAL (mitcad#2602):
  // its changes, pins and hidden tab are read under the tab's key now, and
  // its button change applies to the shipped layout's Sheet Parts tab.
  const QByteArray saved = R"({"version": 1,
    "changes": [{"op": "button", "place": "SHEET METAL/MODIFY", "id": "sheet.unfold", "on": false},
                {"op": "button", "place": "SOLID/CREATE", "id": "solid.sweep", "on": true}],
    "pins": {"SHEET METAL": ["sheet.hem"], "SHEET PARTS": ["sheet.hem", "sheet.fold"]},
    "hiddenTabs": ["SHEET METAL", "SHEET PARTS", "SURFACE"]})";
  QString error;
  const LayoutUserLayer layer = LayoutUserLayer::fromJson(QJsonDocument::fromJson(saved).object(), &error);
  CHECK(error.isEmpty());
  CHECK(layer.changes.size() == 2);
  CHECK(layer.changes.front().place == QStringLiteral("SHEET PARTS/MODIFY"));
  CHECK(layer.changes.back().place == QStringLiteral("SOLID/CREATE"));
  CHECK(!layer.pins.contains(QStringLiteral("SHEET METAL")));
  CHECK(layer.pins.value(QStringLiteral("SHEET PARTS")) ==
        (QStringList{QStringLiteral("sheet.hem"), QStringLiteral("sheet.fold")}));
  CHECK(layer.hiddenTabs == (QStringList{QStringLiteral("SHEET PARTS"), QStringLiteral("SURFACE")}));
  // Saved again under the new key only.
  const QByteArray again = QJsonDocument(layer.toJson()).toJson(QJsonDocument::Compact);
  CHECK(!again.contains("SHEET METAL"));

  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  const CommandLayout defaults = CommandLayout::fromJson(QJsonDocument::fromJson(file.readAll()).object(), &error);
  CHECK(error.isEmpty());
  CHECK(defaults.hasButton(QStringLiteral("SHEET PARTS/MODIFY"), QStringLiteral("sheet.unfold")));
  const CommandLayout applied = layer.applied(defaults);
  CHECK(!applied.hasButton(QStringLiteral("SHEET PARTS/MODIFY"), QStringLiteral("sheet.unfold")));
  CHECK(applied.hasButton(QStringLiteral("SHEET PARTS/MODIFY"), QStringLiteral("sheet.flat_pattern")));
}

// The groups of a tab, in order.
QStringList groupsOf(const CommandLayout& layout, const QString& tab) {
  QStringList keys;
  if (const mitcad::LayoutTab* found = layout.tab(tab)) {
    for (const mitcad::LayoutGroup& group : found->groups) {
      keys << group.key;
    }
  }
  return keys;
}

void movedGroupTests(const QTemporaryDir& directory) {
  // A layer saved while the Assemble group was on the Solid tab only
  // (before mitcad#2690): its changes of the group also apply to Assembly ›
  // Assemble, and stay Solid's, whose group is back (mitcad#2859); the
  // user's order of Solid's groups, the other changes and the pins stay as
  // they were; done once. Against a default without the group on Solid
  // (as mitcad#2690 had it) they move, and Solid's order is kept without
  // the group.
  QString error;
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  const QByteArray shipped = file.readAll();
  const CommandLayout defaults = CommandLayout::fromJson(QJsonDocument::fromJson(shipped).object(), &error);
  CHECK(error.isEmpty());
  const QByteArray saved = R"({"version": 1,
    "changes": [{"op": "button", "place": "SOLID/ASSEMBLE", "id": "assemble.constraint_one", "on": false},
                {"op": "add", "place": "SOLID/ASSEMBLE", "id": "solid.move", "after": "assemble.joint"},
                {"op": "hide", "place": "SOLID/ASSEMBLE", "id": "assemble.motion_link"},
                {"op": "button", "place": "SOLID/CREATE", "id": "solid.sweep", "on": true},
                {"op": "group", "place": "SOLID", "id": "INSPECT", "after": "ASSEMBLE"}],
    "pins": {"SOLID": ["assemble.drive_joint", "solid.loft"]}})";
  LayoutUserLayer layer = LayoutUserLayer::fromJson(QJsonDocument::fromJson(saved).object(), &error);
  CHECK(error.isEmpty() && layer.changes.size() == 5);
  CHECK(layer.moveGroupToTab(defaults, QStringLiteral("SOLID"), QStringLiteral("ASSEMBLY"), QStringLiteral("ASSEMBLE"),
                             QStringLiteral("MODIFY")));
  CHECK(layer.changes.size() == 8);
  CHECK(layer.pins.value(QStringLiteral("SOLID")) ==
        (QStringList{QStringLiteral("assemble.drive_joint"), QStringLiteral("solid.loft")}));
  const CommandLayout applied = layer.applied(defaults);
  for (const char* place : {"SOLID/ASSEMBLE", "ASSEMBLY/ASSEMBLE"}) {
    const std::vector<LayoutEntry>* assemble = applied.entries(QString::fromLatin1(place));
    CHECK(!hasButton(assemble, QStringLiteral("assemble.constraint_one")));
    CHECK(hasButton(assemble, QStringLiteral("assemble.joint")));
    const QStringList ids = idsOf(assemble);
    CHECK(ids.indexOf(QStringLiteral("solid.move")) == ids.indexOf(QStringLiteral("assemble.joint")) + 1);
    CHECK(!ids.contains(QStringLiteral("assemble.motion_link")));
  }
  CHECK(hasButton(applied.entries(QStringLiteral("SOLID/CREATE")), QStringLiteral("solid.sweep")));
  // Inspect after Assemble, which follows Modify, as the user had it.
  QStringList solid = groupsOf(defaults, QStringLiteral("SOLID"));
  CHECK(solid.indexOf(QStringLiteral("ASSEMBLE")) == solid.indexOf(QStringLiteral("MODIFY")) + 1);
  solid.removeAll(QStringLiteral("INSPECT"));
  solid.insert(solid.indexOf(QStringLiteral("ASSEMBLE")) + 1, QStringLiteral("INSPECT"));
  CHECK(groupsOf(applied, QStringLiteral("SOLID")) == solid);
  // Upgraded already: nothing more to do.
  CHECK(!layer.moveGroupToTab(defaults, QStringLiteral("SOLID"), QStringLiteral("ASSEMBLY"),
                              QStringLiteral("ASSEMBLE"), QStringLiteral("MODIFY")));
  CHECK(layer.changes.size() == 8);

  // The group itself moved: kept, Solid's group is there.
  LayoutUserLayer moved;
  mitcad::LayoutChange last;
  last.op = mitcad::LayoutChange::Op::Group;
  last.place = QStringLiteral("SOLID");
  last.id = QStringLiteral("ASSEMBLE");
  last.after = QStringLiteral("INSERT");
  moved.changes.push_back(last);
  CHECK(!moved.moveGroupToTab(defaults, QStringLiteral("SOLID"), QStringLiteral("ASSEMBLY"),
                              QStringLiteral("ASSEMBLE"), QStringLiteral("MODIFY")));
  CHECK(moved.changes.size() == 1);

  // A default with no Assemble group on Solid at all (as mitcad#2690 had
  // it): the changes moved, the user's order of Solid's groups kept
  // without the group.
  CommandLayout earlier = defaults;
  for (mitcad::LayoutTab& tab : earlier.tabs) {
    if (tab.key == QStringLiteral("SOLID")) {
      tab.groups.erase(std::remove_if(tab.groups.begin(), tab.groups.end(),
                                      [](const mitcad::LayoutGroup& group) {
                                        return group.key == QStringLiteral("ASSEMBLE");
                                      }),
                       tab.groups.end());
    }
  }
  LayoutUserLayer before = LayoutUserLayer::fromJson(QJsonDocument::fromJson(saved).object(), &error);
  CHECK(before.moveGroupToTab(earlier, QStringLiteral("SOLID"), QStringLiteral("ASSEMBLY"), QStringLiteral("ASSEMBLE"),
                              QStringLiteral("MODIFY")));
  const QByteArray moveds = QJsonDocument(before.toJson()).toJson(QJsonDocument::Compact);
  CHECK(!moveds.contains("\"ASSEMBLE\"") && !moveds.contains("SOLID/ASSEMBLE"));
  CHECK(!hasButton(before.applied(earlier).entries(QStringLiteral("ASSEMBLY/ASSEMBLE")),
                   QStringLiteral("assemble.constraint_one")));
  QStringList solidBefore = groupsOf(earlier, QStringLiteral("SOLID"));
  solidBefore.removeAll(QStringLiteral("INSPECT"));
  solidBefore.insert(solidBefore.indexOf(QStringLiteral("MODIFY")) + 1, QStringLiteral("INSPECT"));
  CHECK(groupsOf(before.applied(earlier), QStringLiteral("SOLID")) == solidBefore);
  // The group itself moved: Solid's other groups in the default's order
  // without it, so no move is left.
  LayoutUserLayer movedBefore;
  movedBefore.changes.push_back(last);
  CHECK(movedBefore.moveGroupToTab(earlier, QStringLiteral("SOLID"), QStringLiteral("ASSEMBLY"),
                                   QStringLiteral("ASSEMBLE"), QStringLiteral("MODIFY")));
  CHECK(movedBefore.changes.empty());

  // A default without the group on the Assembly tab (a test's small
  // layout): left as it is.
  const CommandLayout without = CommandLayout::fromJson(QJsonDocument::fromJson(QByteArray(kSmallLayout)).object(), &error);
  LayoutUserLayer kept = LayoutUserLayer::fromJson(QJsonDocument::fromJson(saved).object(), &error);
  CHECK(!kept.moveGroupToTab(without, QStringLiteral("SOLID"), QStringLiteral("ASSEMBLY"), QStringLiteral("ASSEMBLE"),
                             QStringLiteral("MODIFY")));
  CHECK(kept.changes.front().place == QStringLiteral("SOLID/ASSEMBLE"));

  // At the start: upgraded, saved and logged once; the next start (the
  // layer now of the current version) does nothing.
  const QString path = directory.filePath(QStringLiteral("shipped.json"));
  QFile copy(path);
  CHECK(copy.open(QIODevice::WriteOnly | QIODevice::Truncate));
  copy.write(shipped);
  copy.close();
  QSettings().setValue(CommandLayoutStore::settingsKey(), QString::fromUtf8(saved));
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  {
    CommandLayoutStore store(path);
    CHECK(!hasButton(store.layout().entries(QStringLiteral("ASSEMBLY/ASSEMBLE")),
                     QStringLiteral("assemble.constraint_one")));
    CHECK(!hasButton(store.layout().entries(QStringLiteral("SOLID/ASSEMBLE")),
                     QStringLiteral("assemble.constraint_one")));
    CHECK(groupsOf(store.layout(), QStringLiteral("SOLID")) == solid);
    CHECK(store.userLayer().changes.size() == 8);
  }
  {
    CommandLayoutStore again(path);
    CHECK(groupsOf(again.layout(), QStringLiteral("SOLID")) == solid);
    CHECK(again.userLayer().changes.size() == 8);
  }
  qInstallMessageHandler(previous);
  CHECK(logged.filter(QStringLiteral("Layout: the user's changes of SOLID/ASSEMBLE also applied to ASSEMBLY/ASSEMBLE"))
            .size() == 1);
  CHECK(QSettings().value(CommandLayoutStore::settingsKey()).toString().contains(QStringLiteral("ASSEMBLY/ASSEMBLE")));
  QSettings().remove(CommandLayoutStore::settingsKey());
}

// Motion Study from the Assemble groups to the Inspect groups (mitcad#7585):
// what the user did with it there goes with it once, through the store.
void motionStudyTests() {
  const QString study = QStringLiteral("assemble.motion_study");
  const QString solid = QStringLiteral("SOLID/INSPECT");
  const QString assembly = QStringLiteral("ASSEMBLY/INSPECT");
  // The layer of a start on `saved`, then of a second one: the same.
  const auto started = [](const char* saved) {
    QSettings().setValue(CommandLayoutStore::settingsKey(), QString::fromUtf8(saved));
    const CommandLayoutStore store;
    const QJsonObject once = store.userLayer().toJson();
    const CommandLayoutStore again;
    CHECK(again.userLayer().toJson() == once);
    return store.userLayer();
  };
  const CommandLayout defaults = CommandLayoutStore().defaults();
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);

  // A button on Solid and one on Assembly, a pin in each group, the button's
  // place in Assembly's row, a command added after it, and an order of the
  // Assembly tab's groups.
  const LayoutUserLayer shown = started(R"({"version": 4,
    "changes": [{"op": "button", "place": "SOLID/ASSEMBLE", "id": "assemble.motion_study", "on": true},
                {"op": "button", "place": "ASSEMBLY/ASSEMBLE", "id": "assemble.motion_study", "on": true},
                {"op": "add", "place": "ASSEMBLY/ASSEMBLE", "id": "solid.move", "after": "assemble.motion_study"},
                {"op": "group", "place": "ASSEMBLY", "id": "ASSEMBLE", "after": "INSERT"}],
    "buttonOrder": {"ASSEMBLY/ASSEMBLE": ["assemble.motion_study", "assemble.joint", "solid.new_component"]},
    "pins": {"SOLID": ["solid.loft", "assemble.motion_study@ASSEMBLE", "solid.sweep"],
             "ASSEMBLY": ["assemble.motion_study", "assemble.pose"]}})");
  const CommandLayout applied = shown.applied(defaults);
  CHECK(applied.hasButton(solid, study));
  CHECK(applied.hasButton(assembly, study));
  for (const char* place : {"SOLID/ASSEMBLE", "ASSEMBLY/ASSEMBLE"}) {
    CHECK(!idsOf(applied.entries(QString::fromLatin1(place))).contains(study));
  }
  const QStringList assemble = idsOf(applied.entries(QStringLiteral("ASSEMBLY/ASSEMBLE")));
  CHECK(assemble.indexOf(QStringLiteral("solid.move")) == assemble.indexOf(QStringLiteral("assemble.animate_joint")) + 1);
  CHECK(shown.buttonOrder(QStringLiteral("ASSEMBLY/ASSEMBLE")) ==
        (QStringList{QStringLiteral("assemble.joint"), QStringLiteral("solid.new_component")}));
  // Its pin on Solid at its place among the others; none on Assembly beside
  // the button it has there.
  CHECK(shown.pins.value(QStringLiteral("SOLID")) ==
        (QStringList{QStringLiteral("solid.loft"), study + QStringLiteral("@INSPECT"), QStringLiteral("solid.sweep")}));
  CHECK(shown.pins.value(QStringLiteral("ASSEMBLY")) == QStringList{QStringLiteral("assemble.pose")});
  // Assemble after Insert as the user had it, Inspect after Assemble.
  CHECK(groupsOf(applied, QStringLiteral("ASSEMBLY")) ==
        (QStringList{QStringLiteral("INSERT"), QStringLiteral("ASSEMBLE"), QStringLiteral("INSPECT"),
                     QStringLiteral("SELECT")}));
  // Logged once for each tab and once for the order, over two starts.
  for (const char* line : {"Layout: the user's changes of assemble.motion_study in ASSEMBLY/ASSEMBLE applied to "
                           "ASSEMBLY/INSPECT",
                           "Layout: the user's changes of assemble.motion_study in SOLID/ASSEMBLE applied to "
                           "SOLID/INSPECT",
                           "Layout: the user's order of ASSEMBLY's groups kept with INSPECT"}) {
    CHECK(logged.filter(QString::fromLatin1(line)).size() == 1);
  }

  // Hidden on Assembly; on Solid moved by the user from Assemble to Inspect
  // with a button of its own.
  const LayoutUserLayer hidden = started(R"({"version": 4,
    "changes": [{"op": "hide", "place": "ASSEMBLY/ASSEMBLE", "id": "assemble.motion_study"},
                {"op": "hide", "place": "SOLID/ASSEMBLE", "id": "assemble.motion_study"},
                {"op": "add", "place": "SOLID/INSPECT", "id": "assemble.motion_study"},
                {"op": "button", "place": "SOLID/INSPECT", "id": "assemble.motion_study", "on": true}]})");
  const CommandLayout without = hidden.applied(defaults);
  CHECK(!idsOf(without.entries(assembly)).contains(study));
  CHECK(without.hasButton(solid, study));
  CHECK(hidden.changes.size() == 2);
  // Shown again by the user: not hidden anew at the next start.
  LayoutUserLayer back = hidden;
  back.add(assembly, study);
  {
    CommandLayoutStore store;
    store.setUserLayer(back);
  }
  CHECK(CommandLayoutStore().layout().hasButton(assembly, study));

  // Moved within the Assemble group (hidden and added again): shown.
  const LayoutUserLayer within = started(R"({"version": 4,
    "changes": [{"op": "hide", "place": "SOLID/ASSEMBLE", "id": "assemble.motion_study"},
                {"op": "add", "place": "SOLID/ASSEMBLE", "id": "assemble.motion_study", "after": "assemble.joint"}]})");
  CHECK(within.changes.empty());

  // A layer of this version: the user put it back into Assemble themselves.
  const LayoutUserLayer own = started(R"({"version": 5,
    "changes": [{"op": "add", "place": "ASSEMBLY/ASSEMBLE", "id": "assemble.motion_study"}]})");
  CHECK(own.changes.size() == 1);
  CHECK(idsOf(own.applied(defaults).entries(QStringLiteral("ASSEMBLY/ASSEMBLE"))).contains(study));
  qInstallMessageHandler(previous);
  QSettings().remove(CommandLayoutStore::settingsKey());
}

void storeTests(const QTemporaryDir& directory) {
  const QString path = writeLayout(directory);
  QSettings().remove(CommandLayoutStore::settingsKey());
  const int before = CommandLayoutStore::loadCount();
  CommandLayoutStore store(path);
  // Read once at the start.
  CHECK(CommandLayoutStore::loadCount() == before + 1);
  CHECK(store.notice().isEmpty());
  CHECK(store.layout().toJson() == store.defaults().toJson());
  // A command's home as looked up is the default layout's (mitcad#7101).
  for (const QString& id : store.defaults().placedCommands()) {
    CHECK(store.defaultHome(id).tab == store.defaults().home(id).tab);
    CHECK(store.defaultHome(id).group == store.defaults().home(id).group);
  }
  // None for one listed as unplaced, nor for one the layout does not name.
  CHECK(store.defaultHome(QStringLiteral("solid.hidden_tool")).isEmpty());
  CHECK(store.defaultHome(QStringLiteral("solid.not_in_layout")).isEmpty());

  // Menus opened, groups' menus, tabs switched, the command search: the
  // layout held is asked, nothing is read.
  for (int i = 0; i < 100; ++i) {
    CHECK(store.layout().group(QStringLiteral("SOLID"), QStringLiteral("CREATE")) != nullptr);
    CHECK(store.layout().menu(QStringLiteral("FILE")) != nullptr);
    CHECK(store.layout().home(QStringLiteral("solid.sweep")).group == QStringLiteral("CREATE"));
    CHECK(!store.layout().placedCommands().isEmpty());
  }
  CHECK(CommandLayoutStore::loadCount() == before + 1);

  // A change: once more, saved, and the layout follows.
  int signals_ = 0;
  QObject::connect(&store, &CommandLayoutStore::changed, [&signals_] { ++signals_; });
  LayoutUserLayer layer;
  const QString modify = QStringLiteral("SOLID/MODIFY");
  layer.move(QStringLiteral("SOLID/CREATE"), QStringLiteral("SOLID/MODIFY"), QStringLiteral("solid.sweep"));
  layer.setGroupHidden(modify, true);
  store.setUserLayer(layer);
  CHECK(CommandLayoutStore::loadCount() == before + 2);
  CHECK(signals_ == 1);
  CHECK(store.layout().home(QStringLiteral("solid.sweep")).group == QStringLiteral("MODIFY"));
  CHECK(QSettings().contains(CommandLayoutStore::settingsKey()));
  for (int i = 0; i < 100; ++i) {
    CHECK(store.layout().home(QStringLiteral("solid.sweep")).group == QStringLiteral("MODIFY"));
  }
  CHECK(CommandLayoutStore::loadCount() == before + 2);

  // Kept across sessions.
  CommandLayoutStore again(path);
  CHECK(again.layout().home(QStringLiteral("solid.sweep")).group == QStringLiteral("MODIFY"));
  CHECK(again.userLayer().hiddenGroups == QStringList{modify});
  CHECK(CommandLayoutStore::loadCount() == before + 3);

  // Restored: the default again, the setting gone.
  store.restoreDefault();
  CHECK(!QSettings().contains(CommandLayoutStore::settingsKey()));
  CHECK(store.layout().toJson() == store.defaults().toJson());
  CHECK(signals_ == 2);

  // Import Settings: read again only when the settings hold another layer.
  const int beforeImport = CommandLayoutStore::loadCount();
  CHECK(!store.reloadIfChanged());
  CHECK(CommandLayoutStore::loadCount() == beforeImport);
  QSettings().setValue(CommandLayoutStore::settingsKey(),
                       QString::fromUtf8(QJsonDocument(layer.toJson()).toJson(QJsonDocument::Compact)));
  CHECK(store.reloadIfChanged());
  CHECK(CommandLayoutStore::loadCount() == beforeImport + 1);
  CHECK(store.layout().home(QStringLiteral("solid.sweep")).group == QStringLiteral("MODIFY"));
  CHECK(!store.reloadIfChanged());

  // A malformed layer of the user's: the default with a notice in words.
  QSettings().setValue(CommandLayoutStore::settingsKey(), QStringLiteral("{\"changes\": 3"));
  store.reload();
  CHECK(!store.notice().isEmpty());
  CHECK(store.layout().toJson() == store.defaults().toJson());
  QSettings().remove(CommandLayoutStore::settingsKey());
}

// Commands not offered on this computer (mitcad#7161): on no toolbar and in
// no menu, a group of nothing else gone, the user's layer as it was.
void withheldTests(const QTemporaryDir& directory) {
  const QString path = writeLayout(directory);
  QSettings().remove(CommandLayoutStore::settingsKey());
  CommandLayoutStore store(path);
  int signals_ = 0;
  QObject::connect(&store, &CommandLayoutStore::changed, [&signals_] { ++signals_; });
  const QString solid = QStringLiteral("SOLID");
  const QString create = QStringLiteral("CREATE");
  const QString modify = QStringLiteral("MODIFY");
  LayoutUserLayer layer;
  layer.move(QStringLiteral("SOLID/CREATE"), QStringLiteral("SOLID/MODIFY"), QStringLiteral("solid.sweep"));
  store.setUserLayer(layer);
  CHECK(signals_ == 1);

  store.setWithheld({QStringLiteral("solid.sweep"), QStringLiteral("solid.circular_pattern"),
                     QStringLiteral("file.old_save")});
  CHECK(signals_ == 2);
  CHECK(!store.layout().placedCommands().contains(QStringLiteral("solid.sweep")));
  CHECK(!store.layout().placedCommands().contains(QStringLiteral("solid.circular_pattern")));
  CHECK(store.layout().placedCommands().contains(QStringLiteral("solid.rectangular_pattern")));
  const LayoutEntry* file = store.layout().menu(QStringLiteral("FILE"));
  CHECK(file != nullptr && !idsOf(&file->entries).contains(QStringLiteral("file.old_save")));
  CHECK(store.layout().group(solid, modify) != nullptr);
  // The same again changes nothing; the default and the layer keep them.
  store.setWithheld(QStringList(store.withheld()));
  CHECK(signals_ == 2);
  CHECK(store.defaults().placedCommands().contains(QStringLiteral("solid.sweep")));
  CHECK(!store.userLayer().changes.empty());

  // Every command of a group: no group.
  store.setWithheld(idsOf(store.defaults().entries(QStringLiteral("SOLID/CREATE"))));
  CHECK(store.layout().group(solid, create) == nullptr);
  CHECK(store.layout().group(solid, modify) != nullptr);

  // Offered again: where the user had put it.
  store.setWithheld({});
  CHECK(store.withheld().isEmpty());
  CHECK(store.layout().home(QStringLiteral("solid.sweep")).group == modify);
  CHECK(store.layout().group(solid, create) != nullptr);
  QSettings().remove(CommandLayoutStore::settingsKey());
}

// An unfinished feature (mitcad#7998), hidden from the start: its tab and its
// commands gone, also beside others withheld, and there again with the option;
// the default and the user's layer keep them.
void unfinishedTests(const QTemporaryDir& directory) {
  const QString path = writeLayout(directory);
  QSettings().remove(CommandLayoutStore::settingsKey());
  const QString solid = QStringLiteral("SOLID");
  const QString sweep = QStringLiteral("solid.sweep");
  unfinished::Hidden hidden;
  hidden.features = QStringList{QStringLiteral("sweep")};
  hidden.commands = QStringList{sweep};
  unfinished::state() = hidden;
  CommandLayoutStore store(path);
  CHECK(!store.layout().placedCommands().contains(sweep));
  CHECK(store.layout().placedCommands().contains(QStringLiteral("solid.rectangular_pattern")));
  store.setWithheld({QStringLiteral("solid.rectangular_pattern")});
  CHECK(!store.layout().placedCommands().contains(sweep));
  CHECK(!store.layout().placedCommands().contains(QStringLiteral("solid.rectangular_pattern")));
  CHECK(store.withheld() == QStringList{QStringLiteral("solid.rectangular_pattern")});
  CHECK(store.defaults().placedCommands().contains(sweep));

  hidden.tabs = QStringList{solid};
  unfinished::state() = hidden;
  store.setWithheld({});
  CHECK(store.layout().tab(solid) == nullptr);
  CHECK(store.defaults().tab(solid) != nullptr);
  CHECK(unfinished::withoutHiddenTabs({solid, QStringLiteral("MESH")}) == QStringList{QStringLiteral("MESH")});

  unfinished::state() = unfinished::Hidden();
  CommandLayoutStore shown(path);
  CHECK(shown.layout().placedCommands().contains(sweep));
  CHECK(shown.layout().tab(solid) != nullptr);
  QSettings().remove(CommandLayoutStore::settingsKey());
}

void pinMigrationTests(const QTemporaryDir& directory) {
  const QString path = writeLayout(directory);
  QSettings().remove(CommandLayoutStore::settingsKey());
  // An earlier version's toolbar pins, per tab (a list as an INI file reads
  // an unquoted "a,b").
  QSettings().setValue(QStringLiteral("toolbarPins/SOLID"), QStringLiteral("solid.sweep,solid.loft"));
  QSettings().setValue(QStringLiteral("toolbarPins/BUILD"),
                       QStringList{QStringLiteral("build.profile"), QStringLiteral("build.panel")});
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  {
    // The start: moved into the user layer in their order, the old keys
    // gone, logged once.
    CommandLayoutStore store(path);
    CHECK(store.pins(QStringLiteral("SOLID")) == (QStringList{QStringLiteral("solid.sweep"), QStringLiteral("solid.loft")}));
    CHECK(store.pins(QStringLiteral("BUILD")) ==
          (QStringList{QStringLiteral("build.profile"), QStringLiteral("build.panel")}));
    CHECK(store.layout().toJson() == store.defaults().toJson()); // pins place nothing
  }
  CHECK(!QSettings().contains(QStringLiteral("toolbarPins/SOLID")));
  CHECK(!QSettings().contains(QStringLiteral("toolbarPins/BUILD")));
  CHECK(QSettings().contains(CommandLayoutStore::settingsKey()));
  CHECK(logged.filter(QStringLiteral("Layout: moved 4 toolbar pins into the user layer")).size() == 1);
  // A second start: nothing to move, the pins as they were.
  logged.clear();
  {
    CommandLayoutStore again(path);
    CHECK(again.pins(QStringLiteral("SOLID")) == (QStringList{QStringLiteral("solid.sweep"), QStringLiteral("solid.loft")}));
    CHECK(again.pinTabs() == (QStringList{QStringLiteral("BUILD"), QStringLiteral("SOLID")}));
    // A change of the pins is saved in the layer, without a load.
    const int before = CommandLayoutStore::loadCount();
    again.setPins(QStringLiteral("SOLID"), {QStringLiteral("solid.loft")});
    CHECK(CommandLayoutStore::loadCount() == before);
    again.setPins(QStringLiteral("BUILD"), {});
    CHECK(again.pinTabs() == QStringList{QStringLiteral("SOLID")});
  }
  qInstallMessageHandler(previous);
  CHECK(logged.filter(QStringLiteral("toolbar pins into the user layer")).isEmpty());
  CommandLayoutStore third(path);
  CHECK(third.pins(QStringLiteral("SOLID")) == QStringList{QStringLiteral("solid.loft")});
  // Restored: no pins either.
  third.restoreDefault();
  CHECK(third.pinTabs().isEmpty());
  CHECK(!QSettings().contains(CommandLayoutStore::settingsKey()));
}

// The entries of a place as written in the layout file: command ids, "-",
// a submenu as "[KEY: …]" and an extra as "{key}".
QString shape(const std::vector<LayoutEntry>* entries) {
  QStringList parts;
  if (entries == nullptr) {
    return QString();
  }
  for (const LayoutEntry& entry : *entries) {
    switch (entry.kind) {
    case LayoutEntry::Kind::Command:
      parts.append(entry.id);
      break;
    case LayoutEntry::Kind::Separator:
      parts.append(QStringLiteral("-"));
      break;
    case LayoutEntry::Kind::Submenu:
      parts.append(QStringLiteral("[%1: %2]").arg(entry.id, shape(&entry.entries)));
      break;
    case LayoutEntry::Kind::Extra:
      parts.append(QStringLiteral("{%1}").arg(entry.id));
      break;
    }
  }
  return parts.join(QStringLiteral(", "));
}

CommandLayout shippedLayout() {
  QFile file(QStringLiteral(":/layout/default.json"));
  CHECK(file.open(QIODevice::ReadOnly));
  QString error;
  const CommandLayout layout = CommandLayout::fromJson(QJsonDocument::fromJson(file.readAll()).object(), &error);
  CHECK(error.isEmpty());
  return layout;
}

// The File menu of mitcad#2628: designs, projects and sharing apart; the
// commands that left it are still commands (on no toolbar, by the command
// search, MCP and their keys); New Design is the preset chooser and Quick
// New (file.new_design) left the menu (mitcad#2781); Create Drawing… with
// the drawing's commands.
void fileMenuTests() {
  const CommandLayout layout = shippedLayout();
  CHECK(shape(layout.entries(QStringLiteral("menu/FILE"))) ==
        QStringLiteral("file.new_with_preset, file.new_project, file.open, {recent}, file.close, -, file.save, "
                       "file.save_as, file.revert, file.save_version, file.version_history, file.design_properties, "
                       "file.design_instructions, file.review_ai_content, file.optimize_design, -, "
                       "[PROJECT: file.sync, file.remote_browser, file.project_settings, file.export_drawing_pack, "
                       "file.close_project], "
                       "[SHARE: cloud.publish_design, file.web_viewer, file.update_web_viewer], -, file.import, "
                       "file.export, file.print, file.drawing_book, -, file.exit"));
  for (const char* id :
       {"file.new_design", "file.open_from_project", "file.open_read_only", "file.open_project", "file.open_remote",
        "file.save_to_project", "file.check_remote", "file.export_script", "view.export_snapshot", "view.export_turntable",
        "file.export_drawing", "file.recover", "cloud.sign_in", "cloud.sign_out", "cloud.turn_on", "cloud.open",
        "cloud.new_project", "cloud.move_project", "cloud.retry", "cloud.pull", "cloud.rights"}) {
    CHECK(layout.unplaced.contains(QString::fromLatin1(id)));
  }
  CHECK(layout.entries(QStringLiteral("menu/FILE/MITCAD CLOUD")) == nullptr);
  // Create Drawing… is the Drawing tab's, in its Sheet group's menu.
  CHECK(layout.placesOf(QStringLiteral("file.create_drawing")) == QStringList{QStringLiteral("DRAWING/SHEET")});
  CHECK(!layout.hasButton(QStringLiteral("DRAWING/SHEET"), QStringLiteral("file.create_drawing")));
  // A separator between a drawing sketch's Finish Sketch and Cancel Sketch
  // (mitcad#6154).
  CHECK(shape(layout.entries(QStringLiteral("DRAWING/GEOMETRY")))
            .endsWith(QStringLiteral("drawing.sketch_finish, -, drawing.sketch_cancel")));
}

// The sketch blocks' commands (mitcad#6569): Edit, Explode, Finish and
// Cancel Block together in Modify's Blocks, their home; Finish Block and
// Cancel Block again as buttons of Finish Sketch, after its own two, only
// while a block is edited in place.
void sketchBlockTests() {
  const CommandLayout layout = shippedLayout();
  CHECK(shape(layout.entries(QStringLiteral("SKETCH/MODIFY")))
            .contains(QStringLiteral("sketch.create_block, [Blocks: sketch.edit_block, sketch.explode_block, "
                                     "sketch.finish_block, sketch.cancel_block], sketch.parameters")));
  const std::vector<LayoutEntry>* finish = layout.entries(QStringLiteral("SKETCH/FINISH SKETCH"));
  CHECK(shape(finish) ==
        QStringLiteral("sketch.finish, sketch.cancel, sketch.finish_block, sketch.cancel_block"));
  if (finish != nullptr) {
    for (const LayoutEntry& entry : *finish) {
      const bool block = entry.id.endsWith(QStringLiteral("_block"));
      CHECK(entry.button);
      CHECK(entry.repeat == block);
      CHECK(entry.during == (block ? QStringLiteral("block") : QString()));
    }
  }
  for (const char* id : {"sketch.finish_block", "sketch.cancel_block"}) {
    CHECK(layout.home(QString::fromLatin1(id)).group == QStringLiteral("MODIFY"));
  }
  // "while" is kept as the layout is written and read again.
  QString error;
  const CommandLayout again = CommandLayout::fromJson(layout.toJson(), &error);
  CHECK(error.isEmpty());
  const std::vector<LayoutEntry>* kept = again.entries(QStringLiteral("SKETCH/FINISH SKETCH"));
  CHECK(kept != nullptr && kept->size() == 4 && kept->back().during == QStringLiteral("block") &&
        kept->front().during.isEmpty());
}

// A drawing sketch's own tools (mitcad#6869): the last of the Sketch tab's
// Modify group, only while a sketch is edited on its sheet, and no longer
// on the Drawing tab, which is out of sight meanwhile.
void sheetSketchTests() {
  const CommandLayout layout = shippedLayout();
  const QString modify = QStringLiteral("SKETCH/MODIFY");
  const QString during = QStringLiteral("sheet_sketch");
  CHECK(shape(layout.entries(modify))
            .endsWith(QStringLiteral("sketch.parameters, drawing.sketch_line_type, drawing.sketch_hide, "
                                     "drawing.sketch_hatch, drawing.sketch_delete")));
  for (const char* id :
       {"drawing.sketch_line_type", "drawing.sketch_hide", "drawing.sketch_hatch", "drawing.sketch_delete"}) {
    const QString tool = QString::fromLatin1(id);
    CHECK(layout.placesOf(tool) == QStringList{modify});
    CHECK(layout.duringAt(modify, tool) == during);
  }
  CHECK(layout.duringAt(modify, QStringLiteral("sketch.trim")).isEmpty());
  CHECK(layout.duringAt(modify, QStringLiteral("sketch.finish_block")).isEmpty()); // its submenu's, always there
  CHECK(layout.duringAt(QStringLiteral("DRAWING/GEOMETRY"), QStringLiteral("drawing.sketch_hide")).isEmpty());
  // Moved by the user to another group, it still waits for such a sketch.
  LayoutUserLayer layer;
  const QString create = QStringLiteral("SKETCH/CREATE");
  layer.move(modify, create, QStringLiteral("drawing.sketch_hide"));
  const CommandLayout moved = layer.applied(layout);
  CHECK(moved.commandPlace(modify, QStringLiteral("drawing.sketch_hide")).isEmpty());
  CHECK(moved.duringAt(create, QStringLiteral("drawing.sketch_hide")) == during);
}

LayoutChange change(LayoutChange::Op op, const char* place, const char* id, const char* after = "") {
  LayoutChange made;
  made.op = op;
  made.place = QString::fromLatin1(place);
  made.id = QString::fromLatin1(id);
  made.after = QString::fromLatin1(after);
  return made;
}

// A layer of the File menu before mitcad#2628 moved to it once: what left
// the menu goes, what moved follows, the user's own changes stay.
void fileMenuMigrationTests(const QTemporaryDir& directory) {
  const CommandLayout defaults = shippedLayout();
  using Op = LayoutChange::Op;
  LayoutUserLayer layer;
  layer.version = 1;
  // Moved about in the old menu, now gone from it: dropped.
  layer.changes.push_back(change(Op::Hide, "menu/FILE", "file.export_script"));
  layer.changes.push_back(change(Op::Add, "menu/FILE", "file.export_script", "file.import"));
  layer.changes.push_back(change(Op::Hide, "menu/FILE/PROJECT", "file.check_remote"));
  layer.changes.push_back(change(Op::Add, "menu/FILE", "file.check_remote"));
  // A hide in the gone submenu: dropped; an order of it: dropped.
  layer.changes.push_back(change(Op::Hide, "menu/FILE/MITCAD CLOUD", "cloud.pull"));
  LayoutChange order;
  order.op = Op::Order;
  order.place = QStringLiteral("menu/FILE/MITCAD CLOUD");
  order.ids = QStringList{QStringLiteral("cloud.pull"), QStringLiteral("cloud.retry")};
  layer.changes.push_back(order);
  // A hide of an entry the new menu has elsewhere: follows it.
  layer.changes.push_back(change(Op::Hide, "menu/FILE/PROJECT", "file.web_viewer"));
  layer.changes.push_back(change(Op::Hide, "menu/FILE/MITCAD CLOUD", "cloud.publish_design"));
  // Still where it was: kept.
  layer.changes.push_back(change(Op::Hide, "menu/FILE", "file.design_properties"));
  // The user's own: kept, an addition to the gone submenu in File itself.
  layer.changes.push_back(change(Op::Add, "menu/FILE", "solid.extrude", "file.save"));
  layer.changes.push_back(change(Op::Add, "menu/FILE/MITCAD CLOUD", "tools.preferences"));
  // Other places: untouched.
  layer.changes.push_back(change(Op::Hide, "SOLID/CREATE", "solid.sweep"));
  layer.pins.insert(QStringLiteral("SOLID"), {QStringLiteral("solid.loft")});

  const int moved = layer.migrateFileMenu(defaults);
  CHECK(layer.version == LayoutUserLayer::kVersion);
  CHECK(moved == 9);
  QStringList left;
  for (const LayoutChange& kept : layer.changes) {
    left.append(QStringLiteral("%1 %2 %3")
                    .arg(kept.op == Op::Hide ? QStringLiteral("hide") : QStringLiteral("add"), kept.place, kept.id));
  }
  CHECK(left == (QStringList{QStringLiteral("hide menu/FILE/SHARE file.web_viewer"),
                             QStringLiteral("hide menu/FILE/SHARE cloud.publish_design"),
                             QStringLiteral("hide menu/FILE file.design_properties"),
                             QStringLiteral("add menu/FILE solid.extrude"),
                             QStringLiteral("add menu/FILE tools.preferences"),
                             QStringLiteral("hide SOLID/CREATE solid.sweep")}));
  CHECK(layer.pins.value(QStringLiteral("SOLID")) == QStringList{QStringLiteral("solid.loft")});
  const CommandLayout applied = layer.applied(defaults);
  const QStringList file = idsOf(applied.entries(QStringLiteral("menu/FILE")));
  CHECK(!file.contains(QStringLiteral("file.export_script")) && !file.contains(QStringLiteral("file.check_remote")));
  CHECK(!file.contains(QStringLiteral("file.web_viewer")) && !file.contains(QStringLiteral("file.design_properties")));
  CHECK(file.contains(QStringLiteral("file.close_project")) && file.contains(QStringLiteral("solid.extrude")));
  CHECK(file.contains(QStringLiteral("tools.preferences")));

  // In the store: moved once at the start and saved as the new version; a
  // second start leaves it.
  QFile shipped(QStringLiteral(":/layout/default.json"));
  CHECK(shipped.open(QIODevice::ReadOnly));
  const QString path = directory.filePath(QStringLiteral("shipped.json"));
  QFile copy(path);
  CHECK(copy.open(QIODevice::WriteOnly | QIODevice::Truncate));
  copy.write(shipped.readAll());
  copy.close();
  QJsonObject old{{QStringLiteral("version"), 1},
                  {QStringLiteral("changes"),
                   QJsonArray{QJsonObject{{QStringLiteral("op"), QStringLiteral("hide")},
                                          {QStringLiteral("place"), QStringLiteral("menu/FILE/PROJECT")},
                                          {QStringLiteral("id"), QStringLiteral("file.check_remote")}},
                              QJsonObject{{QStringLiteral("op"), QStringLiteral("add")},
                                          {QStringLiteral("place"), QStringLiteral("menu/FILE")},
                                          {QStringLiteral("id"), QStringLiteral("file.check_remote")}},
                              QJsonObject{{QStringLiteral("op"), QStringLiteral("add")},
                                          {QStringLiteral("place"), QStringLiteral("menu/TOOLS")},
                                          {QStringLiteral("id"), QStringLiteral("solid.extrude")}}}}};
  QSettings().setValue(CommandLayoutStore::settingsKey(),
                       QString::fromUtf8(QJsonDocument(old).toJson(QJsonDocument::Compact)));
  logged.clear();
  const QtMessageHandler previous = qInstallMessageHandler(collect);
  {
    CommandLayoutStore store(path);
    CHECK(store.userLayer().changes.size() == 1);
    CHECK(!idsOf(store.layout().entries(QStringLiteral("menu/FILE"))).contains(QStringLiteral("file.check_remote")));
    CHECK(idsOf(store.layout().entries(QStringLiteral("menu/TOOLS"))).contains(QStringLiteral("solid.extrude")));
  }
  CHECK(logged.filter(QStringLiteral("Layout: the user's layer moved to the File menu of version 3 (2 changes"))
            .size() == 1);
  const QJsonObject saved =
      QJsonDocument::fromJson(QSettings().value(CommandLayoutStore::settingsKey()).toString().toUtf8()).object();
  CHECK(saved.value(QStringLiteral("version")).toInt() == LayoutUserLayer::kVersion);
  logged.clear();
  {
    CommandLayoutStore again(path);
    CHECK(again.userLayer().changes.size() == 1);
  }
  qInstallMessageHandler(previous);
  CHECK(logged.filter(QStringLiteral("moved to the File menu")).isEmpty());
  QSettings().remove(CommandLayoutStore::settingsKey());
}

int commandLayoutTests() {
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("command_layout"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  shippedDefaultTests();
  resolveTests();
  userLayerTests();
  repeatTests();
  draftingSpaceTests();
  keepTests();
  customizeTests();
  renamedTabTests();
  movedGroupTests(directory);
  motionStudyTests();
  storeTests(directory);
  withheldTests(directory);
  unfinishedTests(directory);
  pinMigrationTests(directory);
  fileMenuTests();
  sketchBlockTests();
  sheetSketchTests();
  fileMenuMigrationTests(directory);
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(commandLayoutTests);
