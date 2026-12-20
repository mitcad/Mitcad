// SPDX-License-Identifier: MIT
// The Sketch Palette's Create section (mitcad#1027): without counts the
// defaults (those of them that exist), with counts the most started tools,
// the commands pinned on the Sketch tab first, always in the ribbon's order
// and at most 14; each start of a tool is counted in the settings
// (sketchToolCounts/<id>). The "…" menus (mitcad#5482): the group's
// commands without a button of the section, A to Z in the UI language.
#include "UnitTests.hpp"
#include "sketch/PaletteCreateTools.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QHash>
#include <QList>
#include <QLocale>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "palette_create_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::sketch::choosePaletteCreateTools;
using mitcad::sketch::kPaletteCreateCount;
using mitcad::sketch::PaletteCreateChoice;

QStringList ids(const QStringList& names) {
  QStringList result;
  for (const QString& name : names) {
    result.append(QStringLiteral("sketch.") + name);
  }
  return result;
}

// The Sketch tab's Create and Modify tools in the ribbon's order (Create:
// the Lines submenu, Point (mitcad#1545), the Rectangles, Circles, Arcs,
// Other Geometry, Text, Patterns and References submenus, then Dimension;
// Modify: Fillet, Blend Curve, Chamfer, Trim, ...).
const QStringList& ribbon() {
  static const QStringList order = ids(
      {QStringLiteral("line"), QStringLiteral("point"), QStringLiteral("rectangle"),
       QStringLiteral("rectangle_3pt"), QStringLiteral("rectangle_center"), QStringLiteral("circle"),
       QStringLiteral("circle_2pt"), QStringLiteral("circle_3pt"), QStringLiteral("arc"),
       QStringLiteral("arc_center"), QStringLiteral("arc_tangent"), QStringLiteral("ellipse"),
       QStringLiteral("polygon"), QStringLiteral("polygon_inscribed"), QStringLiteral("slot"),
       QStringLiteral("slot_overall"), QStringLiteral("spline"), QStringLiteral("spline_control"),
       QStringLiteral("text"), QStringLiteral("rectangular_pattern"), QStringLiteral("circular_pattern"),
       QStringLiteral("mirror"), QStringLiteral("project"), QStringLiteral("intersect"),
       QStringLiteral("dimension"), QStringLiteral("fillet"), QStringLiteral("blend_curve"),
       QStringLiteral("chamfer"), QStringLiteral("trim"), QStringLiteral("extend"), QStringLiteral("offset"), QStringLiteral("move")});
  return order;
}

// The defaults, in the ribbon's order.
const QStringList& defaultsInRibbonOrder() {
  static const QStringList order =
      ids({QStringLiteral("line"), QStringLiteral("point"), QStringLiteral("rectangle"), QStringLiteral("circle"),
           QStringLiteral("arc"), QStringLiteral("polygon"), QStringLiteral("slot"), QStringLiteral("spline"),
           QStringLiteral("mirror"), QStringLiteral("dimension"), QStringLiteral("fillet"), QStringLiteral("trim"),
           QStringLiteral("extend"), QStringLiteral("offset")});
  return order;
}

// Whether `chosen` is in the order `ribbon()` has them.
bool inRibbonOrder(const QStringList& chosen) {
  for (qsizetype i = 1; i < chosen.size(); ++i) {
    if (ribbon().indexOf(chosen[i - 1]) >= ribbon().indexOf(chosen[i])) {
      return false;
    }
  }
  return true;
}

