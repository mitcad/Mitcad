// SPDX-License-Identifier: MIT
// The drawing tools (mitcad#707): their definitions and the model commands
// their picks and options make (core/model-api/src/reference/drawing-views.md, "Drawings
// in the design"), and the view properties' edits.
#include "UnitTests.hpp"
#include "drawings/DrawingTemplates.hpp"
#include "drawings/DrawingTools.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <optional>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QStringList>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::drawings::ToolPicks picks(int view, QVector<QPointF> points, double radius = 0.0,
                                  QJsonObject subject = QJsonObject()) {
  mitcad::drawings::ToolPicks out;
  out.view = view;
  out.points = std::move(points);
  out.radius = radius;
  out.subject = std::move(subject);
  return out;
}

// The option `id` of a tool, or none.
const mitcad::drawings::ToolOption* optionOf(const mitcad::drawings::DrawingToolDef& tool, const QString& id) {
  for (const mitcad::drawings::ToolOption& option : tool.options) {
    if (option.id == id) {
      return &option;
    }
  }
  return nullptr;
}

} // namespace

int drawingToolsTests() {
  using namespace mitcad::drawings;
  // The tools in the bar's order, each with its icon and what it waits for.
  QStringList names;
  for (const DrawingToolDef& tool : drawingTools()) {
    names << tool.name;
    // Finish Sketch and Cancel Sketch (mitcad#5811) wait for no click and
    // run the open sketch's own steps, no command of the picks.
    const bool closesSketch = tool.id == QStringLiteral("drawing.sketch_finish") ||
                              tool.id == QStringLiteral("drawing.sketch_cancel");
    CHECK(!tool.icon.isEmpty() && !tool.tooltip.isEmpty() && (closesSketch || !tool.hint.isEmpty()));
    CHECK(closesSketch == (tool.command == nullptr));
    CHECK(!closesSketch || tool.pick == SheetPick::None);
    // Cancel Sketch alone is kept apart from its neighbours (mitcad#6154).
    CHECK(tool.spacedApart == (tool.id == QStringLiteral("drawing.sketch_cancel")));
    CHECK(tool.tooltip.size() <= 80);
    CHECK(tool.place == !tool.placeHint.isEmpty());
  }
  CHECK(names == QStringList({QStringLiteral("Base View"), QStringLiteral("Flat Pattern View"),
                              QStringLiteral("Projected View"), QStringLiteral("Auxiliary View"),
                              QStringLiteral("Section View"), QStringLiteral("Detail View"),
                              QStringLiteral("Break"), QStringLiteral("Dimension"), QStringLiteral("Ordinate"),
                              QStringLiteral("Baseline"), QStringLiteral("Model Items"), QStringLiteral("Center Mark"),
                              QStringLiteral("Centerline"), QStringLiteral("Line"), QStringLiteral("Arc"),
                              QStringLiteral("Circle"), QStringLiteral("Rectangle"),
                              QStringLiteral("Hatch"),
                              QStringLiteral("Center Pattern"), QStringLiteral("Edge Extension"),
                              QStringLiteral("Text"), QStringLiteral("Note"), QStringLiteral("Hole Callout"),
                              QStringLiteral("Notebook Page"),
                              QStringLiteral("Datum Label"), QStringLiteral("Feature Control Frame"),
                              QStringLiteral("Surface Finish"), QStringLiteral("Hole Table"),
                              QStringLiteral("Bill of Materials"), QStringLiteral("Bend Table"),
                              QStringLiteral("Balloon"), QStringLiteral("Inspection Balloon"),
                              QStringLiteral("Inspection Table"), QStringLiteral("Parameter Table"),
                              QStringLiteral("Fiducial"),
                              QStringLiteral("Custom Table"),
                              QStringLiteral("Weld Symbol"), QStringLiteral("Propose Welds"),
                              QStringLiteral("Edge Break Symbol"),
                              // Drawing sketches (mitcad#5811): what the
                              // Sketch tab has nothing for (mitcad#6816).
                              QStringLiteral("Drawing Sketch"), QStringLiteral("Line Type"), QStringLiteral("Hide"),
                              QStringLiteral("Hatch Fill"), QStringLiteral("Delete Sketch Item"),
                              QStringLiteral("Finish Sketch"), QStringLiteral("Cancel Sketch")}));
  // The annotations' and the tables' tools pick on views (the model says
  // what) or take a view, and show their icons only; the views' tools
  // their names too.
  QList<int> groups;
  for (const DrawingToolDef& tool : drawingTools()) {
    const bool picking = tool.pick == SheetPick::Picks;
    CHECK(picking == (tool.pickCount != nullptr));
    CHECK(picking == (tool.annotationType != nullptr));
    // Hatch (mitcad#3323), Custom Table (mitcad#5430) and an inspection
    // report's tools (mitcad#6963) are placed by a click as Text is.
    CHECK(tool.iconOnly == (picking || tool.id == QStringLiteral("drawing.text") ||
                            tool.id == QStringLiteral("drawing.hatch") ||
                            tool.id == QStringLiteral("drawing.custom_table") ||
                            tool.id == QStringLiteral("drawing.notebook_page") ||
                            tool.id == QStringLiteral("drawing.inspection_balloon") ||
                            tool.id == QStringLiteral("drawing.inspection_table") ||
                            tool.id == QStringLiteral("drawing.parameter_table") ||
                            tool.id == QStringLiteral("drawing.fiducial") ||
                            tool.pick == SheetPick::ViewThenPlace ||
                            drawsOutside(tool.pick) ||
                            // The open sketch's tools (mitcad#5811), all
                            // but Finish Sketch and Cancel Sketch.
                            (isSketchTool(tool.id) && tool.pick != SheetPick::None)));
    groups << toolGroup(tool);
  }
  // The bar's groups (mitcad#725): Create, Geometry, Dimensions, Text,
  // Symbols, Tables, each with its caption; Geometry with Line, Arc, Center
  // Pattern and Edge Extension (mitcad#729); Dimensions with Model Items
  // (mitcad#1406); Text with Hole Callout after Note (mitcad#2054); Symbols
  // with Weld Symbol and Propose Welds (mitcad#2350) and Edge Break Symbol
  // (mitcad#3793); Tables with Bend Table (mitcad#3124); Geometry with
  // Hatch (mitcad#3323), Circle and Rectangle (mitcad#4685); Create with
  // Auxiliary View (mitcad#5184); Geometry with Drawing Sketch and the
  // open sketch's six tools (mitcad#5811, mitcad#6816); Tables with
  // Inspection Balloon, Inspection Table and Fiducial (mitcad#6963); Text
  // with Notebook Page (mitcad#8137); Tables with Parameter Table
  // (mitcad#8220).
  CHECK(groups.count(0) == 7 && groups.count(1) == 16 && groups.count(2) == 4 && groups.count(3) == 4 &&
        groups.count(4) == 6 && groups.count(5) == 9);
  // Notebook Page (mitcad#8137): nothing without a page, else the page, or
  // its section, with its corner at the click.
  {
    const DrawingToolDef* page = drawingTool(QStringLiteral("drawing.notebook_page"));
    CHECK(page != nullptr && page->pick == SheetPick::Point && !page->place);
    if (page != nullptr) {
      ToolPicks click;
      click.points = {QPointF(20.0, 250.0)};
      CHECK(page->command(QStringLiteral("D1"), 1, click, {}).isEmpty());
      QHash<QString, QString> options{{QStringLiteral("page"), QStringLiteral("N2")}};
      QJsonObject command = page->command(QStringLiteral("D1"), 1, click, options);
      CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("notebook_page"));
      CHECK(command.value(QStringLiteral("sheet")).toInt() == 1);
      CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({20.0, 250.0}));
      CHECK(command.value(QStringLiteral("notebook_page")).toObject() ==
            QJsonObject({{QStringLiteral("page"), QStringLiteral("N2")}}));
      options.insert(QStringLiteral("section"), QStringLiteral("Load test"));
      command = page->command(QStringLiteral("D1"), 1, click, options);
      CHECK(command.value(QStringLiteral("notebook_page")).toObject().value(QStringLiteral("section")).toString() ==
            QStringLiteral("Load test"));
    }
    CHECK(annotationName(QStringLiteral("notebook_page")) == QStringLiteral("Notebook Page"));
    CHECK(!takesInspectionBalloon(QStringLiteral("notebook_page")));
  }
  // Parameter Table (mitcad#8220): its corner at the click and Rows' choice;
  // with Chosen the names checked, which another choice leaves out.
  {
    const DrawingToolDef* table = drawingTool(QStringLiteral("drawing.parameter_table"));
    CHECK(table != nullptr && table->pick == SheetPick::Point && !table->place);
    if (table != nullptr) {
      ToolPicks click;
      click.points = {QPointF(20.0, 250.0)};
      QHash<QString, QString> options{{QStringLiteral("parameters"), QStringLiteral("length\nfinish")}};
      QJsonObject command = table->command(QStringLiteral("D1"), 1, click, options);
      CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("parameter_table"));
      CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({20.0, 250.0}));
      CHECK(command.value(QStringLiteral("parameter_table")).toObject() ==
            QJsonObject({{QStringLiteral("rows"), QStringLiteral("user")}}));
      options.insert(QStringLiteral("rows"), QStringLiteral("chosen"));
      command = table->command(QStringLiteral("D1"), 1, click, options);
      CHECK(command.value(QStringLiteral("parameter_table")).toObject().value(QStringLiteral("parameters")).toArray() ==
            QJsonArray({QStringLiteral("length"), QStringLiteral("finish")}));
    }
    CHECK(annotationName(QStringLiteral("parameter_table")) == QStringLiteral("Parameter Table"));
  }
  // The open sketch's tools (mitcad#6816): one edit of it at the click, and
  // none without an open sketch or with options that ask for nothing.
  {
    const SketchSession before = activeSketch();
    ToolPicks click;
    click.points = {QPointF(150.0, 200.0)};
    const auto edit = [&click](const char* id, const QHash<QString, QString>& options) {
      const DrawingToolDef* tool = drawingTool(QString::fromLatin1(id));
      return tool != nullptr && tool->command != nullptr ? tool->command(QStringLiteral("D1"), 0, click, options)
                                                         : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("no tool")}};
    };
    const QHash<QString, QString> dashed{{QStringLiteral("pattern"), QStringLiteral("dashed")}};
    setActiveSketch(SketchSession{});
    CHECK(edit("drawing.sketch_line_type", dashed).isEmpty());
    CHECK(edit("drawing.sketch_delete", {}).isEmpty());
    SketchSession open;
    open.drawing = QStringLiteral("D1");
    open.view = 1;
    open.sketch = 2;
    setActiveSketch(open);
    const auto only = [](const QJsonObject& command) {
      return command.value(QStringLiteral("edits")).toArray().first().toObject();
    };
    const QJsonObject pen = edit("drawing.sketch_line_type", dashed);
    CHECK(pen.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_sketch"));
    CHECK(pen.value(QStringLiteral("view")).toInt() == 1 && pen.value(QStringLiteral("sketch")).toInt() == 2);
    CHECK(only(pen) == QJsonObject({{QStringLiteral("op"), QStringLiteral("pen")},
                                    {QStringLiteral("at"), QJsonArray({150.0, 200.0})},
                                    {QStringLiteral("pattern"), QStringLiteral("dashed")}}));
    CHECK(edit("drawing.sketch_line_type", {}).isEmpty());
    CHECK(only(edit("drawing.sketch_hide", {})).value(QStringLiteral("op")).toString() == QStringLiteral("hide"));
    CHECK(only(edit("drawing.sketch_hatch", {})).value(QStringLiteral("spacing")).toDouble() == 2.5);
    CHECK(edit("drawing.sketch_hatch", {{QStringLiteral("spacing"), QStringLiteral("0")}}).isEmpty());
    CHECK(only(edit("drawing.sketch_delete", {})).value(QStringLiteral("op")).toString() == QStringLiteral("delete"));
    setActiveSketch(before);
  }
  CHECK(toolGroupName(0) == QStringLiteral("Create") && toolGroupName(1) == QStringLiteral("Geometry") &&
        toolGroupName(2) == QStringLiteral("Dimensions") && toolGroupName(3) == QStringLiteral("Text") &&
        toolGroupName(4) == QStringLiteral("Symbols") && toolGroupName(5) == QStringLiteral("Tables"));
  CHECK(toolGroupName(kToolGroups).isEmpty());
  // The ribbon's DRAWING tab's groups (mitcad#1008): each group's name in
  // capitals.
  for (int g = 0; g < kToolGroups; ++g) {
    CHECK(toolGroupId(g) == toolGroupName(g).toUpper());
  }
  CHECK(toolGroupId(kToolGroups).isEmpty());
  // The command search's other words (mitcad#725).
  CHECK(toolKeywords(QStringLiteral("drawing.note")).contains(QStringLiteral("leader")));
  CHECK(toolKeywords(QStringLiteral("drawing.hole_callout")).contains(QStringLiteral("thread")));
  CHECK(toolKeywords(QStringLiteral("drawing.baseline")).contains(QStringLiteral("chain")));
  CHECK(toolKeywords(QStringLiteral("drawing.datum")).contains(QStringLiteral("datum identifier")));
  CHECK(toolKeywords(QStringLiteral("drawing.finish")).contains(QStringLiteral("surface texture")));
  CHECK(toolKeywords(QStringLiteral("drawing.break")).contains(QStringLiteral("break view")));
  CHECK(toolKeywords(QStringLiteral("drawing.parts_list")).contains(QStringLiteral("bom")));
  CHECK(toolKeywords(QStringLiteral("drawing.base_view")) ==
        QStringList({QStringLiteral("drawing"), QStringLiteral("sheet")}));
  const DrawingToolDef* base = drawingTool(QStringLiteral("drawing.base_view"));
  const DrawingToolDef* projected = drawingTool(QStringLiteral("drawing.projected_view"));
  const DrawingToolDef* section = drawingTool(QStringLiteral("drawing.section_view"));
  const DrawingToolDef* detail = drawingTool(QStringLiteral("drawing.detail_view"));
  const DrawingToolDef* cut = drawingTool(QStringLiteral("drawing.break"));
  CHECK(base && projected && section && detail && cut);
  CHECK(drawingTool(QStringLiteral("drawing.nothing")) == nullptr);
  if (!(base && projected && section && detail && cut)) {
    return failures;
  }
  CHECK(base->pick == SheetPick::Point && projected->pick == SheetPick::OutOfView);
  CHECK(section->pick == SheetPick::Line && detail->pick == SheetPick::Circle && cut->pick == SheetPick::Line);
  // Sections and details are placed by a click after their line or circle.
  CHECK(section->place && detail->place && !cut->place && !base->place);

  // A base view: the front, its scale left to the model (Fit the Sheet).
  const ToolOption* baseScale = optionOf(*base, QStringLiteral("scale"));
  CHECK(baseScale != nullptr && baseScale->defaultValue == QStringLiteral("fit") &&
        baseScale->choices.value(0).second == QStringLiteral("Fit the Sheet"));
  const QHash<QString, QString> none;
  QJsonObject command = base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(150, 120)}), none);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_view"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("base"));
  CHECK(command.value(QStringLiteral("direction")).toString() == QStringLiteral("front"));
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({150.0, 120.0}));
  CHECK(!command.contains(QStringLiteral("scale")));
  CHECK(!command.contains(QStringLiteral("subject")));
  // Assembled unless an explode view is chosen (mitcad#2113).
  CHECK(!command.contains(QStringLiteral("explode")));
  CHECK(base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(150, 120)}),
                      {{QStringLiteral("explode"), QStringLiteral("Explode1")}})
            .value(QStringLiteral("explode"))
            .toString() == QStringLiteral("Explode1"));
  CHECK(command.value(QStringLiteral("style")).toObject().value(QStringLiteral("hidden_lines")).toBool() == false);
  QHash<QString, QString> options{{QStringLiteral("direction"), QStringLiteral("iso")},
                                  {QStringLiteral("scale"), QStringLiteral("1:2")},
                                  {QStringLiteral("shaded"), QStringLiteral("true")}};
  command = base->command(QStringLiteral("D1"), 1, picks(0, {QPointF(10, 20)}), options);
  CHECK(command.value(QStringLiteral("direction")).toString() == QStringLiteral("iso"));
  CHECK(command.value(QStringLiteral("scale")).toString() == QStringLiteral("1:2"));
  CHECK(command.value(QStringLiteral("sheet")).toInt() == 1);
  CHECK(command.value(QStringLiteral("style")).toObject().value(QStringLiteral("shaded")).toBool());
  // Edges (mitcad#4621): on unless turned off.
  CHECK(command.value(QStringLiteral("style")).toObject().value(QStringLiteral("edges")).toBool());
  options.insert(QStringLiteral("edges"), QStringLiteral("false"));
  command = base->command(QStringLiteral("D1"), 1, picks(0, {QPointF(10, 20)}), options);
  CHECK(command.value(QStringLiteral("style")).toObject().value(QStringLiteral("shaded")).toBool());
  CHECK(command.value(QStringLiteral("style")).toObject().value(QStringLiteral("edges")) == QJsonValue(false));
  // Nothing without a point.
  CHECK(base->command(QStringLiteral("D1"), 0, ToolPicks(), none).isEmpty());
  // What it shows, by its Shows choice (mitcad#725): a body of the
  // drawing's component, an occurrence in it.
  const QJsonObject bodies{{QStringLiteral("type"), QStringLiteral("bodies")},
                           {QStringLiteral("bodies"), QJsonArray{QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}}}}};
  command = base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(10, 20)}),
                          {{QStringLiteral("subject"), QStringLiteral("body:F2.b0")}});
  CHECK(command.value(QStringLiteral("subject")).toObject() == bodies);
  command = base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(10, 20)}),
                          {{QStringLiteral("subject"), QStringLiteral("occurrence:O1/O4")}});
  CHECK(command.value(QStringLiteral("subject")).toObject() ==
        QJsonObject({{QStringLiteral("type"), QStringLiteral("occurrence")},
                     {QStringLiteral("occurrence"), QStringLiteral("O1/O4")}}));
  CHECK(subjectChoice(bodies) == QStringLiteral("body:F2.b0"));
  CHECK(subjectChoice(QJsonObject{{QStringLiteral("type"), QStringLiteral("design")}}) == QStringLiteral("design"));
  CHECK(subjectChoice(QJsonObject{{QStringLiteral("type"), QStringLiteral("occurrence")},
                                  {QStringLiteral("occurrence"), QStringLiteral("O2")}}) ==
        QStringLiteral("occurrence:O2"));
  CHECK(subjectOf(QStringLiteral("design")).isEmpty());
  // Several bodies are no single choice.
  CHECK(subjectChoice(QJsonObject{{QStringLiteral("type"), QStringLiteral("bodies")},
                                  {QStringLiteral("bodies"), QJsonArray{QJsonObject{{QStringLiteral("body"), QStringLiteral("a")}},
                                                                        QJsonObject{{QStringLiteral("body"), QStringLiteral("b")}}}}})
            .isEmpty());
  // The Shows list: the component by name, its occurrences by their paths
  // of names, its own bodies by name.
  const QJsonObject components{
      {QStringLiteral("occurrences"),
       QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("O1")},
                              {QStringLiteral("name"), QStringLiteral("Arm:1")},
                              {QStringLiteral("component"), QStringLiteral("C1")},
                              {QStringLiteral("children"),
                               QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("O4")},
                                                      {QStringLiteral("name"), QStringLiteral("Pin:2")},
                                                      {QStringLiteral("component"), QStringLiteral("C2")}}}}}}}};
  const QJsonArray allBodies{QJsonObject{{QStringLiteral("uid"), QStringLiteral("F2.b0")}, {QStringLiteral("name"), QStringLiteral("Base")}},
                             QJsonObject{{QStringLiteral("uid"), QStringLiteral("F5.b0")},
                                         {QStringLiteral("name"), QStringLiteral("Arm body")},
                                         {QStringLiteral("component"), QStringLiteral("C1")}}};
  const QList<QPair<QString, QString>> rootList = subjectChoices(QStringLiteral("C0"), QStringLiteral("robot"), components, allBodies);
  CHECK(rootList.size() == 4);
  CHECK(rootList.value(0) == qMakePair(QStringLiteral("design"), QStringLiteral("robot")));
  CHECK(rootList.value(1) == qMakePair(QStringLiteral("occurrence:O1"), QStringLiteral("Arm:1")));
  CHECK(rootList.value(2) == qMakePair(QStringLiteral("occurrence:O1/O4"), QStringLiteral("Arm:1/Pin:2")));
  CHECK(rootList.value(3) == qMakePair(QStringLiteral("body:F2.b0"), QStringLiteral("Base")));
  // A component's drawing: what is inside it, its own bodies.
  const QList<QPair<QString, QString>> armList = subjectChoices(QStringLiteral("C1"), QStringLiteral("Arm"), components, allBodies);
  CHECK(armList.size() == 3);
  CHECK(armList.value(1) == qMakePair(QStringLiteral("occurrence:O4"), QStringLiteral("Pin:2")));
  CHECK(armList.value(2) == qMakePair(QStringLiteral("body:F5.b0"), QStringLiteral("Arm body")));
  // A sheet-metal body of its own: its Flat Pattern after the bodies, by its
  // name (mitcad#2280); then those of its occurrences' bodies, by their
  // paths (mitcad#7661).
  const QJsonArray sheets{QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}},
                          QJsonObject{{QStringLiteral("body"), QStringLiteral("F5.b0")}}};
  const QList<QPair<QString, QString>> withFlat =
      subjectChoices(QStringLiteral("C0"), QStringLiteral("robot"), components, allBodies, sheets);
  CHECK(withFlat.size() == 6);
  CHECK(withFlat.value(4) == qMakePair(QStringLiteral("flat:F2.b0"), QStringLiteral("Base Flat Pattern")));
  CHECK(withFlat.value(5) ==
        qMakePair(QStringLiteral("flat:F5.b0@O1"), QStringLiteral("Arm:1/Arm body Flat Pattern")));
  const QJsonObject flatSubject{{QStringLiteral("type"), QStringLiteral("flat_pattern")},
                                {QStringLiteral("body"), QStringLiteral("F2.b0")}};
  CHECK(subjectOf(QStringLiteral("flat:F2.b0")) == flatSubject);
  CHECK(subjectChoice(flatSubject) == QStringLiteral("flat:F2.b0"));
  command = base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(10, 20)}),
                          {{QStringLiteral("subject"), QStringLiteral("flat:F2.b0")}});
  CHECK(command.value(QStringLiteral("subject")).toObject() == flatSubject);
  // Base View's list has its Flat Patterns after a separator (mitcad#2446):
  // the first of them, none without.
  CHECK(firstFlatPattern(withFlat) == 4);
  CHECK(firstFlatPattern(rootList) == -1);
  // Flat Pattern View's list (mitcad#2446): the Flat Patterns alone.
  CHECK(flatPatternChoices(QStringLiteral("C0"), components, allBodies, sheets) == withFlat.mid(4));
  CHECK(flatPatternChoices(QStringLiteral("C1"), components, allBodies, sheets) ==
        (QList<QPair<QString, QString>>{{QStringLiteral("flat:F5.b0"), QStringLiteral("Arm body Flat Pattern")}}));
  CHECK(flatPatternChoices(QStringLiteral("C0"), components, allBodies, QJsonArray()).isEmpty());
  CHECK(flatPatternChoices(QStringLiteral("C2"), components, allBodies, sheets).isEmpty());
  // Those in occurrences (mitcad#7661), at any depth: Plate (C3) is in Arm:1
  // and again in the root, and assembly cuts machine its Rib in Arm:1. Each
  // body once, at the first occurrence that shows it; the root has no
  // sheet-metal body of its own here.
  const auto occurrenceRow = [](const char* uid, const char* name, const char* component, const QJsonArray& children) {
    return QJsonObject{{QStringLiteral("uid"), QLatin1String(uid)},
                       {QStringLiteral("name"), QLatin1String(name)},
                       {QStringLiteral("component"), QLatin1String(component)},
                       {QStringLiteral("children"), children}};
  };
  QJsonObject cutPlate = occurrenceRow("O5", "Plate:1", "C3", {});
  cutPlate.insert(QStringLiteral("machined"),
                  QJsonObject{{QStringLiteral("bodies"), QJsonArray{QStringLiteral("F8.b0")}}});
  const QJsonObject nested{{QStringLiteral("occurrences"),
                            QJsonArray{occurrenceRow("O1", "Arm:1", "C1", QJsonArray{cutPlate}),
                                       occurrenceRow("O6", "Plate:2", "C3", {})}}};
  const auto inPlate = [](const char* uid, const char* name) {
    return QJsonObject{{QStringLiteral("uid"), QLatin1String(uid)},
                       {QStringLiteral("name"), QLatin1String(name)},
                       {QStringLiteral("component"), QStringLiteral("C3")}};
  };
  const QJsonArray nestedBodies{inPlate("F7.b0", "Web"), inPlate("F8.b0", "Rib")};
  const QJsonArray nestedSheets{QJsonObject{{QStringLiteral("body"), QStringLiteral("F7.b0")}},
                                QJsonObject{{QStringLiteral("body"), QStringLiteral("F8.b0")}}};
  CHECK(flatPatternChoices(QStringLiteral("C0"), nested, nestedBodies, nestedSheets) ==
        (QList<QPair<QString, QString>>{
            {QStringLiteral("flat:F7.b0@O1/O5"), QStringLiteral("Arm:1/Plate:1/Web Flat Pattern")},
            {QStringLiteral("flat:F8.b0@O6"), QStringLiteral("Plate:2/Rib Flat Pattern")}}));
  // A component's drawing: by the path from it.
  CHECK(flatPatternChoices(QStringLiteral("C1"), nested, nestedBodies, nestedSheets).value(0) ==
        qMakePair(QStringLiteral("flat:F7.b0@O5"), QStringLiteral("Plate:1/Web Flat Pattern")));
  // The choice is the model's subject with the occurrence, and back; the
  // view's panel names that path the same way.
  const QJsonObject nestedSubject{{QStringLiteral("type"), QStringLiteral("flat_pattern")},
                                  {QStringLiteral("body"), QStringLiteral("F7.b0")},
                                  {QStringLiteral("occurrence"), QStringLiteral("O1/O5")}};
  CHECK(subjectOf(QStringLiteral("flat:F7.b0@O1/O5")) == nestedSubject);
  CHECK(subjectChoice(nestedSubject) == QStringLiteral("flat:F7.b0@O1/O5"));
  CHECK(occurrenceNames(QStringLiteral("C0"), nested, QStringLiteral("O1/O5")) == QStringLiteral("Arm:1/Plate:1"));
  CHECK(occurrenceNames(QStringLiteral("C1"), nested, QStringLiteral("O5")) == QStringLiteral("Plate:1"));
  CHECK(occurrenceNames(QStringLiteral("C0"), nested, QStringLiteral("O1/O9")).isEmpty());
  // Flat Pattern View (mitcad#2446): after Base View, the flat-pattern
  // icon, a click places a base view of the Flat Pattern its Shows names,
  // fitted to the sheet unless a scale is chosen, its bend notes on unless
  // cleared; nothing without a Flat Pattern or a point.
  const DrawingToolDef* flatTool = drawingTool(QStringLiteral("drawing.flat_pattern_view"));
  CHECK(flatTool != nullptr);
  if (flatTool != nullptr) {
    CHECK(flatTool->icon == QStringLiteral("flat-pattern") && flatTool->pick == SheetPick::Point);
    CHECK(toolGroup(*flatTool) == 0 && !flatTool->place && !flatTool->iconOnly);
    command = flatTool->command(QStringLiteral("D1"), 0, picks(0, {QPointF(150, 150)}),
                                {{QStringLiteral("subject"), QStringLiteral("flat:F2.b0")}});
    CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_view"));
    CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("base"));
    CHECK(command.value(QStringLiteral("subject")).toObject() == flatSubject);
    CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({150.0, 150.0}));
    CHECK(!command.contains(QStringLiteral("scale")) && !command.contains(QStringLiteral("direction")));
    command = flatTool->command(QStringLiteral("D1"), 1, picks(0, {QPointF(150, 150)}),
                                {{QStringLiteral("subject"), QStringLiteral("flat:F2.b0")},
                                 {QStringLiteral("scale"), QStringLiteral("1:1")},
                                 {QStringLiteral("bend_notes"), QStringLiteral("false")}});
    CHECK(command.value(QStringLiteral("scale")).toString() == QStringLiteral("1:1"));
    CHECK(command.value(QStringLiteral("sheet")).toInt() == 1);
    CHECK(command.value(QStringLiteral("subject")).toObject().value(QStringLiteral("bend_notes")) ==
          QJsonValue(false));
    // Flip at placement (mitcad#4781): off by default (no `flipped`), on
    // as the subject's `flipped`.
    CHECK(!command.value(QStringLiteral("subject")).toObject().contains(QStringLiteral("flipped")));
    command = flatTool->command(QStringLiteral("D1"), 0, picks(0, {QPointF(150, 150)}),
                                {{QStringLiteral("subject"), QStringLiteral("flat:F2.b0")},
                                 {QStringLiteral("flipped"), QStringLiteral("true")}});
    CHECK(command.value(QStringLiteral("subject")).toObject().value(QStringLiteral("flipped")) == QJsonValue(true));
    CHECK(!command.value(QStringLiteral("subject")).toObject().contains(QStringLiteral("bend_notes")));
    CHECK(flatTool->command(QStringLiteral("D1"), 0, picks(0, {QPointF(150, 150)}), none).isEmpty());
    CHECK(flatTool->command(QStringLiteral("D1"), 0, picks(0, {QPointF(150, 150)}),
                            {{QStringLiteral("subject"), QStringLiteral("body:F2.b0")}})
              .isEmpty());
    CHECK(flatTool->command(QStringLiteral("D1"), 0, ToolPicks(),
                            {{QStringLiteral("subject"), QStringLiteral("flat:F2.b0")}})
              .isEmpty());
  }
  // Create Drawing of Flat Pattern's view (mitcad#2446): where the model
  // places it (no `at`), fitted to the sheet, with its bend notes.
  command = flatPatternView(QStringLiteral("D2"), 0, QStringLiteral("flat:F2.b0"), QStringLiteral("fit"), true, nullptr);
  CHECK(command.value(QStringLiteral("drawing")).toString() == QStringLiteral("D2"));
  CHECK(command.value(QStringLiteral("subject")).toObject() == flatSubject);
  CHECK(!command.contains(QStringLiteral("at")) && !command.contains(QStringLiteral("scale")));
  // The command search finds both by "flat", "unfold", "blank" and
  // "development".
  for (const char* word : {"flat", "unfold", "blank", "development"}) {
    CHECK(toolKeywords(QStringLiteral("drawing.flat_pattern_view")).contains(QString::fromLatin1(word)));
    CHECK(flatPatternKeywords().contains(QString::fromLatin1(word)));
  }
  // The view panel's Shows (mitcad#1293): the root's own bodies, then each
  // occurrence with its component's bodies and its occurrences.
  const QVector<SubjectRow> rows = subjectRows(QStringLiteral("C0"), components, allBodies);
  CHECK(rows.size() == 4);
  CHECK(rows.value(0).label == QStringLiteral("Base") && rows.value(0).body == QStringLiteral("F2.b0") &&
        rows.value(0).occurrence.isEmpty() && rows.value(0).depth == 0);
  CHECK(rows.value(1).label == QStringLiteral("Arm:1") && rows.value(1).body.isEmpty() &&
        rows.value(1).occurrence == QStringLiteral("O1") && rows.value(1).depth == 0);
  CHECK(rows.value(2).label == QStringLiteral("Arm body") && rows.value(2).body == QStringLiteral("F5.b0") &&
        rows.value(2).occurrence == QStringLiteral("O1") && rows.value(2).depth == 1);
  CHECK(rows.value(3).label == QStringLiteral("Pin:2") && rows.value(3).occurrence == QStringLiteral("O1/O4") &&
        rows.value(3).depth == 1);
  // A component's drawing: what is inside it, paths from it.
  const QVector<SubjectRow> armRows = subjectRows(QStringLiteral("C1"), components, allBodies);
  CHECK(armRows.size() == 2);
  CHECK(armRows.value(0).body == QStringLiteral("F5.b0") && armRows.value(0).occurrence.isEmpty());
  CHECK(armRows.value(1).occurrence == QStringLiteral("O4"));
  // What a recorded subject shows, and the checked rows as a subject.
  const QJsonObject recorded = chosenSubject({{QStringLiteral("F2.b0"), QString()},
                                              {QStringLiteral("F5.b0"), QStringLiteral("O1")}});
  CHECK(recorded.value(QStringLiteral("type")).toString() == QStringLiteral("bodies"));
  CHECK(recorded.value(QStringLiteral("bodies")).toArray() ==
        QJsonArray({QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}},
                    QJsonObject{{QStringLiteral("body"), QStringLiteral("F5.b0")},
                                {QStringLiteral("occurrence"), QStringLiteral("O1")}}}));
  CHECK(subjectShows(recorded, QStringLiteral("F2.b0"), QString()));
  CHECK(subjectShows(recorded, QStringLiteral("F5.b0"), QStringLiteral("O1")));
  CHECK(!subjectShows(recorded, QStringLiteral("F5.b0"), QStringLiteral("O2")));
  const QJsonObject arm{{QStringLiteral("type"), QStringLiteral("occurrence")}, {QStringLiteral("occurrence"), QStringLiteral("O1")}};
  CHECK(subjectShows(arm, QStringLiteral("F7.b0"), QStringLiteral("O1/O4")));
  CHECK(!subjectShows(arm, QStringLiteral("F2.b0"), QString()));
  CHECK(!subjectShows(arm, QStringLiteral("F7.b0"), QStringLiteral("O11")));
  // A drawing made from the selection (mitcad#2399): Arm placed twice
  // (O1, O2), each with a Pin in it (O1/O4, O2/O5), and two bodies of the
  // root's own.
  {
    const auto occurrenceOf = [](const char* uid, const char* name, const char* component, QJsonArray children) {
      return QJsonObject{{QStringLiteral("uid"), QString::fromLatin1(uid)},
                         {QStringLiteral("name"), QString::fromLatin1(name)},
                         {QStringLiteral("component"), QString::fromLatin1(component)},
                         {QStringLiteral("children"), children}};
    };
    const auto bodyOf = [](const char* uid, const char* name, const char* component) {
      QJsonObject body{{QStringLiteral("uid"), QString::fromLatin1(uid)}, {QStringLiteral("name"), QString::fromLatin1(name)}};
      if (component != nullptr) {
        body.insert(QStringLiteral("component"), QString::fromLatin1(component));
      }
      return body;
    };
    const QJsonObject arms{
        {QStringLiteral("occurrences"),
         QJsonArray{occurrenceOf("O1", "Arm:1", "C1", QJsonArray{occurrenceOf("O4", "Pin:2", "C2", {})}),
                    occurrenceOf("O2", "Arm:2", "C1", QJsonArray{occurrenceOf("O5", "Pin:3", "C2", {})})}}};
    const QJsonArray armBodies{bodyOf("F2.b0", "Base", nullptr), bodyOf("F3.b0", "Lid", nullptr),
                               bodyOf("F5.b0", "Arm body", "C1"), bodyOf("F7.b0", "Pin body", "C2")};
    using Items = QVector<QPair<QString, QString>>;
    const auto entry = [](const char* body, const char* occurrence) {
      QJsonObject out{{QStringLiteral("body"), QString::fromLatin1(body)}};
      if (occurrence != nullptr) {
        out.insert(QStringLiteral("occurrence"), QString::fromLatin1(occurrence));
      }
      return out;
    };
    const auto bodiesOf = [](const QJsonArray& entries) {
      return QJsonObject{{QStringLiteral("type"), QStringLiteral("bodies")}, {QStringLiteral("bodies"), entries}};
    };
    // One occurrence among several: its Shows choice, named by it.
    const SelectionSubject arm2 = selectionSubject(Items{{QString(), QStringLiteral("O2")}}, arms, armBodies);
    CHECK(arm2.choice == QStringLiteral("occurrence:O2"));
    CHECK(arm2.label == QStringLiteral("Arm:2"));
    CHECK(arm2.shows == QStringLiteral("Arm:2"));
    CHECK(arm2.bodies == 0);
    CHECK(arm2.subject == QJsonObject({{QStringLiteral("type"), QStringLiteral("occurrence")},
                                       {QStringLiteral("occurrence"), QStringLiteral("O2")}}));
    // Selected twice: once. A nested one: its path's label, its own name.
    CHECK(selectionSubject(Items{{QString(), QStringLiteral("O2")}, {QString(), QStringLiteral("O2")}}, arms, armBodies)
              .choice == QStringLiteral("occurrence:O2"));
    const SelectionSubject pin = selectionSubject(Items{{QString(), QStringLiteral("O1/O4")}}, arms, armBodies);
    CHECK(pin.choice == QStringLiteral("occurrence:O1/O4"));
    CHECK(pin.label == QStringLiteral("Arm:1/Pin:2"));
    CHECK(pin.shows == QStringLiteral("Pin:2"));
    // One body of the root's own: its choice.
    const SelectionSubject base1 = selectionSubject(Items{{QStringLiteral("F2.b0"), QString()}}, arms, armBodies);
    CHECK(base1.choice == QStringLiteral("body:F2.b0"));
    CHECK(base1.label == QStringLiteral("Base"));
    CHECK(base1.shows == QStringLiteral("Base"));
    // Two bodies: the bodies, a "selection:" choice the base view sends.
    const SelectionSubject two = selectionSubject(
        Items{{QStringLiteral("F3.b0"), QString()}, {QStringLiteral("F2.b0"), QString()}}, arms, armBodies);
    CHECK(two.choice.startsWith(QStringLiteral("selection:")));
    CHECK(two.bodies == 2);
    CHECK(two.shows == QStringLiteral("Lid and Base"));
    // In the Shows list's order, not the selection's.
    CHECK(two.subject == bodiesOf(QJsonArray{entry("F2.b0", nullptr), entry("F3.b0", nullptr)}));
    CHECK(subjectOf(two.choice) == two.subject);
    command = base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(10, 20)}), {{QStringLiteral("subject"), two.choice}});
    CHECK(command.value(QStringLiteral("subject")).toObject() == two.subject);
    // A body an occurrence places: that body there alone.
    const SelectionSubject armBody =
        selectionSubject(Items{{QStringLiteral("F5.b0"), QStringLiteral("O2")}}, arms, armBodies);
    CHECK(armBody.bodies == 1);
    CHECK(armBody.shows == QStringLiteral("Arm body"));
    CHECK(armBody.subject == bodiesOf(QJsonArray{entry("F5.b0", "O2")}));
    // An occurrence, a body in it and a body of the root's: the occurrence's
    // bodies (its Pin's too) and the root's one, each once.
    const SelectionSubject mixed = selectionSubject(Items{{QString(), QStringLiteral("O1")},
                                                          {QStringLiteral("F5.b0"), QStringLiteral("O1")},
                                                          {QStringLiteral("F3.b0"), QString()}},
                                                    arms, armBodies);
    CHECK(mixed.bodies == 3);
    CHECK(mixed.shows == QStringLiteral("Arm:1 and 2 More"));
    CHECK(mixed.subject ==
          bodiesOf(QJsonArray{entry("F3.b0", nullptr), entry("F5.b0", "O1"), entry("F7.b0", "O1/O4")}));
    // Nothing of it in the design (a gone body, an unknown occurrence, the
    // root itself): nothing.
    CHECK(selectionSubject(Items{{QStringLiteral("F9.b0"), QString()}, {QString(), QStringLiteral("O9")},
                                 {QString(), QString()}, {QStringLiteral("F5.b0"), QString()}},
                           arms, armBodies)
              .isEmpty());
    CHECK(selectionSubject(Items{}, arms, armBodies).isEmpty());
    // The drawing's name: what it shows, a free one.
    CHECK(drawingNameFor(QStringLiteral("Arm:2"), {}) == QStringLiteral("Arm:2 Drawing"));
    CHECK(drawingNameFor(QStringLiteral("Arm:2"), {QStringLiteral("Arm:2 Drawing"), QStringLiteral("Arm:2 Drawing 2")}) ==
          QStringLiteral("Arm:2 Drawing 3"));
  }
  // Current View: the 3D view's direction the workspace gives; nothing
  // without it. The isometric views from below too.
  const QHash<QString, QString> current{{QStringLiteral("direction"), QStringLiteral("current")}};
  CHECK(base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(10, 20)}), current).isEmpty());
  ToolPicks camera = picks(0, {QPointF(10, 20)});
  camera.camera = QJsonObject{{QStringLiteral("toward_eye"), QJsonArray{0.0, -1.0, 0.0}},
                              {QStringLiteral("up"), QJsonArray{0.0, 0.0, 1.0}}};
  command = base->command(QStringLiteral("D1"), 0, camera, current);
  // As the camera (mitcad#3661): the model turns it into the view's frame.
  CHECK(command.value(QStringLiteral("camera")).toObject() == camera.camera);
  CHECK(!command.contains(QStringLiteral("direction")));
  // Orient In (mitcad#3661): a single component or subassembly in its own
  // axes by default, or the assembly's; any other Shows sends no frame.
  CHECK(!command.contains(QStringLiteral("frame")));
  const QHash<QString, QString> one{{QStringLiteral("subject"), QStringLiteral("occurrence:O2")}};
  command = base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(10, 20)}), one);
  CHECK(command.value(QStringLiteral("frame")).toString() == QStringLiteral("component"));
  QHash<QString, QString> inAssembly = one;
  inAssembly.insert(QStringLiteral("frame"), QStringLiteral("assembly"));
  command = base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(10, 20)}), inAssembly);
  CHECK(command.value(QStringLiteral("frame")).toString() == QStringLiteral("assembly"));
  QStringList optionIds;
  for (const ToolOption& option : base->options) {
    optionIds << option.id;
  }
  CHECK(optionIds.indexOf(QStringLiteral("frame")) == optionIds.indexOf(QStringLiteral("direction")) + 1);
  CHECK(frameChoices().size() == 2 && frameChoices().first().first == QStringLiteral("component"));
  QStringList directions;
  for (const ToolOption& option : base->options) {
    if (option.id == QStringLiteral("direction")) {
      for (const auto& choice : option.choices) {
        directions << choice.first;
      }
    }
  }
  CHECK(directions.contains(QStringLiteral("iso_bottom_right")) && directions.contains(QStringLiteral("iso_bottom_left")));
  CHECK(directions.last() == QStringLiteral("current"));
  // A named view (mitcad#4361): listed by name after Current View in the
  // `named_views` order, its id no fixed direction's; its camera toward
  // the eye (eye − target) with its up square to it, its target, height
  // and perspective not used; the command sends it as Current View's.
  {
    const QJsonArray named{
        QJsonObject{{QStringLiteral("name"), QStringLiteral("A")},
                    {QStringLiteral("eye"), QJsonArray{110.0, -90.0, 130.0}},
                    {QStringLiteral("target"), QJsonArray{10.0, 10.0, 30.0}},
                    {QStringLiteral("up"), QJsonArray{0.0, 0.0, 1.0}},
                    {QStringLiteral("perspective"), true},
                    {QStringLiteral("height"), 80.0}},
        QJsonObject{{QStringLiteral("name"), QStringLiteral("B")},
                    {QStringLiteral("eye"), QJsonArray{0.0, 0.0, 200.0}},
                    {QStringLiteral("target"), QJsonArray{0.0, 0.0, 0.0}},
                    {QStringLiteral("up"), QJsonArray{0.0, 1.0, 0.0}},
                    {QStringLiteral("height"), 250.0}},
        // No direction: the eye at the target.
        QJsonObject{{QStringLiteral("name"), QStringLiteral("C")},
                    {QStringLiteral("eye"), QJsonArray{5.0, 5.0, 5.0}},
                    {QStringLiteral("target"), QJsonArray{5.0, 5.0, 5.0}},
                    {QStringLiteral("up"), QJsonArray{0.0, 0.0, 1.0}}}};
    const QList<QPair<QString, QString>> namedChoices = namedViewChoices(named);
    CHECK(namedChoices.size() == 3);
    CHECK(namedChoices.at(0).first == QStringLiteral("named:A") && namedChoices.at(0).second == QStringLiteral("A"));
    CHECK(namedChoices.at(1).first == QStringLiteral("named:B") && namedChoices.at(1).second == QStringLiteral("B"));
    CHECK(namedViewOf(namedChoices.at(0).first) == QStringLiteral("A"));
    CHECK(namedViewOf(QStringLiteral("current")).isEmpty() && namedViewOf(QStringLiteral("front")).isEmpty());
    for (const QString& fixed : directions) {
      CHECK(!fixed.contains(QLatin1Char(':')));
    }
    CHECK(namedViewChoices(QJsonArray()).isEmpty());
    const auto closeTo = [](const QJsonArray& v, double x, double y, double z) {
      return v.size() == 3 && std::abs(v.at(0).toDouble() - x) < 1e-12 && std::abs(v.at(1).toDouble() - y) < 1e-12 &&
             std::abs(v.at(2).toDouble() - z) < 1e-12;
    };
    // A: toward the eye (1, -1, 1)/√3, up (0, 0, 1) made square to it:
    // (-1, 1, 2)/√6.
    const QJsonObject a = namedViewCamera(named, QStringLiteral("A"));
    const double r3 = 1.0 / std::sqrt(3.0);
    const double r6 = 1.0 / std::sqrt(6.0);
    CHECK(closeTo(a.value(QStringLiteral("toward_eye")).toArray(), r3, -r3, r3));
    CHECK(closeTo(a.value(QStringLiteral("up")).toArray(), -r6, r6, 2.0 * r6));
    CHECK(a.size() == 2);
    const QJsonObject b = namedViewCamera(named, QStringLiteral("B"));
    CHECK(closeTo(b.value(QStringLiteral("toward_eye")).toArray(), 0.0, 0.0, 1.0));
    CHECK(closeTo(b.value(QStringLiteral("up")).toArray(), 0.0, 1.0, 0.0));
    CHECK(namedViewCamera(named, QStringLiteral("C")).isEmpty());
    CHECK(namedViewCamera(named, QStringLiteral("Gone")).isEmpty());
    const QHash<QString, QString> alongA{{QStringLiteral("direction"), QStringLiteral("named:A")}};
    // Without the camera the workspace gives: nothing to place.
    CHECK(base->command(QStringLiteral("D1"), 0, picks(0, {QPointF(10, 20)}), alongA).isEmpty());
    ToolPicks namedPicks = picks(0, {QPointF(10, 20)});
    namedPicks.camera = a;
    command = base->command(QStringLiteral("D1"), 0, namedPicks, alongA);
    CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_view"));
    CHECK(command.value(QStringLiteral("camera")).toObject() == a);
    CHECK(!command.contains(QStringLiteral("direction")));
  }

  // A projected view: its parent and where it was dropped.
  command = projected->command(QStringLiteral("D1"), 0, picks(3, {QPointF(250, 120)}), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("projected"));
  CHECK(command.value(QStringLiteral("parent")).toInt() == 3);
  CHECK(projected->command(QStringLiteral("D1"), 0, picks(0, {QPointF(1, 1)}), none).isEmpty());

  // A section: two points on a view, hatched, looking the default way;
  // the third click places it.
  command = section->command(QStringLiteral("D1"), 0, picks(1, {QPointF(85, 105), QPointF(85, 135)}), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("section"));
  CHECK(command.value(QStringLiteral("line")).toArray().size() == 2);
  CHECK(command.value(QStringLiteral("hatch")).toBool() && !command.value(QStringLiteral("flip")).toBool());
  CHECK(!command.contains(QStringLiteral("letter")) && !command.contains(QStringLiteral("at")));
  // Of the whole plane unless Only Along the Line is checked (mitcad#2479).
  CHECK(command.contains(QStringLiteral("bounded")) && !command.value(QStringLiteral("bounded")).toBool());
  CHECK(section->command(QStringLiteral("D1"), 0, picks(1, {QPointF(85, 105), QPointF(85, 135)}),
                         {{QStringLiteral("bounded"), QStringLiteral("true")}})
            .value(QStringLiteral("bounded"))
            .toBool());
  // A section view, removed, unless chosen otherwise (mitcad#3892); a
  // revolved section is a cross-section.
  CHECK(command.value(QStringLiteral("section_type")).toString() == QStringLiteral("view"));
  CHECK(command.value(QStringLiteral("placement")).toString() == QStringLiteral("removed"));
  command = section->command(QStringLiteral("D1"), 0, picks(1, {QPointF(85, 105), QPointF(85, 135)}),
                             {{QStringLiteral("section_type"), QStringLiteral("cross_section")}});
  CHECK(command.value(QStringLiteral("section_type")).toString() == QStringLiteral("cross_section"));
  CHECK(command.value(QStringLiteral("placement")).toString() == QStringLiteral("removed"));
  command = section->command(QStringLiteral("D1"), 0, picks(1, {QPointF(85, 105), QPointF(85, 135)}),
                             {{QStringLiteral("placement"), QStringLiteral("revolved")}});
  CHECK(command.value(QStringLiteral("section_type")).toString() == QStringLiteral("cross_section"));
  CHECK(command.value(QStringLiteral("placement")).toString() == QStringLiteral("revolved"));
  CHECK(section->command(QStringLiteral("D1"), 0, picks(1, {QPointF(85, 105)}), none).isEmpty());
  command = section->command(QStringLiteral("D1"), 0, picks(1, {QPointF(0, 0), QPointF(0, 9), QPointF(200, 50)}),
                             {{QStringLiteral("letter"), QStringLiteral(" K ")}, {QStringLiteral("flip"), QStringLiteral("true")}});
  CHECK(command.value(QStringLiteral("letter")).toString() == QStringLiteral("K"));
  CHECK(command.value(QStringLiteral("flip")).toBool());
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({200.0, 50.0}));

  // A detail: a circle on a view, then where it goes.
  command = detail->command(QStringLiteral("D1"), 0, picks(1, {QPointF(70, 115)}, 8.0), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("detail"));
  CHECK(command.value(QStringLiteral("radius")).toDouble() == 8.0);
  CHECK(!command.contains(QStringLiteral("at")));
  CHECK(detail->command(QStringLiteral("D1"), 0, picks(1, {QPointF(70, 115)}), none).isEmpty());
  command = detail->command(QStringLiteral("D1"), 0, picks(1, {QPointF(70, 115), QPointF(250, 60)}, 8.0), none);
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({250.0, 60.0}));

  // A break: an edit of the view it was drawn on.
  command = cut->command(QStringLiteral("D1"), 0, picks(2, {QPointF(85, 120), QPointF(115, 120)}), none);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_view"));
  CHECK(command.value(QStringLiteral("view")).toInt() == 2);
  CHECK(command.value(QStringLiteral("add_break")).toObject().value(QStringLiteral("direction")).toString() ==
        QStringLiteral("horizontal"));

  // The view properties: a style is changed as a whole, a scale back to
  // the parent's.
  const QJsonObject style{{QStringLiteral("tangent_edges"), true}};
  command = viewEdit(QStringLiteral("D1"), 4, QStringLiteral("hidden_lines"), QStringLiteral("true"), style);
  const QJsonObject changed = command.value(QStringLiteral("style")).toObject();
  CHECK(changed.value(QStringLiteral("hidden_lines")).toBool() && changed.value(QStringLiteral("tangent_edges")).toBool());
  CHECK(!changed.value(QStringLiteral("shaded")).toBool());
  // Edges (mitcad#4621): on where the style leaves it out, turned off
  // with the rest of the style kept.
  CHECK(changed.value(QStringLiteral("edges")) == QJsonValue(true));
  const QJsonObject shadedStyle{{QStringLiteral("shaded"), true}, {QStringLiteral("tangent_edges"), true}};
  const QJsonObject edgesOff =
      viewEdit(QStringLiteral("D1"), 4, QStringLiteral("edges"), QStringLiteral("false"), shadedStyle)
          .value(QStringLiteral("style"))
          .toObject();
  CHECK(edgesOff.value(QStringLiteral("edges")) == QJsonValue(false));
  CHECK(edgesOff.value(QStringLiteral("shaded")).toBool() && edgesOff.value(QStringLiteral("tangent_edges")).toBool());
  const QJsonObject edgesKept{{QStringLiteral("shaded"), true}, {QStringLiteral("edges"), false}};
  CHECK(viewEdit(QStringLiteral("D1"), 4, QStringLiteral("hidden_lines"), QStringLiteral("true"), edgesKept)
            .value(QStringLiteral("style"))
            .toObject()
            .value(QStringLiteral("edges")) == QJsonValue(false));
  command = viewEdit(QStringLiteral("D1"), 4, QStringLiteral("scale"), QStringLiteral("auto"), style);
  CHECK(command.value(QStringLiteral("scale")).toString() == QStringLiteral("parent"));
  command = viewEdit(QStringLiteral("D1"), 4, QStringLiteral("scale"), QStringLiteral("fit"), style);
  CHECK(command.value(QStringLiteral("scale")).toString() == QStringLiteral("fit"));
  command = viewEdit(QStringLiteral("D1"), 4, QStringLiteral("label"), QStringLiteral("VIEW X"), style);
  CHECK(command.value(QStringLiteral("label")).toString() == QStringLiteral("VIEW X"));
  // A section's hatching and direction, a detail's circle, a projected
  // view's side, a base view's subject.
  command = viewEdit(QStringLiteral("D1"), 3, QStringLiteral("hatch"), QStringLiteral("false"), style);
  CHECK(command.value(QStringLiteral("hatch")) == QJsonValue(false));
  command = viewEdit(QStringLiteral("D1"), 3, QStringLiteral("flip"), QStringLiteral("true"), style);
  CHECK(command.value(QStringLiteral("flip")) == QJsonValue(true));
  // Its type and placement (mitcad#3892), as the model's names.
  command = viewEdit(QStringLiteral("D1"), 3, QStringLiteral("section_type"), QStringLiteral("cross_section"), style);
  CHECK(command.value(QStringLiteral("section_type")).toString() == QStringLiteral("cross_section"));
  command = viewEdit(QStringLiteral("D1"), 3, QStringLiteral("placement"), QStringLiteral("revolved"), style);
  CHECK(command.value(QStringLiteral("placement")).toString() == QStringLiteral("revolved"));
  // A Flat Pattern view's bend notes (mitcad#2280).
  command = viewEdit(QStringLiteral("D1"), 5, QStringLiteral("bend_notes"), QStringLiteral("false"), style);
  CHECK(command.value(QStringLiteral("bend_notes")) == QJsonValue(false));
  // And its Flip (mitcad#4696): on and off, as the model's `flipped`.
  command = viewEdit(QStringLiteral("D1"), 5, QStringLiteral("flipped"), QStringLiteral("true"), style);
  CHECK(command.value(QStringLiteral("flipped")) == QJsonValue(true));
  CHECK(!command.contains(QStringLiteral("flip")));
  command = viewEdit(QStringLiteral("D1"), 5, QStringLiteral("flipped"), QStringLiteral("false"), style);
  CHECK(command.value(QStringLiteral("flipped")) == QJsonValue(false));
  command = viewEdit(QStringLiteral("D1"), 4, QStringLiteral("radius"), QStringLiteral("12.5"), style);
  CHECK(command.value(QStringLiteral("radius")).toDouble() == 12.5);
  CHECK(viewEdit(QStringLiteral("D1"), 4, QStringLiteral("radius"), QStringLiteral("big"), style).isEmpty());
  command = viewEdit(QStringLiteral("D1"), 2, QStringLiteral("side"), QStringLiteral("above"), style);
  CHECK(command.value(QStringLiteral("side")).toString() == QStringLiteral("above"));
  command = viewEdit(QStringLiteral("D1"), 1, QStringLiteral("subject"), QStringLiteral(R"({"type": "design"})"), style);
  CHECK(command.value(QStringLiteral("subject")).toObject().value(QStringLiteral("type")).toString() ==
        QStringLiteral("design"));
  // A detail's circle moved from the panel: its centre on the sheet.
  command = viewEdit(QStringLiteral("D1"), 4, QStringLiteral("center"), QStringLiteral("12.5 -3"), style);
  CHECK(command.value(QStringLiteral("center")).toArray() == QJsonArray({12.5, -3.0}));
  CHECK(viewEdit(QStringLiteral("D1"), 4, QStringLiteral("center"), QStringLiteral("12.5"), style).isEmpty());
  CHECK(scaleChoices().first().first == QStringLiteral("auto"));
  CHECK(scaleChoices().first().second == QStringLiteral("Its Parent's"));
  CHECK(scaleChoices(true).first().first == QStringLiteral("fit"));
  // The sheet's scale second, where the view can follow it (mitcad#6965),
  // sent to the model as "sheet".
  for (const bool fit : {true, false}) {
    const QList<QPair<QString, QString>> choices = scaleChoices(fit, false, QStringLiteral("1:2"));
    CHECK(choices.size() == scaleChoices(fit).size() + 1);
    CHECK(choices.at(1).first == QStringLiteral("sheet"));
    CHECK(choices.at(1).second == QStringLiteral("The Sheet's (1:2)"));
    CHECK(scaleEntry(QStringLiteral("the sheet's (1:2)"), choices) == QStringLiteral("sheet"));
  }
  command = viewEdit(QStringLiteral("D1"), 2, QStringLiteral("scale"), QStringLiteral("sheet"), style);
  CHECK(command.value(QStringLiteral("scale")).toString() == QStringLiteral("sheet"));
  // Any ratio typed into a scale field (mitcad#1169), as the model takes it.
  {
    QString ratio;
    const std::optional<double> twoThirds = scaleRatio(QStringLiteral(" 2 : 3 "), &ratio);
    CHECK(twoThirds && std::abs(*twoThirds - 2.0 / 3.0) < 1e-12);
    CHECK(ratio == QStringLiteral("2:3"));
    CHECK(scaleRatio(QStringLiteral("1:1,5"), &ratio) == 1.0 / 1.5);
    CHECK(ratio == QStringLiteral("1:1.5"));
    for (const char* bad : {"abc", "2", "2:", ":3", "0:1", "1:0", "-1:2", "1:2:3", "1/2", "a:b", "inf:1"}) {
      CHECK(!scaleRatio(QString::fromLatin1(bad)));
    }
    const QList<QPair<QString, QString>> choices = scaleChoices(true);
    CHECK(scaleEntry(QStringLiteral("fit the sheet"), choices) == QStringLiteral("fit"));
    CHECK(scaleEntry(QStringLiteral("1:2"), choices) == QStringLiteral("1:2"));
    CHECK(scaleEntry(QStringLiteral("2:3"), choices) == QStringLiteral("2:3"));
    CHECK(scaleEntry(QStringLiteral("1 : 2.5"), choices) == QStringLiteral("1:2.5"));
    CHECK(!scaleEntry(QStringLiteral("abc"), choices));
    CHECK(!scaleEntry(QString(), choices));
  }
  // The Detail tool's automatic scale is named as the view panel names
  // it (mitcad#715).
  const ToolOption* detailScale = optionOf(*detail, QStringLiteral("scale"));
  CHECK(detailScale != nullptr && detailScale->defaultValue == QStringLiteral("auto") &&
        detailScale->choices.value(0).second == QStringLiteral("Twice Its Parent's"));
  CHECK(sideChoices().size() == 8);
  command = viewEdit(QStringLiteral("D1"), 2, QStringLiteral("center_marks"), QStringLiteral("false"), style);
  CHECK(command.value(QStringLiteral("center_marks")) == QJsonValue(false));
  // The model's annotations in a view (mitcad#1406), by its panel's
  // Model Annotations.
  command = viewEdit(QStringLiteral("D1"), 2, QStringLiteral("model_annotations"), QStringLiteral("true"), style);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_view"));
  CHECK(command.value(QStringLiteral("model_annotations")) == QJsonValue(true));
  // Thread Symbols (mitcad#4690): the view's own flag, its style left
  // as it is.
  command = viewEdit(QStringLiteral("D1"), 2, QStringLiteral("thread_symbols"), QStringLiteral("false"), style);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_view"));
  CHECK(command.value(QStringLiteral("view")).toInt() == 2);
  CHECK(command.value(QStringLiteral("thread_symbols")) == QJsonValue(false));
  CHECK(!command.contains(QStringLiteral("style")));
  command = viewEdit(QStringLiteral("D1"), 2, QStringLiteral("thread_symbols"), QStringLiteral("true"), style);
  CHECK(command.value(QStringLiteral("thread_symbols")) == QJsonValue(true));
  // Show Zone in Label (mitcad#6959): a flag, not a text.
  command = viewEdit(QStringLiteral("D1"), 2, QStringLiteral("show_zone"), QStringLiteral("true"), style);
  CHECK(command.value(QStringLiteral("show_zone")) == QJsonValue(true));

  // Model Items (mitcad#1406): no picks, its two check boxes on; the views
  // it works on are the picks' ids, none: all the sheet's.
  const DrawingToolDef* modelItems = drawingTool(QStringLiteral("drawing.model_items"));
  CHECK(modelItems != nullptr);
  if (modelItems != nullptr) {
    CHECK(modelItems->pick == SheetPick::None && !modelItems->place && !modelItems->iconOnly);
    CHECK(toolGroup(*modelItems) == 2);
    CHECK(modelItems->options.size() == 2);
    for (const ToolOption& option : modelItems->options) {
      CHECK(option.kind == ToolOption::Kind::Check && option.defaultValue == QStringLiteral("true"));
    }
    command = modelItems->command(QStringLiteral("D1"), 1, ToolPicks(), none);
    CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("drawing_model_items"));
    CHECK(command.value(QStringLiteral("drawing")).toString() == QStringLiteral("D1"));
    CHECK(command.value(QStringLiteral("sheet")).toInt() == 1);
    CHECK(command.value(QStringLiteral("sketch_dimensions")) == QJsonValue(true));
    CHECK(command.value(QStringLiteral("model_annotations")) == QJsonValue(true));
    CHECK(!command.contains(QStringLiteral("views")));
    ToolPicks selected;
    selected.picks = QJsonArray({2, 3});
    const QHash<QString, QString> annotationsOnly{{QStringLiteral("sketch_dimensions"), QStringLiteral("false")}};
    command = modelItems->command(QStringLiteral("D1"), 0, selected, annotationsOnly);
    CHECK(command.value(QStringLiteral("views")).toArray() == QJsonArray({2, 3}));
    CHECK(command.value(QStringLiteral("sketch_dimensions")) == QJsonValue(false));
    const QHash<QString, QString> neither{{QStringLiteral("sketch_dimensions"), QStringLiteral("false")},
                                          {QStringLiteral("model_annotations"), QStringLiteral("false")}};
    CHECK(modelItems->command(QStringLiteral("D1"), 0, selected, neither).isEmpty());
    CHECK(toolKeywords(QStringLiteral("drawing.model_items")).contains(QStringLiteral("model annotations")));
  }

  // The annotations' tools (mitcad#707 phase 2): the model's picks the
  // workspace found, then the placing click.
  const DrawingToolDef* dimension = drawingTool(QStringLiteral("drawing.dimension"));
  const DrawingToolDef* baseline = drawingTool(QStringLiteral("drawing.baseline"));
  const DrawingToolDef* mark = drawingTool(QStringLiteral("drawing.center_mark"));
  const DrawingToolDef* text = drawingTool(QStringLiteral("drawing.text"));
  const DrawingToolDef* note = drawingTool(QStringLiteral("drawing.note"));
  const DrawingToolDef* finish = drawingTool(QStringLiteral("drawing.finish"));
  const DrawingToolDef* frame = drawingTool(QStringLiteral("drawing.frame"));
  CHECK(dimension && baseline && mark && text && note && finish && frame);
  if (!(dimension && baseline && mark && text && note && finish && frame)) {
    return failures;
  }
  const QJsonObject edge{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                         {QStringLiteral("edge"), QStringLiteral("E{F2:a|F2:b}")}};
  const auto annotationPicks = [&edge](int count, QVector<QPointF> points) {
    ToolPicks out = picks(1, std::move(points));
    for (int i = 0; i < count; ++i) {
      out.picks.append(edge);
    }
    return out;
  };
  // Type Auto by default (mitcad#1272): the picks choose, one or two.
  CHECK(dimension->pickCount(none) == kAutoPicks && dimension->annotationType(none) == QStringLiteral("dimension"));
  const QHash<QString, QString> linear{{QStringLiteral("type"), QStringLiteral("linear")}};
  CHECK(dimension->pickCount(linear) == 2 && dimension->annotationType(linear) == QStringLiteral("linear"));
  const QHash<QString, QString> diameter{{QStringLiteral("type"), QStringLiteral("diameter")}};
  CHECK(dimension->pickCount(diameter) == 1 && dimension->annotationType(diameter) == QStringLiteral("diameter"));
  const QHash<QString, QString> aligned{{QStringLiteral("type"), QStringLiteral("aligned")}};
  CHECK(dimension->annotationType(aligned) == QStringLiteral("linear"));
  for (const ToolOption& option : dimension->options) {
    if (option.id == QStringLiteral("type")) {
      CHECK(option.defaultValue == QStringLiteral("auto") && option.choices.first().first == QStringLiteral("auto"));
      // Diameter stays last (the Linux UI test chooses it with End).
      CHECK(option.choices.last().first == QStringLiteral("diameter"));
    }
  }
  // Auto: one pick or two, placed; none, three or no place make nothing.
  CHECK(dimension->command(QStringLiteral("D1"), 0, annotationPicks(0, {QPointF(1, 2)}), none).isEmpty());
  CHECK(dimension->command(QStringLiteral("D1"), 0, annotationPicks(1, {}), none).isEmpty());
  CHECK(dimension->command(QStringLiteral("D1"), 0, annotationPicks(3, {QPointF(1, 2)}), none).isEmpty());
  command = dimension->command(QStringLiteral("D1"), 0, annotationPicks(1, {QPointF(150, 90)}), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("dimension"));
  CHECK(command.value(QStringLiteral("picks")).toArray().size() == 1);
  CHECK(!command.contains(QStringLiteral("along")));
  command = dimension->command(QStringLiteral("D1"), 0, annotationPicks(2, {QPointF(150, 90)}), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("dimension"));
  // Linear: not without its picks and its place.
  CHECK(dimension->command(QStringLiteral("D1"), 0, annotationPicks(1, {QPointF(1, 2)}), linear).isEmpty());
  CHECK(dimension->command(QStringLiteral("D1"), 0, annotationPicks(2, {}), linear).isEmpty());
  command = dimension->command(QStringLiteral("D1"), 0, annotationPicks(2, {QPointF(150, 90)}), linear);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("linear"));
  CHECK(command.value(QStringLiteral("view")).toInt() == 1);
  CHECK(command.value(QStringLiteral("picks")).toArray().size() == 2);
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({150.0, 90.0}));
  CHECK(!command.contains(QStringLiteral("along")));
  command = dimension->command(QStringLiteral("D1"), 0, annotationPicks(2, {QPointF(1, 2)}), aligned);
  CHECK(command.value(QStringLiteral("along")).toString() == QStringLiteral("aligned"));
  // Horizontal or Vertical of the right-click menu (mitcad#7829) comes
  // before what the Type gives.
  for (QHash<QString, QString> options : {none, aligned}) {
    options.insert(QLatin1String(kPlacingAxisOption), QStringLiteral("vertical"));
    command = dimension->command(QStringLiteral("D1"), 0, annotationPicks(2, {QPointF(1, 2)}), options);
    CHECK(command.value(QStringLiteral("along")).toString() == QStringLiteral("vertical"));
  }
  // A round picked with a side is the round picked without one: not a
  // second pick; its center is a point of its own.
  QJsonObject nearSide = edge;
  nearSide.insert(QStringLiteral("tangent"), QJsonObject{{QStringLiteral("side"), QStringLiteral("near")}});
  QJsonObject centerPoint = edge;
  centerPoint.insert(QStringLiteral("point"), QStringLiteral("center"));
  CHECK(pickSide(nearSide) == QStringLiteral("near") && pickSide(edge).isEmpty());
  CHECK(hasPick(QJsonArray{nearSide}, edge) && hasPick(QJsonArray{edge}, nearSide));
  CHECK(!hasPick(QJsonArray{nearSide}, centerPoint) && !hasPick(QJsonArray{QJsonValue()}, edge));
  // A baseline: two picks at least, placed by the free click.
  CHECK(baseline->pickCount(none) == kOpenPicks && !baseline->place);
  CHECK(baseline->command(QStringLiteral("D1"), 0, annotationPicks(1, {QPointF(1, 2)}), none).isEmpty());
  command = baseline->command(QStringLiteral("D1"), 0, annotationPicks(3, {QPointF(1, 2)}), none);
  CHECK(command.value(QStringLiteral("series")).toString() == QStringLiteral("baseline"));
  CHECK(command.value(QStringLiteral("along")).toString() == QStringLiteral("horizontal"));
  // A centre mark at once, on its pick.
  command = mark->command(QStringLiteral("D1"), 0, annotationPicks(1, {}), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("center_mark"));
  // Text: on the sheet, with its text (a dialog asks when the option has
  // none); a note on its leader.
  CHECK(text->command(QStringLiteral("D1"), 2, picks(0, {QPointF(30, 40)}), none).isEmpty());
  command = text->command(QStringLiteral("D1"), 2, picks(0, {QPointF(30, 40)}),
                          {{QStringLiteral("text"), QStringLiteral("GENERAL NOTES")}});
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("text"));
  CHECK(command.value(QStringLiteral("sheet")).toInt() == 2);
  CHECK(command.value(QStringLiteral("text")).toString() == QStringLiteral("GENERAL NOTES"));
  command = note->command(QStringLiteral("D1"), 0, annotationPicks(1, {QPointF(5, 6)}),
                          {{QStringLiteral("text"), QStringLiteral("DEBURR")}});
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("note"));
  CHECK(command.value(QStringLiteral("text")).toString() == QStringLiteral("DEBURR"));
  // A hole callout (mitcad#2054): in the Text group after Note, one pick of
  // a circle or a round face, then where its text goes; its lines are the
  // hole's, so it sends no text. It stays on for the next hole.
  const DrawingToolDef* callout = drawingTool(QStringLiteral("drawing.hole_callout"));
  CHECK(callout != nullptr);
  if (callout != nullptr) {
    CHECK(callout->name == QStringLiteral("Hole Callout") && toolGroup(*callout) == 3);
    CHECK(callout->pick == SheetPick::Picks && callout->place && callout->iconOnly && callout->options.isEmpty());
    CHECK(callout->pickCount(none) == 1 && callout->annotationType(none) == QStringLiteral("hole_callout"));
    qsizetype noteAt = -1;
    qsizetype calloutAt = -1;
    for (qsizetype i = 0; i < drawingTools().size(); ++i) {
      if (drawingTools()[i].id == QStringLiteral("drawing.note")) {
        noteAt = i;
      } else if (drawingTools()[i].id == QStringLiteral("drawing.hole_callout")) {
        calloutAt = i;
      }
    }
    CHECK(noteAt >= 0 && calloutAt == noteAt + 1);
    CHECK(callout->command(QStringLiteral("D1"), 0, annotationPicks(1, {}), none).isEmpty());
    CHECK(callout->command(QStringLiteral("D1"), 0, annotationPicks(0, {QPointF(5, 6)}), none).isEmpty());
    command = callout->command(QStringLiteral("D1"), 0, annotationPicks(1, {QPointF(5, 6)}), none);
    CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
    CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("hole_callout"));
    CHECK(command.value(QStringLiteral("view")).toInt() == 1);
    CHECK(command.value(QStringLiteral("picks")).toArray().size() == 1);
    CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({5.0, 6.0}));
    CHECK(!command.contains(QStringLiteral("text")));
    CHECK(annotationName(QStringLiteral("hole_callout")) == QStringLiteral("Hole Callout"));
    // Its own texts: a line break kept inside, the ends trimmed.
    command = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("after"), QStringLiteral(" DEBURR\nBOTH SIDES "));
    CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("after")).toString() ==
          QStringLiteral("DEBURR\nBOTH SIDES"));
    // A line break at the end of Text Before or the start of Text After
    // kept (mitcad#2212), the spaces round it trimmed; alone, nothing.
    const auto sent = [](const QString& field, const QString& value) {
      return annotationEdit(QStringLiteral("D1"), 4, field, value)
          .value(QStringLiteral("format"))
          .toObject()
          .value(field)
          .toString();
    };
    CHECK(sent(QStringLiteral("before"), QStringLiteral(" TYP \n\n ")) == QStringLiteral("TYP\n"));
    CHECK(sent(QStringLiteral("after"), QStringLiteral(" \r\n2 PLACES ")) == QStringLiteral("\n2 PLACES"));
    CHECK(sent(QStringLiteral("before"), QStringLiteral("\nTYP")) == QStringLiteral("TYP"));
    CHECK(sent(QStringLiteral("after"), QStringLiteral("2 PLACES\n")) == QStringLiteral("2 PLACES"));
    CHECK(sent(QStringLiteral("before"), QStringLiteral("\n")).isEmpty());
    // Pitch Circle and Angular Spacing (mitcad#6706), its own fields and no
    // format; a template's placeholders and line break sent as typed.
    // A dimension's Inspection outline (mitcad#7749) likewise.
    for (const QString& box : {QStringLiteral("pitch_circle"), QStringLiteral("angular_spacing"),
                               QStringLiteral("inspection_outline")}) {
      command = annotationEdit(QStringLiteral("D1"), 4, box, QStringLiteral("true"));
      CHECK(command.value(box) == QJsonValue(true) && !command.contains(QStringLiteral("format")));
      command = annotationEdit(QStringLiteral("D1"), 4, box, QStringLiteral("false"));
      CHECK(command.value(box) == QJsonValue(false));
    }
    CHECK(sent(QStringLiteral("replace"), QStringLiteral("<quantity> Nos\n@ <pcd> PCD ")) ==
          QStringLiteral("<quantity> Nos\n@ <pcd> PCD"));
  }
  // A frame takes its tolerance from its dialog, as the model's JSON.
  CHECK(frame->command(QStringLiteral("D1"), 0, annotationPicks(1, {QPointF(5, 6)}), none).isEmpty());
  command = frame->command(QStringLiteral("D1"), 0, annotationPicks(1, {QPointF(5, 6)}),
                           {{QStringLiteral("frame"), QStringLiteral(R"({"characteristic": "flatness", "value": 0.1})")}});
  CHECK(command.value(QStringLiteral("frame")).toObject().value(QStringLiteral("value")).toDouble() == 0.1);
  // A surface finish symbol: its process and requirement.
  command = finish->command(QStringLiteral("D1"), 0, annotationPicks(1, {}),
                            {{QStringLiteral("text"), QStringLiteral(" Ra 1.6 ")}});
  const QJsonObject requirement = command.value(QStringLiteral("finish")).toObject();
  CHECK(requirement.value(QStringLiteral("process")).toString() == QStringLiteral("removal"));
  CHECK(requirement.value(QStringLiteral("text")).toString() == QStringLiteral("Ra 1.6"));

  // An annotation's properties as its panel edits them.
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("along"), QStringLiteral("vertical"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_annotation"));
  CHECK(command.value(QStringLiteral("annotation")).toInt() == 3);
  CHECK(command.value(QStringLiteral("along")).toString() == QStringLiteral("vertical"));
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("before"), QStringLiteral(" 4 x "));
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("before")).toString() ==
        QStringLiteral("4 x"));
  // Replace Value (mitcad#1292): its text, empty back to the measured value.
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("replace"), QStringLiteral(" SEE NOTE "));
  CHECK(command.value(QStringLiteral("format")).toObject() ==
        QJsonObject({{QStringLiteral("replace"), QStringLiteral("SEE NOTE")}}));
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("replace"), QStringLiteral(" "));
  CHECK(command.value(QStringLiteral("format")).toObject().contains(QStringLiteral("replace")));
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("replace")).isNull());
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("prefix"), QStringLiteral("auto"));
  CHECK(command.value(QStringLiteral("format")).toObject().value(QStringLiteral("prefix")).isNull());
  // The panel's Prefix row (mitcad#4356): Auto, Ø and None, each as its
  // label shows it, and a prefix typed; Ø "Ø", None "" and Auto null in the
  // format sent.
  {
    const QList<QPair<QString, QString>> prefixes = annotationPrefixChoices();
    CHECK(prefixes.size() == 3);
    const auto sentPrefix = [&prefixes](const QString& text) {
      return annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("prefix"), annotationPrefixValue(text, prefixes))
          .value(QStringLiteral("format"))
          .toObject();
    };
    const QJsonObject diameterFormat = sentPrefix(prefixes.at(1).second);
    CHECK(diameterFormat == QJsonObject({{QStringLiteral("prefix"), QStringLiteral("Ø")}}));
    const QJsonObject noneFormat = sentPrefix(prefixes.at(2).second);
    CHECK(noneFormat.value(QStringLiteral("prefix")).isString());
    CHECK(noneFormat.value(QStringLiteral("prefix")).toString().isEmpty());
    const QJsonObject own = sentPrefix(prefixes.at(0).second);
    CHECK(own.contains(QStringLiteral("prefix")));
    CHECK(own.value(QStringLiteral("prefix")).isNull());
    CHECK(sentPrefix(QStringLiteral(" SR ")) == QJsonObject({{QStringLiteral("prefix"), QStringLiteral("SR")}}));
    CHECK(sentPrefix(QStringLiteral(" ")).value(QStringLiteral("prefix")).toString().isEmpty());
    // What the row shows: Auto without a prefix of its own, else it.
    CHECK(annotationPrefixShown(QJsonObject()) == QStringLiteral("auto"));
    CHECK(annotationPrefixShown({{QStringLiteral("prefix"), QJsonValue(QJsonValue::Null)}}) == QStringLiteral("auto"));
    CHECK(annotationPrefixShown({{QStringLiteral("prefix"), QStringLiteral("Ø")}}) == QStringLiteral("Ø"));
    CHECK(annotationPrefixShown({{QStringLiteral("prefix"), QString()}}).isEmpty());
  }
  CHECK(annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("letter"), QStringLiteral(" ")).isEmpty());
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("finish_text"), QStringLiteral(""),
                           QJsonObject{{QStringLiteral("process"), QStringLiteral("any")},
                                       {QStringLiteral("text"), QStringLiteral("Ra 3.2")}});
  CHECK(command.value(QStringLiteral("finish")).toObject() ==
        QJsonObject({{QStringLiteral("process"), QStringLiteral("any")}}));
  CHECK(annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("height"), QStringLiteral("0")).isEmpty());
  CHECK(annotationName(QStringLiteral("linear")) == QStringLiteral("Dimension"));
  CHECK(annotationName(QStringLiteral("center_mark")) == QStringLiteral("Center Mark"));
  CHECK(annotationName(QStringLiteral("datum")) == QStringLiteral("Datum Label"));

  // The tables' tools (mitcad#707 phase 3): a click on a view, then where
  // the table goes; a balloon on its pick, then its place.
  const DrawingToolDef* holes = drawingTool(QStringLiteral("drawing.hole_table"));
  const DrawingToolDef* parts = drawingTool(QStringLiteral("drawing.parts_list"));
  const DrawingToolDef* balloon = drawingTool(QStringLiteral("drawing.balloon"));
  CHECK(holes && parts && balloon);
  if (!(holes && parts && balloon)) {
    return failures;
  }
  CHECK(holes->pick == SheetPick::ViewThenPlace && parts->pick == SheetPick::ViewThenPlace);
  CHECK(holes->place && parts->place && balloon->place);
  CHECK(holes->command(QStringLiteral("D1"), 0, picks(2, {QPointF(80, 160)}), none).isEmpty());
  command = holes->command(QStringLiteral("D1"), 0, picks(2, {QPointF(80, 160), QPointF(250, 270)}), none);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("hole_table"));
  CHECK(command.value(QStringLiteral("view")).toInt() == 2);
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({250.0, 270.0}));
  // The options at their defaults are left out (mitcad#5676): the sheet
  // template's table format, else the model's defaults (the same), give
  // them.
  const QJsonObject holeSettings = command.value(QStringLiteral("table")).toObject();
  CHECK(holeSettings.isEmpty());
  const QJsonObject numbered = holes->command(QStringLiteral("D1"), 0, picks(2, {QPointF(80, 160), QPointF(250, 270)}),
                                              {{QStringLiteral("origin"), QStringLiteral("model")},
                                               {QStringLiteral("tags"), QStringLiteral("numbers")}})
                                   .value(QStringLiteral("table"))
                                   .toObject();
  CHECK(numbered.value(QStringLiteral("origin")).toString() == QStringLiteral("model"));
  CHECK(numbered.value(QStringLiteral("tags")).toString() == QStringLiteral("numbers"));
  command = parts->command(QStringLiteral("D1"), 0, picks(1, {QPointF(80, 160), QPointF(300, 280)}),
                           {{QStringLiteral("levels"), QStringLiteral("parts")}});
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("parts_list"));
  CHECK(command.value(QStringLiteral("table")).toObject().value(QStringLiteral("levels")).toString() ==
        QStringLiteral("parts"));
  CHECK(!command.value(QStringLiteral("table")).toObject().contains(QStringLiteral("group_identical")));
  const QJsonObject groupedParts = parts->command(QStringLiteral("D1"), 0,
      picks(1, {QPointF(80, 160), QPointF(300, 280)}),
      {{QStringLiteral("group_identical"), QStringLiteral("true")}});
  CHECK(groupedParts.value(QStringLiteral("table")).toObject().value(QStringLiteral("group_identical")) == QJsonValue(true));
  // Its balloons with it unless the option is off (mitcad#725).
  CHECK(command.value(QStringLiteral("balloons")) == QJsonValue(true));
  command = parts->command(QStringLiteral("D1"), 0, picks(1, {QPointF(80, 160), QPointF(300, 280)}),
                           {{QStringLiteral("balloons"), QStringLiteral("false")}});
  CHECK(!command.contains(QStringLiteral("balloons")));
  CHECK(balloon->pickCount(none) == 1 && balloon->annotationType(none) == QStringLiteral("balloon"));
  CHECK(balloon->command(QStringLiteral("D1"), 0, annotationPicks(1, {}), none).isEmpty());
  command = balloon->command(QStringLiteral("D1"), 0, annotationPicks(1, {QPointF(5, 6)}), none);
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("balloon"));
  CHECK(command.value(QStringLiteral("picks")).toArray().size() == 1);
  // A table's settings as its panel edits them.
  command = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("columns"), QStringLiteral("item, name ,Vendor"));
  CHECK(command.value(QStringLiteral("table")).toObject().value(QStringLiteral("columns")).toArray() ==
        QJsonArray({QStringLiteral("item"), QStringLiteral("name"), QStringLiteral("Vendor")}));
  CHECK(annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("columns"), QStringLiteral(" , ")).isEmpty());
  command = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("sort"), QString());
  CHECK(command.value(QStringLiteral("table")).toObject().value(QStringLiteral("sort")).isNull());
  // A cleared title: no title, not the table's own (mitcad#5427).
  command = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("title"), QStringLiteral("  "));
  CHECK(command.value(QStringLiteral("table")).toObject().value(QStringLiteral("title")) == QJsonValue(QString()));
  command = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("title"), QStringLiteral(" PARTS "));
  CHECK(command.value(QStringLiteral("table")).toObject().value(QStringLiteral("title")) ==
        QJsonValue(QStringLiteral("PARTS")));
  command = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("descending"), QStringLiteral("true"));
  CHECK(command.value(QStringLiteral("table")).toObject().value(QStringLiteral("descending")) == QJsonValue(true));
  command = annotationEdit(QStringLiteral("D1"), 4, QStringLiteral("tags"), QStringLiteral("numbers"));
  CHECK(command.value(QStringLiteral("table")).toObject().value(QStringLiteral("tags")).toString() ==
        QStringLiteral("numbers"));
  CHECK(annotationName(QStringLiteral("parts_list")) == QStringLiteral("Bill of Materials"));
  CHECK(annotationName(QStringLiteral("balloon")) == QStringLiteral("Balloon"));
  // A bend table (mitcad#3124): a click on a Flat Pattern view, then where
  // the table goes; in the Tables group with its own settings left to its
  // panel.
  const DrawingToolDef* bends = drawingTool(QStringLiteral("drawing.bend_table"));
  CHECK(bends != nullptr);
  if (bends != nullptr) {
    CHECK(bends->name == QStringLiteral("Bend Table") && toolGroup(*bends) == 5);
    CHECK(bends->pick == SheetPick::ViewThenPlace && bends->place && bends->options.isEmpty());
    CHECK(bends->command(QStringLiteral("D1"), 0, picks(3, {QPointF(80, 160)}), none).isEmpty());
    command = bends->command(QStringLiteral("D1"), 0, picks(3, {QPointF(80, 160), QPointF(260, 60)}), none);
    CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
    CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("bend_table"));
    CHECK(command.value(QStringLiteral("view")).toInt() == 3);
    CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({260.0, 60.0}));
    CHECK(command.value(QStringLiteral("table")).toObject().isEmpty());
    CHECK(toolKeywords(QStringLiteral("drawing.bend_table")).contains(QStringLiteral("bend order")));
  }
  CHECK(annotationName(QStringLiteral("bend_table")) == QStringLiteral("Bend Table"));
  // Drawn outside the model (mitcad#729): a line in the view under its
  // first click, or on the sheet; an arc of three points; a text in a
  // view when chosen.
  const DrawingToolDef* line = drawingTool(QStringLiteral("drawing.line"));
  const DrawingToolDef* arc = drawingTool(QStringLiteral("drawing.arc"));
  const DrawingToolDef* pattern = drawingTool(QStringLiteral("drawing.center_pattern"));
  const DrawingToolDef* extension = drawingTool(QStringLiteral("drawing.edge_extension"));
  CHECK(line && arc && pattern && extension);
  if (!(line && arc && pattern && extension)) {
    return failures;
  }
  CHECK(line->pick == SheetPick::Segment && arc->pick == SheetPick::ArcPoints);
  CHECK(line->command(QStringLiteral("D1"), 0, picks(2, {QPointF(1, 2)}), {}).isEmpty());
  QJsonObject drawn = line->command(QStringLiteral("D1"), 1, picks(2, {QPointF(1, 2), QPointF(3, 4)}), {});
  CHECK(drawn.value(QStringLiteral("type")).toString() == QStringLiteral("line"));
  CHECK(drawn.value(QStringLiteral("view")).toInt() == 2 && !drawn.contains(QStringLiteral("sheet")));
  CHECK(drawn.value(QStringLiteral("points")).toArray().size() == 2);
  // Its width and pattern (mitcad#1447): Thin and Continuous by default.
  CHECK(drawn.value(QStringLiteral("width")).toString() == QStringLiteral("thin"));
  CHECK(drawn.value(QStringLiteral("pattern")).toString() == QStringLiteral("continuous"));
  CHECK(!drawn.contains(QStringLiteral("pen")));
  drawn = line->command(QStringLiteral("D1"), 1, picks(0, {QPointF(1, 2), QPointF(3, 4)}),
                        {{QStringLiteral("width"), QStringLiteral("thick")}});
  CHECK(drawn.value(QStringLiteral("sheet")).toInt() == 1 && !drawn.contains(QStringLiteral("view")));
  CHECK(drawn.value(QStringLiteral("width")).toString() == QStringLiteral("thick"));
  drawn = line->command(QStringLiteral("D1"), 1, picks(0, {QPointF(1, 2), QPointF(3, 4)}),
                        {{QStringLiteral("width"), QStringLiteral("extra_thick")},
                         {QStringLiteral("pattern"), QStringLiteral("dashed")}});
  CHECK(drawn.value(QStringLiteral("width")).toString() == QStringLiteral("extra_thick"));
  CHECK(drawn.value(QStringLiteral("pattern")).toString() == QStringLiteral("dashed"));
  drawn = line->command(QStringLiteral("D1"), 1, picks(2, {QPointF(1, 2), QPointF(3, 4)}),
                        {{QStringLiteral("attach"), QStringLiteral("sheet")}});
  CHECK(drawn.value(QStringLiteral("sheet")).toInt() == 1);
  CHECK(arc->command(QStringLiteral("D1"), 0, picks(2, {QPointF(0, 0), QPointF(1, 0)}), {}).isEmpty());
  drawn = arc->command(QStringLiteral("D1"), 0, picks(2, {QPointF(0, 0), QPointF(1, 0), QPointF(0, 1)}), {});
  CHECK(drawn.value(QStringLiteral("type")).toString() == QStringLiteral("arc"));
  CHECK(drawn.value(QStringLiteral("points")).toArray().size() == 3);
  drawn = text->command(QStringLiteral("D1"), 0, picks(3, {QPointF(30, 40)}),
                        {{QStringLiteral("text"), QStringLiteral("KEEP CLEAR")},
                         {QStringLiteral("attach"), QStringLiteral("view")}});
  CHECK(drawn.value(QStringLiteral("view")).toInt() == 3 && !drawn.contains(QStringLiteral("sheet")));
  // A centre pattern of one hole; edge extensions of two edges, or one.
  drawn = pattern->command(QStringLiteral("D1"), 0, annotationPicks(1, {}), {});
  CHECK(drawn.value(QStringLiteral("type")).toString() == QStringLiteral("center_pattern"));
  CHECK(pattern->annotationType({}) == QStringLiteral("center_pattern"));
  CHECK(extension->pickCount({}) == 2);
  CHECK(extension->pickCount({{QStringLiteral("edges"), QStringLiteral("one")}}) == 1);
  CHECK(extension->command(QStringLiteral("D1"), 0, annotationPicks(1, {}), {}).isEmpty());
  drawn = extension->command(QStringLiteral("D1"), 0, annotationPicks(2, {}), {});
  CHECK(drawn.value(QStringLiteral("type")).toString() == QStringLiteral("edge_extension"));
  CHECK(toolGroup(*line) == 1 && toolGroup(*pattern) == 1 && toolGroup(*extension) == 1);
  CHECK(toolKeywords(QStringLiteral("drawing.center_pattern")).contains(QStringLiteral("bolt circle")));
  CHECK(annotationName(QStringLiteral("edge_extension")) == QStringLiteral("Edge Extension"));
  CHECK(annotationName(QStringLiteral("arc")) == QStringLiteral("Arc"));
  // A view turned (mitcad#729); an annotation's letters back to the
  // drawing's; a line's pen; the drawing's decimals and letters.
  command = viewEdit(QStringLiteral("D1"), 1, QStringLiteral("rotation"), QStringLiteral("-90"), QJsonObject());
  CHECK(command.value(QStringLiteral("rotation")).toDouble() == -90.0);
  CHECK(viewEdit(QStringLiteral("D1"), 1, QStringLiteral("rotation"), QStringLiteral("left"), QJsonObject()).isEmpty());
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("height"), QString());
  CHECK(command.value(QStringLiteral("height")).isNull() && command.contains(QStringLiteral("height")));
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("pen"), QStringLiteral("hidden"));
  CHECK(command.value(QStringLiteral("pen")).toString() == QStringLiteral("hidden"));
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("decimals"), QStringLiteral("2"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing"));
  CHECK(command.value(QStringLiteral("decimals")).toInt() == 2);
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("decimals"), QStringLiteral("auto"));
  CHECK(command.value(QStringLiteral("decimals")).isNull());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("decimals"), QStringLiteral("7")).isEmpty());
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("text_height"), QStringLiteral("5"));
  CHECK(command.value(QStringLiteral("text_height")).toDouble() == 5.0);
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("text_height"), QString());
  CHECK(command.value(QStringLiteral("text_height")).isNull());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("text_height"), QStringLiteral("0")).isEmpty());
  // The drawing's standard (mitcad#2047).
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("standard"), QStringLiteral("asme"));
  CHECK(command.value(QStringLiteral("standard")).toString() == QStringLiteral("asme"));
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("standard"), QStringLiteral("din")).isEmpty());
  // The drawing's Decimal Separator (mitcad#4118).
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("decimal_separator"), QStringLiteral("comma"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing"));
  CHECK(command.value(QStringLiteral("decimal_separator")).toString() == QStringLiteral("comma"));
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("decimal_separator"), QStringLiteral("point"));
  CHECK(command.value(QStringLiteral("decimal_separator")).toString() == QStringLiteral("point"));
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("decimal_separator"), QStringLiteral("space")).isEmpty());
  // The drawing's View Label Height (mitcad#4360): 1.8 to 20 mm, empty
  // for the default.
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("label_height"), QStringLiteral("3.5"));
  CHECK(command.value(QStringLiteral("label_height")).toDouble() == 3.5);
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("label_height"), QString());
  CHECK(command.value(QStringLiteral("label_height")).isNull() && command.contains(QStringLiteral("label_height")));
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("label_height"), QStringLiteral("1")).isEmpty());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("label_height"), QStringLiteral("25")).isEmpty());
  // The drawing's Extension Line Gap (mitcad#4359): 0 to 10 mm, empty for
  // the default.
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("extension_gap"), QStringLiteral("2.5"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing"));
  CHECK(command.value(QStringLiteral("extension_gap")).toDouble() == 2.5);
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("extension_gap"), QStringLiteral("0"));
  CHECK(command.value(QStringLiteral("extension_gap")).toDouble() == 0.0);
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("extension_gap"), QString());
  CHECK(command.value(QStringLiteral("extension_gap")).isNull() && command.contains(QStringLiteral("extension_gap")));
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("extension_gap"), QStringLiteral("-1")).isEmpty());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("extension_gap"), QStringLiteral("10.5")).isEmpty());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("extension_gap"), QStringLiteral("wide")).isEmpty());
  // The drawing's Line Widths (mitcad#4683): a set by its key, Custom's
  // widths 0.05 to 2 mm, empty for ISO 128's.
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("line_widths"), QStringLiteral("asme_y14_2"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing"));
  CHECK(command.value(QStringLiteral("line_widths")).toString() == QStringLiteral("asme_y14_2"));
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("line_widths"), QStringLiteral("custom"));
  CHECK(command.value(QStringLiteral("line_widths")).toString() == QStringLiteral("custom"));
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("line_widths"), QStringLiteral("asme")).isEmpty());
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("thick_width"), QStringLiteral("0.5"));
  CHECK(command.value(QStringLiteral("thick_width")).toDouble() == 0.5);
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("thin_width"), QString());
  CHECK(command.value(QStringLiteral("thin_width")).isNull() && command.contains(QStringLiteral("thin_width")));
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("extra_thick_width"), QStringLiteral("2"));
  CHECK(command.value(QStringLiteral("extra_thick_width")).toDouble() == 2.0);
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("thin_width"), QStringLiteral("0.01")).isEmpty());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("thick_width"), QStringLiteral("2.5")).isEmpty());
  CHECK(drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("extra_thick_width"), QStringLiteral("wide")).isEmpty());
  // The drawing's New Dimension Color (mitcad#6704): a color by its key,
  // Auto as null.
  command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("dimension_color"), QStringLiteral("blue"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing"));
  CHECK(command.value(QStringLiteral("drawing")).toString() == QStringLiteral("D1"));
  CHECK(command.value(QStringLiteral("dimension_color")).toString() == QStringLiteral("blue"));
  for (const QString& noColor : {QString(), QStringLiteral("auto")}) {
    command = drawingDefaultsEdit(QStringLiteral("D1"), QStringLiteral("dimension_color"), noColor);
    CHECK(command.value(QStringLiteral("dimension_color")).isNull() &&
          command.contains(QStringLiteral("dimension_color")));
  }
  // Width and Pattern, two choices that combine (mitcad#1447); Extra Thick
  // right after Thick (mitcad#1402).
  CHECK(widthChoices().size() == 3 && widthChoices().first().first == QStringLiteral("thin"));
  CHECK(widthChoices().at(1).first == QStringLiteral("thick") &&
        widthChoices().at(2).first == QStringLiteral("extra_thick") &&
        widthChoices().at(2).second == QStringLiteral("Extra Thick"));
  CHECK(patternChoices().size() == 6 && patternChoices().first().first == QStringLiteral("continuous"));
  // Dotted and Dash Dot (mitcad#5811).
  CHECK(patternChoices().at(4).first == QStringLiteral("dotted") &&
        patternChoices().at(4).second == QStringLiteral("Dotted") &&
        patternChoices().at(5).first == QStringLiteral("dash_dotted") &&
        patternChoices().at(5).second == QStringLiteral("Dash Dot"));
  CHECK(patternChoices().at(1).first == QStringLiteral("dashed") &&
        patternChoices().at(1).second == QStringLiteral("Dashed") &&
        patternChoices().at(2).first == QStringLiteral("chain") &&
        patternChoices().at(2).second == QStringLiteral("Center Line"));
  // The long dash double dot (mitcad#1546).
  CHECK(patternChoices().at(3).first == QStringLiteral("phantom") &&
        patternChoices().at(3).second == QStringLiteral("Long Dash Double Dot"));
  // Edit Line of a projected edge (mitcad#1546): the edge, its body or its
  // component, as the model's `lines` name them.
  {
    const QJsonObject pick{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                           {QStringLiteral("occurrence"), QStringLiteral("O1")},
                           {QStringLiteral("edge"), QStringLiteral("E{a|b}")}};
    QJsonObject edit = lineStyleEdit(QStringLiteral("D1"), 2, pick, QStringLiteral("edge"), QStringLiteral("thick"),
                                     QStringLiteral("phantom"));
    CHECK(edit.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_line"));
    CHECK(edit.value(QStringLiteral("view")).toInt() == 2);
    CHECK(edit.value(QStringLiteral("body")).toString() == QStringLiteral("F2.b0"));
    CHECK(edit.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1"));
    CHECK(edit.value(QStringLiteral("edge")).toString() == QStringLiteral("E{a|b}"));
    CHECK(edit.value(QStringLiteral("width")).toString() == QStringLiteral("thick"));
    CHECK(edit.value(QStringLiteral("pattern")).toString() == QStringLiteral("phantom"));
    edit = lineStyleEdit(QStringLiteral("D1"), 2, pick, QStringLiteral("body"), QString(), QString(), true);
    CHECK(!edit.contains(QStringLiteral("edge")) && !edit.contains(QStringLiteral("width")));
    CHECK(edit.value(QStringLiteral("reset")).toBool());
    edit = lineStyleEdit(QStringLiteral("D1"), 2, pick, QStringLiteral("component"), QStringLiteral("thin"),
                         QStringLiteral("dashed"));
    CHECK(!edit.contains(QStringLiteral("body")) && edit.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1"));
    QJsonObject alone = pick;
    alone.remove(QStringLiteral("occurrence"));
    CHECK(lineStyleEdit(QStringLiteral("D1"), 2, alone, QStringLiteral("component"), QStringLiteral("thin"),
                        QStringLiteral("dashed"))
              .isEmpty());
    const QJsonArray lines{QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                                       {QStringLiteral("occurrence"), QStringLiteral("O1")},
                                       {QStringLiteral("edge"), QStringLiteral("E{a|b}")},
                                       {QStringLiteral("width"), QStringLiteral("thick")},
                                       {QStringLiteral("pattern"), QStringLiteral("phantom")}},
                           QJsonObject{{QStringLiteral("occurrence"), QStringLiteral("O1")},
                                       {QStringLiteral("width"), QStringLiteral("thin")},
                                       {QStringLiteral("pattern"), QStringLiteral("chain")}}};
    const auto own = lineStyleOf(lines, pick, QStringLiteral("edge"));
    CHECK(own && own->first == QStringLiteral("thick") && own->second == QStringLiteral("phantom"));
    CHECK(!lineStyleOf(lines, pick, QStringLiteral("body")));
    const auto component = lineStyleOf(lines, pick, QStringLiteral("component"));
    CHECK(component && component->second == QStringLiteral("chain"));
    CHECK(lineStylesText(lines) ==
          QStringLiteral("edge E{a|b} of F2.b0 in O1 thick phantom; occurrence O1 thin chain"));
    CHECK(lineStylesText(QJsonArray()) == QStringLiteral("none"));
    // Color, Show line and several edges (mitcad#5933).
    LineLook look;
    look.color = QStringLiteral("red");
    look.shown = false;
    QJsonObject withLook = lineLookEdit(QStringLiteral("D1"), 2, pick, QStringLiteral("edge"), look);
    CHECK(withLook.value(QStringLiteral("color")).toString() == QStringLiteral("red"));
    CHECK(withLook.value(QStringLiteral("shown")).toBool(true) == false);
    CHECK(withLook.value(QStringLiteral("width")).toString() == QStringLiteral("thick"));
    CHECK(withLook.value(QStringLiteral("edge")).toString() == QStringLiteral("E{a|b}"));
    withLook = lineLookEdit(QStringLiteral("D1"), 2, pick, QStringLiteral("edge"), LineLook(), true);
    CHECK(withLook.value(QStringLiteral("reset")).toBool() && !withLook.contains(QStringLiteral("color")) &&
          !withLook.contains(QStringLiteral("shown")));
    const QJsonObject second{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                             {QStringLiteral("edge"), QStringLiteral("E{c|d}")}};
    const QJsonObject third{{QStringLiteral("body"), QStringLiteral("F4.b0")},
                            {QStringLiteral("occurrence"), QStringLiteral("O2")},
                            {QStringLiteral("edge"), QStringLiteral("E{e|f}")}};
    CHECK(sameEdgePick(pick, pick) && !sameEdgePick(pick, second));
    const QJsonObject several =
        lineLookEdit(QStringLiteral("D1"), 2, pick, QStringLiteral("edge"), look, false, {pick, second, third});
    const QJsonArray edges = several.value(QStringLiteral("edges")).toArray();
    CHECK(edges.size() == 3);
    CHECK(!several.contains(QStringLiteral("edge")) && !several.contains(QStringLiteral("body")));
    CHECK(edges.at(0).toObject().value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1"));
    CHECK(edges.at(1).toObject().value(QStringLiteral("edge")).toString() == QStringLiteral("E{c|d}"));
    CHECK(!edges.at(1).toObject().contains(QStringLiteral("occurrence")));
    CHECK(edges.at(2).toObject().value(QStringLiteral("body")).toString() == QStringLiteral("F4.b0"));
    // Its body's choice takes no other edges.
    CHECK(!lineLookEdit(QStringLiteral("D1"), 2, pick, QStringLiteral("body"), look, false, {second})
               .contains(QStringLiteral("edges")));
    QJsonArray looked = lines;
    QJsonObject first = looked.at(0).toObject();
    first.insert(QStringLiteral("color"), QStringLiteral("blue"));
    first.insert(QStringLiteral("shown"), false);
    looked.replace(0, first);
    const auto ownLook = lineLookOf(looked, pick, QStringLiteral("edge"));
    CHECK(ownLook && ownLook->color == QStringLiteral("blue") && !ownLook->shown &&
          ownLook->pattern == QStringLiteral("phantom"));
    const auto plainLook = lineLookOf(lines, pick, QStringLiteral("component"));
    CHECK(plainLook && plainLook->color == QStringLiteral("auto") && plainLook->shown);
    CHECK(lineStylesText(looked) ==
          QStringLiteral("edge E{a|b} of F2.b0 in O1 thick phantom blue hidden; occurrence O1 thin chain"));
    // Hide Edge and Show Edge… (mitcad#6952): only whether the edges are
    // drawn, an edge given twice once; the hidden ones by name.
    const QJsonObject hideEdges = edgesShown(QStringLiteral("D1"), 2, {pick, second, pick}, false);
    CHECK(hideEdges.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_line") &&
          hideEdges.value(QStringLiteral("shown")).isBool() && !hideEdges.value(QStringLiteral("shown")).toBool(true));
    CHECK(hideEdges.value(QStringLiteral("edges")).toArray() == (QJsonArray{pick, second}) &&
          !hideEdges.contains(QStringLiteral("width")) && !hideEdges.contains(QStringLiteral("color")));
    CHECK(edgesShown(QStringLiteral("D1"), 2, {pick}, true).value(QStringLiteral("shown")).toBool());
    CHECK(edgesShown(QStringLiteral("D1"), 2, {QJsonObject()}, false).isEmpty());
    QJsonObject hiddenLine = pick;
    hiddenLine.insert(QStringLiteral("kind"), QStringLiteral("line"));
    hiddenLine.insert(QStringLiteral("size"), QStringLiteral("40"));
    hiddenLine.insert(QStringLiteral("name"), QStringLiteral("Body1"));
    hiddenLine.insert(QStringLiteral("occurrence_name"), QStringLiteral("Bracket:1"));
    QJsonObject hiddenCurve = second;
    hiddenCurve.insert(QStringLiteral("kind"), QStringLiteral("curve"));
    hiddenCurve.insert(QStringLiteral("size"), QJsonValue());
    hiddenCurve.insert(QStringLiteral("name"), QStringLiteral("Body2"));
    hiddenCurve.insert(QStringLiteral("occurrence_name"), QJsonValue());
    const auto hiddenOnes =
        hiddenEdges(QJsonObject{{QStringLiteral("hidden_edges"), QJsonArray{hiddenLine, hiddenCurve}}});
    CHECK(hiddenOnes.size() == 2);
    CHECK(hiddenOnes.value(0).first == QStringLiteral("Line 40, Body1 (Bracket:1)") &&
          hiddenOnes.value(0).second == pick);
    CHECK(hiddenOnes.value(1).first == QStringLiteral("Curve, Body2") && hiddenOnes.value(1).second == second);
    CHECK(hiddenEdges(QJsonObject()).isEmpty());
    // Hide on an automatic centre mark (mitcad#5933).
    const QJsonObject hide = centerMarkHide(
        QStringLiteral("D1"), 2,
        QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")}, {QStringLiteral("face"), QStringLiteral("F2:side(c1)")}});
    CHECK(hide.value(QStringLiteral("cmd")).toString() == QStringLiteral("hide_drawing_center_mark"));
    CHECK(hide.value(QStringLiteral("face")).toString() == QStringLiteral("F2:side(c1)") &&
          !hide.contains(QStringLiteral("edge")) && !hide.contains(QStringLiteral("occurrence")));
    CHECK(centerMarkHide(QStringLiteral("D1"), 2, QJsonObject()).isEmpty());
    // Hide Body, Hide Component and Show Hidden (mitcad#6258).
    const QJsonObject hiddenPlace{{QStringLiteral("occurrence"), QStringLiteral("O2")}};
    const QJsonObject inOthers =
        placementsEdit(QStringLiteral("D1"), 2, true, QJsonArray{hiddenPlace}, QStringLiteral("others"));
    CHECK(inOthers.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_view") &&
          inOthers.value(QStringLiteral("in_views")).toString() == QStringLiteral("others"));
    CHECK(inOthers.value(QStringLiteral("hide_placements")).toArray() == QJsonArray{hiddenPlace} &&
          !inOthers.contains(QStringLiteral("show_placements")));
    const QJsonObject showOne = placementsEdit(QStringLiteral("D1"), 2, false, QJsonArray{hiddenPlace}, QStringLiteral("this"));
    CHECK(showOne.value(QStringLiteral("show_placements")).toArray() == QJsonArray{hiddenPlace} &&
          !showOne.contains(QStringLiteral("hide_placements")));
    CHECK(placementsEdit(QStringLiteral("D1"), 2, true, QJsonArray(), QStringLiteral("all")).isEmpty());
    const QJsonObject showAll = placementsShowAll(QStringLiteral("D1"), 2);
    CHECK(showAll.value(QStringLiteral("hidden_placements")).isArray() &&
          showAll.value(QStringLiteral("hidden_placements")).toArray().isEmpty());
    // Show Hidden's names: a component's, a body's with its component's, a
    // body's alone; one the design has no more is left out.
    const auto placed = [](const char* body, const char* occurrence) {
      QJsonObject out;
      if (body != nullptr) {
        out.insert(QStringLiteral("body"), QLatin1String(body));
      }
      if (occurrence != nullptr) {
        out.insert(QStringLiteral("occurrence"), QLatin1String(occurrence));
      }
      return out;
    };
    const auto named = [](const QJsonValue& name, const QJsonValue& occurrence, bool gone) {
      return QJsonObject{{QStringLiteral("name"), name}, {QStringLiteral("occurrence_name"), occurrence}, {QStringLiteral("gone"), gone}};
    };
    const auto placements = hiddenPlacements(QJsonObject{
        {QStringLiteral("hidden_placements"),
         QJsonArray{placed(nullptr, "O2"), placed("F2.b0", "O1"), placed("F6.b0", nullptr), placed("F9.b0", nullptr)}},
        {QStringLiteral("hidden_placement_names"),
         QJsonArray{named(QJsonValue(), QStringLiteral("Pin:1"), false),
                    named(QStringLiteral("Body1"), QStringLiteral("Plate:1"), false),
                    named(QStringLiteral("Body3"), QJsonValue(), false), named(QStringLiteral("F9.b0"), QJsonValue(), true)}}});
    CHECK(placements.size() == 3);
    CHECK(placements.value(0).first == QStringLiteral("Pin:1") && placements.value(0).second == placed(nullptr, "O2"));
    CHECK(placements.value(1).first == QStringLiteral("Body1 (Plate:1)") &&
          placements.value(1).second == placed("F2.b0", "O1"));
    CHECK(placements.value(2).first == QStringLiteral("Body3"));
    CHECK(hiddenPlacements(QJsonObject()).isEmpty());
  }
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("width"), QStringLiteral("thick"));
  CHECK(command.value(QStringLiteral("width")).toString() == QStringLiteral("thick"));
  command = annotationEdit(QStringLiteral("D1"), 3, QStringLiteral("pattern"), QStringLiteral("dashed"));
  CHECK(command.value(QStringLiteral("pattern")).toString() == QStringLiteral("dashed"));
  // Sheet templates (mitcad#707 phase 4): the query's built-in ones by id, a
  // library's as its data, then the simple title block.
  const QJsonObject templates{
      {QStringLiteral("templates"),
       QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("iso")},
                              {QStringLiteral("name"), QStringLiteral("ISO")},
                              {QStringLiteral("library"), QStringLiteral("builtin")},
                              {QStringLiteral("size"), QStringLiteral("A3")},
                              {QStringLiteral("projection"), QStringLiteral("first_angle")},
                              {QStringLiteral("choice"), QStringLiteral("iso")}},
                  QJsonObject{{QStringLiteral("id"), QStringLiteral("company-a3")},
                              {QStringLiteral("name"), QStringLiteral("Company A3")},
                              {QStringLiteral("library"), QStringLiteral("project")},
                              {QStringLiteral("choice"), QStringLiteral("project:company-a3")}}}}};
  const QList<TemplateChoice> choices = templateChoices(templates);
  CHECK(choices.size() == 3);
  CHECK(choices.at(0).value == QJsonValue(QStringLiteral("iso")) && choices.at(0).size == QStringLiteral("A3"));
  // Its projection method with it (mitcad#725); a template without one none.
  CHECK(choices.at(0).projection == QStringLiteral("first_angle") && choices.at(1).projection.isEmpty());
  CHECK(choices.at(1).label == QStringLiteral("Company A3 (Project)"));
  CHECK(choices.at(1).value.toObject().value(QStringLiteral("id")).toString() == QStringLiteral("company-a3"));
  CHECK(!choices.at(1).value.toObject().contains(QStringLiteral("choice")));
  CHECK(choices.at(2).choice.isEmpty() && choices.at(2).value == QJsonValue(QString()));
  CHECK(templateIndex(choices, QStringLiteral("project:company-a3")) == 1);
  CHECK(templateIndex(choices, QStringLiteral("din")) == -1);
  CHECK(defaultTemplate(QStringLiteral("ANSI_B")) == QStringLiteral("ansi"));
  CHECK(defaultTemplate(QStringLiteral("A4")) == QStringLiteral("iso"));
  // What Create Drawing opens with (mitcad#1218): ISO while nothing is
  // kept; ANSI on B portrait, third angle, kept and read back, then opened
  // with; a kept template no longer offered falls back to ISO with a note.
  {
    QTemporaryDir directory;
    CHECK(directory.isValid());
    QSettings settings(directory.filePath(QStringLiteral("settings.ini")), QSettings::IniFormat);
    const QJsonObject listed{
        {QStringLiteral("templates"),
         QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("iso")},
                                {QStringLiteral("name"), QStringLiteral("ISO")},
                                {QStringLiteral("library"), QStringLiteral("builtin")},
                                {QStringLiteral("size"), QStringLiteral("A3")},
                                {QStringLiteral("projection"), QStringLiteral("first_angle")},
                                {QStringLiteral("choice"), QStringLiteral("iso")}},
                    QJsonObject{{QStringLiteral("id"), QStringLiteral("ansi")},
                                {QStringLiteral("name"), QStringLiteral("ANSI")},
                                {QStringLiteral("library"), QStringLiteral("builtin")},
                                {QStringLiteral("size"), QStringLiteral("ANSI_B")},
                                {QStringLiteral("projection"), QStringLiteral("third_angle")},
                                {QStringLiteral("choice"), QStringLiteral("ansi")}}}}};
    const QList<TemplateChoice> offered = templateChoices(listed);
    CHECK(!NewDrawingChoice::load(settings).has_value());
    StartingChoice start = startingChoice(offered, NewDrawingChoice::load(settings));
    CHECK(start.source == StartSource::Default && start.choice.choice == QStringLiteral("iso"));
    CHECK(start.choice.size.isEmpty() && start.choice.projection.isEmpty() && start.note.isEmpty());
    CHECK(startSourceName(start.source) == QStringLiteral("the default"));
    NewDrawingChoice kept;
    kept.choice = QStringLiteral("ansi");
    kept.size = QStringLiteral("ANSI_B");
    kept.orientation = QStringLiteral("portrait");
    kept.projection = QStringLiteral("third_angle");
    kept.save(settings);
    const std::optional<NewDrawingChoice> read = NewDrawingChoice::load(settings);
    CHECK(read.has_value());
    if (read) {
      CHECK(read->choice == QStringLiteral("ansi") && read->size == QStringLiteral("ANSI_B"));
      CHECK(read->orientation == QStringLiteral("portrait") && read->projection == QStringLiteral("third_angle"));
    }
    start = startingChoice(offered, read);
    CHECK(start.source == StartSource::Last && start.choice.choice == QStringLiteral("ansi"));
    CHECK(start.choice.size == QStringLiteral("ANSI_B") && start.choice.orientation == QStringLiteral("portrait"));
    CHECK(start.choice.projection == QStringLiteral("third_angle") && start.note.isEmpty());
    CHECK(startSourceName(start.source) == QStringLiteral("the last choice"));
    // The simple title block kept: its empty choice is one too.
    NewDrawingChoice simple;
    simple.size = QStringLiteral("A4");
    simple.save(settings);
    const std::optional<NewDrawingChoice> readSimple = NewDrawingChoice::load(settings);
    CHECK(readSimple.has_value() && readSimple->choice.isEmpty() && readSimple->size == QStringLiteral("A4"));
    CHECK(startingChoice(offered, readSimple).source == StartSource::Last);
    // A project's template kept, Create Drawing in another project: ISO,
    // as the template brings its sheet, and the note for the log.
    NewDrawingChoice elsewhere;
    elsewhere.choice = QStringLiteral("project:company-a3");
    elsewhere.size = QStringLiteral("A2");
    start = startingChoice(offered, elsewhere);
    CHECK(start.source == StartSource::Default && start.choice.choice == QStringLiteral("iso"));
    CHECK(start.choice.size.isEmpty());
    CHECK(start.note ==
          QStringLiteral("Create Drawing: the last template project:company-a3 is not offered; iso instead"));
  }
  // The views' projections an answer lists, one log line each (mitcad#1033).
  QJsonArray notes;
  notes.append(QJsonObject{{QStringLiteral("view"), 1},
                           {QStringLiteral("bodies"), 1},
                           {QStringLiteral("ms"), 2252.66},
                           {QStringLiteral("cached"), false}});
  notes.append(QJsonObject{{QStringLiteral("view"), 2},
                           {QStringLiteral("bodies"), 29},
                           {QStringLiteral("ms"), 0.0},
                           {QStringLiteral("cached"), true}});
  notes.append(QJsonObject{{QStringLiteral("view"), 3},
                           {QStringLiteral("bodies"), 1},
                           {QStringLiteral("ms"), 1640.94},
                           {QStringLiteral("cached"), false},
                           {QStringLiteral("polygonal"), true}});
  const QStringList lines = projectionLines(notes);
  CHECK(lines.size() == 3);
  CHECK(lines.value(0) == QStringLiteral("Drawing projection of view 1: 1 bodies, 2252.7 ms, projected exactly"));
  CHECK(lines.value(1) == QStringLiteral("Drawing projection of view 2: 29 bodies, 0.0 ms, from the cache"));
  CHECK(lines.value(2) ==
        QStringLiteral("Drawing projection of view 3: 1 bodies, 1640.9 ms, projected from a triangulation"));
  CHECK(projectionLines(QJsonArray()).isEmpty());

  // A section's line turned onto 0°, 45°, 90° and their multiples within
  // 4°, its length kept (mitcad#1362).
  {
    const QPointF from(100.0, 50.0);
    const auto samePoint = [](const QPointF& a, const QPointF& b) {
      return std::abs(a.x() - b.x()) < 1e-9 && std::abs(a.y() - b.y()) < 1e-9;
    };
    // 87.1°: straight up, exactly, as long as it was.
    const std::optional<LineAngleSnap> up = snapLineAngle(from, QPointF(101.0, 70.0));
    CHECK(up.has_value());
    if (up) {
      CHECK(up->angle == 90.0);
      CHECK(up->to.x() == 100.0);
      CHECK(std::abs(up->to.y() - (50.0 + std::hypot(1.0, 20.0))) < 1e-9);
    }
    // 46.4°: 45°.
    const std::optional<LineAngleSnap> diagonal = snapLineAngle(from, QPointF(120.0, 71.0));
    CHECK(diagonal.has_value());
    if (diagonal) {
      CHECK(diagonal->angle == 45.0);
      const double r = std::hypot(20.0, 21.0) / std::sqrt(2.0);
      CHECK(samePoint(diagonal->to, QPointF(100.0 + r, 50.0 + r)));
    }
    // Leftwards and downwards: 180° and 270°, not -90°; -0.5° is 0°.
    const std::optional<LineAngleSnap> left = snapLineAngle(from, QPointF(70.0, 51.0));
    CHECK(left.has_value() && left->angle == 180.0 && left->to.y() == 50.0);
    const std::optional<LineAngleSnap> down = snapLineAngle(from, QPointF(99.0, 20.0));
    CHECK(down.has_value() && down->angle == 270.0 && down->to.x() == 100.0);
    const std::optional<LineAngleSnap> right = snapLineAngle(from, QPointF(140.0, 49.65));
    CHECK(right.has_value() && right->angle == 0.0 && !std::signbit(right->angle) && right->to.y() == 50.0);
    // 4.4° and 30° off every multiple: as clicked.
    CHECK(!snapLineAngle(from, QPointF(126.0, 52.0)));
    CHECK(!snapLineAngle(from, QPointF(100.0 + 20.0 * std::sqrt(3.0), 70.0)));
    // A tolerance of its own; the same point twice: nothing.
    CHECK(snapLineAngle(from, QPointF(126.0, 52.0), 5.0).has_value());
    CHECK(!snapLineAngle(from, from));
  }
  {
    // A view's warnings, one per body gone (GitHub mitcad/Mitcad#694: 141
    // of them in a view of a large design): each text once, in the order
    // it first came, with how many times; none, nothing.
    QStringList warnings;
    for (int i = 0; i < 141; ++i) {
      warnings << QStringLiteral("a body is gone");
      if (i == 70) {
        warnings << QStringLiteral("an occurrence is gone") << QStringLiteral("an occurrence is gone");
      }
    }
    warnings.prepend(QStringLiteral("an occurrence is gone"));
    const QVector<RepeatedText> grouped = repeatedTexts(warnings);
    CHECK(grouped.size() == 2);
    if (grouped.size() == 2) {
      CHECK(grouped.at(0).text == QStringLiteral("an occurrence is gone") && grouped.at(0).count == 3);
      CHECK(grouped.at(1).text == QStringLiteral("a body is gone") && grouped.at(1).count == 141);
    }
    const QVector<RepeatedText> once = repeatedTexts({QStringLiteral("b"), QStringLiteral("a")});
    CHECK(once.size() == 2 && once.at(0).text == QStringLiteral("b") && once.at(0).count == 1 &&
          once.at(1).text == QStringLiteral("a") && once.at(1).count == 1);
    CHECK(repeatedTexts({}).isEmpty());
  }
  // Edit Hatching (mitcad#3135): the body found or its component, each
  // automatic field sent as null, a reset without fields; the sheet's
  // choice the dialog starts from.
  {
    const QJsonObject found{
        {QStringLiteral("body"), QStringLiteral("F6.b0")},
        {QStringLiteral("occurrence"), QStringLiteral("O2")},
        {QStringLiteral("body_choice"),
         QJsonObject{{QStringLiteral("angle"), 135}, {QStringLiteral("sectioned"), false}}},
        {QStringLiteral("component_choice"), QJsonValue(QJsonValue::Null)}};
    QJsonObject edit = hatchEdit(QStringLiteral("D1"), 2, found, QStringLiteral("body"), QStringLiteral("135"), 0.0,
                                 QStringLiteral("no"));
    CHECK(edit.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_hatch"));
    CHECK(edit.value(QStringLiteral("body")).toString() == QStringLiteral("F6.b0") &&
          edit.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O2"));
    CHECK(edit.value(QStringLiteral("angle")).toInt() == 135);
    CHECK(edit.value(QStringLiteral("spacing")).isNull() && edit.contains(QStringLiteral("spacing")));
    CHECK(edit.value(QStringLiteral("sectioned")).isBool() && !edit.value(QStringLiteral("sectioned")).toBool());
    edit = hatchEdit(QStringLiteral("D1"), 2, found, QStringLiteral("component"), QStringLiteral("auto"), 4.0,
                     QStringLiteral("yes"));
    CHECK(!edit.contains(QStringLiteral("body")) && edit.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O2"));
    CHECK(edit.value(QStringLiteral("angle")).isNull() && edit.value(QStringLiteral("spacing")).toDouble() == 4.0);
    CHECK(edit.value(QStringLiteral("sectioned")).toBool());
    edit = hatchEdit(QStringLiteral("D1"), 2, found, QStringLiteral("body"), QString(), 0.0, QString(), true);
    CHECK(edit.value(QStringLiteral("reset")).toBool() && !edit.contains(QStringLiteral("angle")));
    QJsonObject alone = found;
    alone.remove(QStringLiteral("occurrence"));
    CHECK(hatchEdit(QStringLiteral("D1"), 2, alone, QStringLiteral("component"), QStringLiteral("45"), 0.0,
                    QStringLiteral("auto"))
              .isEmpty());
    const HatchChoiceText own = hatchChoiceOf(found, QStringLiteral("body"));
    CHECK(own.chosen && own.angle == QStringLiteral("135") && own.spacing == 0.0 &&
          own.sectioned == QStringLiteral("no"));
    const HatchChoiceText unchosen = hatchChoiceOf(found, QStringLiteral("component"));
    CHECK(!unchosen.chosen && unchosen.angle == QStringLiteral("auto") &&
          unchosen.sectioned == QStringLiteral("auto"));
  }
  // Hidden and tangent edges per body (mitcad#5158): a Shows row's boxes
  // from the view's choices (the body's own, then its occurrences' from
  // the deepest, else the view's switches), the command a click or Use
  // View Style sends, and when Use View Style has something to clear.
  {
    const QJsonArray edgeChoices{
        QJsonObject{{QStringLiteral("body"), QStringLiteral("F2.b0")},
                    {QStringLiteral("occurrence"), QStringLiteral("O1/O4")},
                    {QStringLiteral("hidden"), true}},
        QJsonObject{{QStringLiteral("occurrence"), QStringLiteral("O1")},
                    {QStringLiteral("hidden"), false},
                    {QStringLiteral("tangent"), true}},
        QJsonObject{{QStringLiteral("occurrence"), QStringLiteral("O1/O4")}, {QStringLiteral("tangent"), false}}};
    // The body's own Hidden, the deeper occurrence's Tangent.
    BodyEdgesShown shown = bodyEdgesOf(edgeChoices, false, false, QStringLiteral("F2.b0"), QStringLiteral("O1/O4"));
    CHECK(shown.hidden && shown.ownHidden && !shown.tangent && shown.ownTangent);
    // Another body in O1/O4: O1's Hidden, O1/O4's Tangent.
    shown = bodyEdgesOf(edgeChoices, true, true, QStringLiteral("F3.b0"), QStringLiteral("O1/O4"));
    CHECK(!shown.hidden && shown.ownHidden && !shown.tangent && shown.ownTangent);
    // A body of O1 itself: O1's both.
    shown = bodyEdgesOf(edgeChoices, true, false, QStringLiteral("F3.b0"), QStringLiteral("O1"));
    CHECK(!shown.hidden && shown.tangent && shown.ownHidden && shown.ownTangent);
    // Elsewhere (O10 is not within O1): the view's.
    shown = bodyEdgesOf(edgeChoices, true, false, QStringLiteral("F2.b0"), QStringLiteral("O10"));
    CHECK(shown.hidden && !shown.tangent && !shown.ownHidden && !shown.ownTangent);
    shown = bodyEdgesOf(QJsonArray(), false, true, QStringLiteral("F2.b0"), QString());
    CHECK(!shown.hidden && shown.tangent && !shown.ownHidden && !shown.ownTangent);

    QJsonObject edit = bodyEdgesEdit(QStringLiteral("D1"), 1, QStringLiteral("F2.b0"), QStringLiteral("O1/O4"),
                                     QStringLiteral("hidden"), true);
    CHECK(edit.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_body_edges"));
    CHECK(edit.value(QStringLiteral("view")).toInt() == 1 &&
          edit.value(QStringLiteral("body")).toString() == QStringLiteral("F2.b0") &&
          edit.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1/O4"));
    CHECK(edit.value(QStringLiteral("hidden")).toBool() && !edit.contains(QStringLiteral("tangent")));
    edit = bodyEdgesEdit(QStringLiteral("D1"), 1, QString(), QStringLiteral("O1"), QStringLiteral("tangent"), false);
    CHECK(!edit.contains(QStringLiteral("body")) && edit.value(QStringLiteral("tangent")).isBool() &&
          !edit.value(QStringLiteral("tangent")).toBool());
    edit = bodyEdgesEdit(QStringLiteral("D1"), 1, QStringLiteral("F2.b0"), QString(), QString(), false, true);
    CHECK(edit.value(QStringLiteral("reset")).toBool() && !edit.contains(QStringLiteral("occurrence")) &&
          !edit.contains(QStringLiteral("hidden")) && !edit.contains(QStringLiteral("tangent")));
    CHECK(bodyEdgesEdit(QStringLiteral("D1"), 1, QString(), QString(), QStringLiteral("hidden"), true).isEmpty());
    CHECK(bodyEdgesEdit(QStringLiteral("D1"), 1, QStringLiteral("F2.b0"), QString(), QStringLiteral("x"), true)
              .isEmpty());

    CHECK(bodyEdgesChosen(edgeChoices, QStringLiteral("F2.b0"), QStringLiteral("O1/O4")));
    CHECK(!bodyEdgesChosen(edgeChoices, QStringLiteral("F3.b0"), QStringLiteral("O1/O4")));
    CHECK(bodyEdgesChosen(edgeChoices, QString(), QStringLiteral("O1")));
    CHECK(bodyEdgesChosen(edgeChoices, QString(), QStringLiteral("O1/O4")));
    CHECK(!bodyEdgesChosen(edgeChoices, QString(), QStringLiteral("O2")));
  }
  // Convert to Base View and Convert to Projected View… (mitcad#6966).
  CHECK(viewConversion(QStringLiteral("projected"), true) == QStringLiteral("base"));
  CHECK(viewConversion(QStringLiteral("base"), true) == QStringLiteral("projected"));
  CHECK(viewConversion(QStringLiteral("base"), false).isEmpty());
  for (const char* other : {"section", "detail", "auxiliary", "linked"}) {
    CHECK(viewConversion(QString::fromLatin1(other), true).isEmpty());
  }
  return failures;
}
MITCAD_UNIT_TEST(drawingToolsTests);