void defaultsTests() {
  // Without counts: the 14 defaults, in the ribbon's order.
  const PaletteCreateChoice choice = choosePaletteCreateTools(ribbon(), {}, {});
  CHECK(choice.ids == defaultsInRibbonOrder());
  CHECK(!choice.fromCounts);
  CHECK(mitcad::sketch::paletteCreateDefaults().size() == kPaletteCreateCount);
  // Only those of them that exist: no Mirror, no Extend.
  QStringList fewer = ribbon();
  fewer.removeAll(QStringLiteral("sketch.mirror"));
  fewer.removeAll(QStringLiteral("sketch.extend"));
  const PaletteCreateChoice some = choosePaletteCreateTools(fewer, {}, {});
  CHECK(some.ids.size() == 12);
  CHECK(!some.ids.contains(QStringLiteral("sketch.mirror")));
  CHECK(!some.ids.contains(QStringLiteral("sketch.extend")));
  // A count of a command that is not a candidate (a constraint) or of
  // nothing changes nothing.
  QHash<QString, int> other;
  other.insert(QStringLiteral("sketch.constraint.coincident"), 9);
  other.insert(QStringLiteral("sketch.line"), 0);
  const PaletteCreateChoice same = choosePaletteCreateTools(ribbon(), {}, other);
  CHECK(same.ids == defaultsInRibbonOrder());
  CHECK(!same.fromCounts);
}

void countsTests() {
  // Every tool counted: the 14 most started, in the ribbon's order, not by
  // count; a tie goes to the one earlier in the ribbon.
  QHash<QString, int> counts;
  for (qsizetype i = 0; i < ribbon().size(); ++i) {
    counts.insert(ribbon()[i], 100 + static_cast<int>(i)); // later ones more
  }
  counts.insert(QStringLiteral("sketch.line"), 1000);   // the most
  // The tool just before the twelve last of the ribbon (Text before more
  // tools came after it) ties with Ellipse for the last place.
  const qsizetype tiedAt = ribbon().size() - 13;
  const QString tied = ribbon()[tiedAt];
  counts.insert(QStringLiteral("sketch.ellipse"), 100 + static_cast<int>(tiedAt));
  const PaletteCreateChoice choice = choosePaletteCreateTools(ribbon(), {}, counts);
  CHECK(choice.fromCounts);
  CHECK(choice.ids.size() == kPaletteCreateCount);
  CHECK(inRibbonOrder(choice.ids));
  CHECK(choice.ids.first() == QStringLiteral("sketch.line"));
  CHECK(choice.ids.contains(QStringLiteral("sketch.move")));       // 130
  CHECK(choice.ids.contains(QStringLiteral("sketch.ellipse")));    // the tie, earlier in the ribbon
  CHECK(!choice.ids.contains(tied));                                // the tie, later
  CHECK(!choice.ids.contains(QStringLiteral("sketch.rectangle"))); // 102
  // The 14: Line, Ellipse and the twelve last of the ribbon.
  CHECK(choice.ids.mid(2) == ribbon().mid(ribbon().size() - 12));

  // A few counted tools that are not defaults come in; the defaults fill
  // the rest, the last of them left out.
  QHash<QString, int> few;
  few.insert(QStringLiteral("sketch.ellipse"), 3);
  few.insert(QStringLiteral("sketch.rectangle_center"), 2);
  few.insert(QStringLiteral("sketch.line"), 7);
  const PaletteCreateChoice some = choosePaletteCreateTools(ribbon(), {}, few);
  CHECK(some.fromCounts);
  CHECK(some.ids.size() == kPaletteCreateCount);
  CHECK(inRibbonOrder(some.ids));
  CHECK(some.ids.contains(QStringLiteral("sketch.ellipse")));
  CHECK(some.ids.contains(QStringLiteral("sketch.rectangle_center")));
  // Line is counted itself; of the defaults Mirror and Dimension, the last
  // two of the defaults' own order, made room.
  CHECK(!some.ids.contains(QStringLiteral("sketch.mirror")));
  CHECK(!some.ids.contains(QStringLiteral("sketch.dimension")));
  CHECK(some.ids.contains(QStringLiteral("sketch.fillet")));
}

void pinnedTests() {
  // Pinned commands first, whatever the counts; the counts fill the rest,
  // all in the ribbon's order. A pin that is no candidate (a constraint,
  // Finish Sketch) is left out.
  QHash<QString, int> counts;
  for (qsizetype i = 0; i < ribbon().size(); ++i) {
    counts.insert(ribbon()[i], 100 + static_cast<int>(i));
  }
  const QStringList pinned = {QStringLiteral("sketch.text"), QStringLiteral("sketch.constraint.fix"),
                              QStringLiteral("sketch.rectangle_3pt"), QStringLiteral("sketch.finish")};
  const PaletteCreateChoice choice = choosePaletteCreateTools(ribbon(), pinned, counts);
  CHECK(choice.ids.size() == kPaletteCreateCount);
  CHECK(inRibbonOrder(choice.ids));
  CHECK(choice.ids.contains(QStringLiteral("sketch.text")));
  CHECK(choice.ids.contains(QStringLiteral("sketch.rectangle_3pt"))); // 103: only as pinned
  CHECK(!choice.ids.contains(QStringLiteral("sketch.constraint.fix")));
  CHECK(!choice.ids.contains(QStringLiteral("sketch.finish")));
  // The 12 most counted beside the two pins.
  CHECK(choice.ids.mid(2) == ribbon().mid(ribbon().size() - 12));

  // More pins than places: the first 14 pinned.
  const QStringList many = ribbon().mid(0, 20);
  const PaletteCreateChoice full = choosePaletteCreateTools(ribbon(), many, {});
  CHECK(full.ids == many.mid(0, kPaletteCreateCount));
  CHECK(!full.fromCounts);
  // A smaller limit.
  // The first three of the defaults (by priority), in the ribbon's order.
  CHECK(choosePaletteCreateTools(ribbon(), {}, {}, 3).ids ==
        ids({QStringLiteral("line"), QStringLiteral("rectangle"), QStringLiteral("circle")}));
}

void settingsTests() {
  // Each start counted in the settings, read back.
  QSettings().remove(mitcad::sketch::paletteToolCountsGroup());
  CHECK(mitcad::sketch::paletteToolCounts().isEmpty());
  mitcad::sketch::countPaletteTool(QStringLiteral("sketch.ellipse"));
  mitcad::sketch::countPaletteTool(QStringLiteral("sketch.ellipse"));
  mitcad::sketch::countPaletteTool(QStringLiteral("sketch.trim"));
  const QHash<QString, int> counts = mitcad::sketch::paletteToolCounts();
  CHECK(counts.size() == 2);
  CHECK(counts.value(QStringLiteral("sketch.ellipse")) == 2);
  CHECK(counts.value(QStringLiteral("sketch.trim")) == 1);
  CHECK(QSettings().value(QStringLiteral("sketchToolCounts/sketch.ellipse")).toInt() == 2);
  const PaletteCreateChoice choice = choosePaletteCreateTools(ribbon(), {}, counts);
  CHECK(choice.fromCounts);
  CHECK(choice.ids.contains(QStringLiteral("sketch.ellipse")));
  QSettings().remove(mitcad::sketch::paletteToolCountsGroup());
  CHECK(mitcad::sketch::paletteToolName(QStringLiteral("sketch.rectangle_center")) ==
        QStringLiteral("rectangle_center"));
}

// The Sketch toolbar's Create and Modify groups as the default layout has
// them (mitcad#3202): the Lines, Rectangles, Circles and Arcs submenus with
// a split button, Point and Dimension buttons of their own, the Other
// Geometry, Text, Patterns and References submenus without; Modify's
// Fillet, Trim and Offset buttons among its other commands.
QList<mitcad::sketch::PaletteGroup> toolbarGroups() {
  using mitcad::sketch::PaletteGroupEntry;
  const auto family = [](const QString& name, const QStringList& names) {
    const QStringList commands = ids(names);
    return PaletteGroupEntry{name, commands, commands.constFirst()};
  };
  const auto menu = [](const QString& name, const QStringList& names) {
    return PaletteGroupEntry{name, ids(names), QString()};
  };
  const auto own = [](const QString& name, bool button) {
    const QString id = QStringLiteral("sketch.") + name;
    return PaletteGroupEntry{QString(), {id}, button ? id : QString()};
  };
  mitcad::sketch::PaletteGroup create{QStringLiteral("CREATE"), {}};
  create.entries = {
      family(QStringLiteral("Lines"), {QStringLiteral("line"), QStringLiteral("line_midpoint")}),
      own(QStringLiteral("point"), true),
      family(QStringLiteral("Rectangles"), {QStringLiteral("rectangle"), QStringLiteral("rectangle_3pt"),
                                            QStringLiteral("rectangle_center")}),
      family(QStringLiteral("Circles"), {QStringLiteral("circle"), QStringLiteral("circle_2pt"),
                                         QStringLiteral("circle_3pt")}),
      family(QStringLiteral("Arcs"), {QStringLiteral("arc"), QStringLiteral("arc_center"),
                                      QStringLiteral("arc_tangent")}),
      menu(QStringLiteral("Other Geometry"),
           {QStringLiteral("ellipse"), QStringLiteral("polygon"), QStringLiteral("slot"), QStringLiteral("spline")}),
      menu(QStringLiteral("Text"), {QStringLiteral("text")}),
      menu(QStringLiteral("Patterns"), {QStringLiteral("rectangular_pattern"), QStringLiteral("mirror")}),
      own(QStringLiteral("dimension"), true)};
  mitcad::sketch::PaletteGroup modify{QStringLiteral("MODIFY"), {}};
  modify.entries = {own(QStringLiteral("fillet"), true), own(QStringLiteral("chamfer"), false),
                    own(QStringLiteral("trim"), true),   own(QStringLiteral("extend"), false),
                    own(QStringLiteral("offset"), true), own(QStringLiteral("move"), false)};
  return {create, modify};
}

void planTests() {
  using mitcad::sketch::PaletteButtonPlan;
  using mitcad::sketch::planPaletteTools;
  using mitcad::sketch::PaletteToolPlan;
  // Without counts: Modify between Create and the constraints, with Trim
  // and Offset; Lines, Rectangles, Circles and Arcs each a family button
  // with the toolbar's variants; the defaults that are no group's own
  // button beside them, 14 buttons in all as before.
  const PaletteToolPlan plan = planPaletteTools(toolbarGroups(), {}, {});
  CHECK(plan.sections.size() == 2);
  CHECK(plan.sections[0].group == QStringLiteral("CREATE"));
  CHECK(plan.sections[1].group == QStringLiteral("MODIFY"));
  CHECK(plan.ids() == defaultsInRibbonOrder());
  CHECK(!plan.quick.fromCounts);
  CHECK(plan.sections[0].buttons.size() == 10);
  CHECK(plan.sections[1].buttons.size() == 4);
  const PaletteButtonPlan& lines = plan.sections[0].buttons[0];
  CHECK(lines.family == QStringLiteral("Lines"));
  CHECK(lines.id == QStringLiteral("sketch.line"));
  CHECK(lines.variants == ids({QStringLiteral("line"), QStringLiteral("line_midpoint")}));
  QStringList families;
  for (const PaletteButtonPlan& button : plan.sections[0].buttons) {
    if (!button.family.isEmpty()) {
      families << button.family;
    }
  }
  CHECK(families == QStringList({QStringLiteral("Lines"), QStringLiteral("Rectangles"), QStringLiteral("Circles"),
                                 QStringLiteral("Arcs")}));
  QStringList modify;
  for (const PaletteButtonPlan& button : plan.sections[1].buttons) {
    CHECK(button.family.isEmpty());
    modify << button.id;
  }
  CHECK(modify == ids({QStringLiteral("fillet"), QStringLiteral("trim"), QStringLiteral("extend"),
                       QStringLiteral("offset")}));

  // A counted variant of a family is no button of its own (its family's
  // reaches it); a counted command of a menu without one is.
  QHash<QString, int> counts;
  counts.insert(QStringLiteral("sketch.rectangle_center"), 50);
  counts.insert(QStringLiteral("sketch.ellipse"), 3);
  const PaletteToolPlan counted = planPaletteTools(toolbarGroups(), {}, counts);
  CHECK(counted.quick.fromCounts);
  CHECK(!counted.ids().contains(QStringLiteral("sketch.rectangle_center")));
  CHECK(counted.ids().contains(QStringLiteral("sketch.ellipse")));
  CHECK(counted.ids().size() == kPaletteCreateCount);
  // Mirror, the last default, made room; Ellipse sits where its menu is.
  CHECK(!counted.ids().contains(QStringLiteral("sketch.mirror")));
  CHECK(counted.ids().indexOf(QStringLiteral("sketch.ellipse")) == counted.ids().indexOf(QStringLiteral("sketch.arc")) + 1);

  // A pinned variant keeps a button of its own, after its family's; a
  // pinned own button is not doubled.
  const PaletteToolPlan pinned = planPaletteTools(
      toolbarGroups(), {QStringLiteral("sketch.rectangle_center"), QStringLiteral("sketch.point")}, {});
  const QStringList shown = pinned.ids();
  CHECK(shown.count(QStringLiteral("sketch.point")) == 1);
  CHECK(shown.indexOf(QStringLiteral("sketch.rectangle_center")) == shown.indexOf(QStringLiteral("sketch.rectangle")) + 1);
  CHECK(shown.size() == kPaletteCreateCount);

  // The groups' own buttons are always there, whatever the limit.
  const PaletteToolPlan small = planPaletteTools(toolbarGroups(), {}, {}, 3);
  CHECK(small.ids().size() == 9);
  CHECK(small.quick.ids.isEmpty());
}

// The commands' names as the UI shows them, for the "…" menus' order.
QString label(const QString& id) {
  static const QHash<QString, QString> names = {
      {QStringLiteral("sketch.line"), QStringLiteral("Line")},
      {QStringLiteral("sketch.line_midpoint"), QStringLiteral("Midpoint Line")},
      {QStringLiteral("sketch.point"), QStringLiteral("Point")},
      {QStringLiteral("sketch.rectangle"), QStringLiteral("2-Point Rectangle")},
      {QStringLiteral("sketch.rectangle_3pt"), QStringLiteral("3-Point Rectangle")},
      {QStringLiteral("sketch.rectangle_center"), QStringLiteral("Center Rectangle")},
      {QStringLiteral("sketch.circle"), QStringLiteral("Center Diameter Circle")},
      {QStringLiteral("sketch.circle_2pt"), QStringLiteral("2-Point Circle")},
      {QStringLiteral("sketch.circle_3pt"), QStringLiteral("3-Point Circle")},
      {QStringLiteral("sketch.arc"), QStringLiteral("3-Point Arc")},
      {QStringLiteral("sketch.arc_center"), QStringLiteral("Center Point Arc")},
      {QStringLiteral("sketch.arc_tangent"), QStringLiteral("Tangent Arc")},
      {QStringLiteral("sketch.ellipse"), QStringLiteral("Ellipse")},
      {QStringLiteral("sketch.polygon"), QStringLiteral("Circumscribed Polygon")},
      {QStringLiteral("sketch.slot"), QStringLiteral("Center to Center Slot")},
      {QStringLiteral("sketch.spline"), QStringLiteral("Fit Point Spline")},
      {QStringLiteral("sketch.text"), QStringLiteral("&Text")},
      {QStringLiteral("sketch.rectangular_pattern"), QStringLiteral("Rectangular Pattern")},
      {QStringLiteral("sketch.mirror"), QStringLiteral("Mirror")},
      {QStringLiteral("sketch.dimension"), QStringLiteral("Sketch Dimension")},
      {QStringLiteral("sketch.fillet"), QStringLiteral("Sketch Fillet")},
      {QStringLiteral("sketch.chamfer"), QStringLiteral("Sketch Chamfer")},
      {QStringLiteral("sketch.trim"), QStringLiteral("Trim")},
      {QStringLiteral("sketch.extend"), QStringLiteral("Extend")},
      {QStringLiteral("sketch.offset"), QStringLiteral("Offset")},
      {QStringLiteral("sketch.move"), QStringLiteral("Move/Copy")},
      {QStringLiteral("sketch.construction"), QStringLiteral("Construction\tX")}};
  return names.value(id, id);
}

// A toolbar group's commands, its submenus' in one flat list, with their
// names.
QList<mitcad::sketch::PaletteMoreEntry> flat(const mitcad::sketch::PaletteGroup& group) {
  QList<mitcad::sketch::PaletteMoreEntry> entries;
  for (const mitcad::sketch::PaletteGroupEntry& entry : group.entries) {
    for (const QString& id : entry.ids) {
      entries.append({id, label(id)});
    }
  }
  return entries;
}

void moreTests() {
  using mitcad::sketch::PaletteButtonPlan;
  using mitcad::sketch::paletteMoreCell;
  using mitcad::sketch::paletteMoreCommands;
  using mitcad::sketch::PaletteMoreEntry;
  using mitcad::sketch::PaletteSectionPlan;
  using mitcad::sketch::planPaletteTools;
  const QLocale english(QLocale::English);

  // The button's place: the last column of the last row, of a new row when
  // the last row is full.
  CHECK(paletteMoreCell(10).row == 1);
  CHECK(paletteMoreCell(10).column == 6);
  CHECK(paletteMoreCell(4).row == 0);
  CHECK(paletteMoreCell(4).column == 6);
  CHECK(paletteMoreCell(6).row == 0);
  CHECK(paletteMoreCell(7).row == 1); // a full row: a new one
  CHECK(paletteMoreCell(13).row == 1);
  CHECK(paletteMoreCell(14).row == 2);
  CHECK(paletteMoreCell(0).row == 0);
  CHECK(paletteMoreCell(0).column == 6);

  // Create without counts: the buttons' commands and the variants of the
  // Lines, Rectangles, Circles and Arcs families are left out; the menus'
  // commands without a button are in, A to Z by their shown names (Text's
  // "&" does not count).
  QList<mitcad::sketch::PaletteGroup> groups = toolbarGroups();
  // An action of the Modify group, as Construction, is in the menu too.
  groups[1].entries.append(
      mitcad::sketch::PaletteGroupEntry{QString(), {QStringLiteral("sketch.construction")}, QString()});
  const mitcad::sketch::PaletteToolPlan plan = planPaletteTools(groups, {}, {});
  const QStringList create = paletteMoreCommands(flat(groups[0]), plan.sections[0], english);
  CHECK(create == ids({QStringLiteral("ellipse"), QStringLiteral("rectangular_pattern"), QStringLiteral("text")}));
  for (const PaletteButtonPlan& button : plan.sections[0].buttons) {
    CHECK(!create.contains(button.id));
    for (const QString& variant : button.variants) {
      CHECK(!create.contains(variant));
    }
  }
  // Modify: Sketch Fillet, Trim, Extend and Offset are buttons; the rest
  // sorted ("Construction\tX" by "Construction").
  const QStringList modify = paletteMoreCommands(flat(groups[1]), plan.sections[1], english);
  CHECK(modify == ids({QStringLiteral("construction"), QStringLiteral("move"), QStringLiteral("chamfer")}));

  // A variant of a family whose button is not shown is in; a pinned
  // variant's own button leaves it out.
  PaletteSectionPlan noFamily;
  noFamily.buttons = {PaletteButtonPlan{QString(), QStringLiteral("sketch.line"), {}}};
  const QList<PaletteMoreEntry> lines = {{QStringLiteral("sketch.line"), QStringLiteral("Line")},
                                         {QStringLiteral("sketch.line_midpoint"), QStringLiteral("Midpoint Line")}};
  CHECK(paletteMoreCommands(lines, noFamily, english) == QStringList({QStringLiteral("sketch.line_midpoint")}));
  const mitcad::sketch::PaletteToolPlan pinned =
      planPaletteTools(groups, {QStringLiteral("sketch.ellipse")}, {});
  CHECK(!paletteMoreCommands(flat(groups[0]), pinned.sections[0], english).contains(QStringLiteral("sketch.ellipse")));

  // Constraints: the section's 13 buttons left out, the group's other
  // commands A to Z.
  const QStringList constraintIds = {
      QStringLiteral("sketch.constraint.horizontal_vertical"), QStringLiteral("sketch.constraint.coincident"),
      QStringLiteral("sketch.constraint.tangent"),             QStringLiteral("sketch.constraint.equal"),
      QStringLiteral("sketch.constraint.parallel"),            QStringLiteral("sketch.constraint.perpendicular"),
      QStringLiteral("sketch.constraint.fix"),                 QStringLiteral("sketch.constraint.midpoint"),
      QStringLiteral("sketch.constraint.concentric"),          QStringLiteral("sketch.constraint.collinear"),
      QStringLiteral("sketch.constraint.symmetric"),           QStringLiteral("sketch.constraint.smooth"),
      QStringLiteral("sketch.equal_spacing")};
  PaletteSectionPlan constraintSection;
  QList<PaletteMoreEntry> constraintGroup;
  for (const QString& id : constraintIds) {
    constraintSection.buttons.append(PaletteButtonPlan{QString(), id, {}});
    constraintGroup.append(PaletteMoreEntry{id, id});
  }
  constraintGroup.append(PaletteMoreEntry{QStringLiteral("sketch.auto_constrain"), QStringLiteral("Auto Constrain")});
  constraintGroup.append(
      PaletteMoreEntry{QStringLiteral("sketch.show_unconstrained"), QStringLiteral("Show Unconstrained")});
  constraintGroup.append(PaletteMoreEntry{QStringLiteral("sketch.show_unconstrained_profile"),
                                          QStringLiteral("Show Unconstrained Profile Curves")});
  constraintGroup.append(PaletteMoreEntry{QStringLiteral("sketch.toggle_annotations"),
                                          QStringLiteral("Hide/Show Constraints and Dimensions")});
  CHECK(paletteMoreCommands(constraintGroup, constraintSection, english) ==
        QStringList({QStringLiteral("sketch.auto_constrain"), QStringLiteral("sketch.toggle_annotations"),
                     QStringLiteral("sketch.show_unconstrained"), QStringLiteral("sketch.show_unconstrained_profile")}));

  // Every command shown: no list, no button.
  CHECK(paletteMoreCommands(constraintGroup.mid(0, constraintIds.size()), constraintSection, english).isEmpty());
  CHECK(paletteMoreCommands({}, constraintSection, english).isEmpty());

  // The order: case-insensitive, a command in two submenus once, the same
  // name in the layout's order.
  const QList<PaletteMoreEntry> mixed = {{QStringLiteral("c.zed"), QStringLiteral("zed")},
                                         {QStringLiteral("c.beta"), QStringLiteral("Beta")},
                                         {QStringLiteral("c.arc"), QStringLiteral("&Arc")},
                                         {QStringLiteral("c.beta"), QStringLiteral("Beta")},
                                         {QStringLiteral("c.same2"), QStringLiteral("Same")},
                                         {QStringLiteral("c.same1"), QStringLiteral("same")}};
  CHECK(paletteMoreCommands(mixed, PaletteSectionPlan{}, english) ==
        QStringList({QStringLiteral("c.arc"), QStringLiteral("c.beta"), QStringLiteral("c.same2"),
                     QStringLiteral("c.same1"), QStringLiteral("c.zed")}));
  // In the UI language's collation, not by id: Å, Ä and Ö after Z in
  // Finnish.
  const QList<PaletteMoreEntry> letters = {{QStringLiteral("c.a"), QStringLiteral("Ö Curve")},
                                           {QStringLiteral("c.b"), QStringLiteral("Zeta Curve")},
                                           {QStringLiteral("c.c"), QStringLiteral("Ä Curve")},
                                           {QStringLiteral("c.d"), QStringLiteral("Å Curve")}};
  CHECK(paletteMoreCommands(letters, PaletteSectionPlan{}, QLocale(QLocale::Finnish)) ==
        QStringList({QStringLiteral("c.b"), QStringLiteral("c.d"), QStringLiteral("c.c"), QStringLiteral("c.a")}));
  CHECK(paletteMoreCommands(letters, PaletteSectionPlan{}, english).constLast() == QStringLiteral("c.b"));
}

} // namespace

int paletteCreateToolsTests() {
  defaultsTests();
  countsTests();
  pinnedTests();
  planTests();
  moreTests();
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("palette_create_tools"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  settingsTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(paletteCreateToolsTests);
