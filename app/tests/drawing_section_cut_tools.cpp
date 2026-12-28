// SPDX-License-Identifier: MIT
// Section View's Cut (mitcad#3954): Straight by default; an Offset
// Section's or an Angled Section's corners clicked on a view go to the
// model as the section's path of that kind, the last click where the view
// goes; a straight line's two ends as before. Section Depth (mitcad#6983):
// empty by default and then not sent, a section view's only; edited, and
// removed by an emptied field.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"

#include <cstdio>
#include <utility>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_section_cut_tools.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

mitcad::drawings::ToolPicks clicksOn(int view, QVector<QPointF> points) {
  mitcad::drawings::ToolPicks out;
  out.view = view;
  out.points = std::move(points);
  return out;
}

} // namespace

int drawingSectionCutToolsTests() {
  using namespace mitcad::drawings;
  const DrawingToolDef* section = drawingTool(QStringLiteral("drawing.section_view"));
  CHECK(section != nullptr);
  if (section == nullptr) {
    return failures;
  }
  // Cut: Straight until chosen, with Offset Section and Angled Section.
  bool cut = false;
  for (const ToolOption& option : section->options) {
    if (option.id == QStringLiteral("cut")) {
      cut = option.kind == ToolOption::Kind::Choice && option.defaultValue == QStringLiteral("straight") &&
            option.label == QStringLiteral("Cut") && option.choices.size() == 3 &&
            option.choices.at(1).second == QStringLiteral("Offset Section") &&
            option.choices.at(2).second == QStringLiteral("Angled Section");
    }
  }
  CHECK(cut);

  // An offset section: four corners, then where the view goes.
  const QVector<QPointF> offset{QPointF(80, 110), QPointF(95, 110), QPointF(95, 120), QPointF(120, 120),
                                QPointF(100, 60)};
  QJsonObject command = section->command(QStringLiteral("D1"), 0, clicksOn(1, offset),
                                         {{QStringLiteral("cut"), QStringLiteral("offset")}});
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_view"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("section"));
  CHECK(command.value(QStringLiteral("parent")).toInt() == 1);
  CHECK(command.value(QStringLiteral("cut")).toString() == QStringLiteral("offset"));
  const QJsonArray path = command.value(QStringLiteral("path")).toArray();
  CHECK(path.size() == 4);
  CHECK(path.at(2).toArray() == QJsonArray({95.0, 120.0}));
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({100.0, 60.0}));
  CHECK(!command.contains(QStringLiteral("line")));

  // An angled section: start, bends and end, then where the view goes.
  command = section->command(QStringLiteral("D1"), 0,
                             clicksOn(1, {QPointF(80, 110), QPointF(100, 110), QPointF(115, 125), QPointF(100, 60)}),
                             {{QStringLiteral("cut"), QStringLiteral("angled")}});
  CHECK(command.value(QStringLiteral("cut")).toString() == QStringLiteral("angled"));
  CHECK(command.value(QStringLiteral("path")).toArray().size() == 3);
  command = section->command(QStringLiteral("D1"), 0,
                             clicksOn(1, {QPointF(80, 110), QPointF(100, 110), QPointF(115, 125), QPointF(140, 125),
                                          QPointF(155, 110), QPointF(100, 60)}),
                             {{QStringLiteral("cut"), QStringLiteral("angled")}});
  CHECK(command.value(QStringLiteral("cut")).toString() == QStringLiteral("angled"));
  CHECK(command.value(QStringLiteral("path")).toArray().size() == 5);
  CHECK(command.value(QStringLiteral("path")).toArray().at(4).toArray() == QJsonArray({155.0, 110.0}));
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({100.0, 60.0}));
  // Too few clicks for a path: nothing yet.
  CHECK(section
            ->command(QStringLiteral("D1"), 0, clicksOn(1, {QPointF(80, 110), QPointF(100, 110), QPointF(100, 60)}),
                      {{QStringLiteral("cut"), QStringLiteral("angled")}})
            .isEmpty());

  // Straight, as before: the line's two ends and the view's place.
  command = section->command(QStringLiteral("D1"), 0,
                             clicksOn(1, {QPointF(85, 105), QPointF(85, 135), QPointF(150, 120)}), {});
  CHECK(command.value(QStringLiteral("line")).toArray().size() == 2);
  CHECK(!command.contains(QStringLiteral("path")) && !command.contains(QStringLiteral("cut")));
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({150.0, 120.0}));

  // Section Depth: a field, empty until filled in, and nothing sent then.
  bool depth = false;
  for (const ToolOption& option : section->options) {
    if (option.id == QStringLiteral("depth")) {
      depth = option.kind == ToolOption::Kind::Text && option.defaultValue.isEmpty() &&
              option.label == QStringLiteral("Section Depth (mm)");
    }
  }
  CHECK(depth);
  CHECK(!command.contains(QStringLiteral("depth")));
  const ToolPicks straight = clicksOn(1, {QPointF(85, 105), QPointF(85, 135), QPointF(150, 120)});
  const auto withDepth = [section, &straight](const QString& text, QHash<QString, QString> options = {}) {
    options.insert(QStringLiteral("depth"), text);
    return section->command(QStringLiteral("D1"), 0, straight, options);
  };
  CHECK(withDepth(QStringLiteral("20")).value(QStringLiteral("depth")).toDouble() == 20.0);
  CHECK(withDepth(QStringLiteral(" 12,5 ")).value(QStringLiteral("depth")).toDouble() == 12.5);
  CHECK(!withDepth(QStringLiteral("  ")).contains(QStringLiteral("depth")));
  // What is no number goes as 0, which the model turns down in words.
  const QJsonObject noNumber = withDepth(QStringLiteral("deep"));
  CHECK(noNumber.contains(QStringLiteral("depth")) && noNumber.value(QStringLiteral("depth")).toDouble() == 0.0);
  // With each cut, and with none of a cross-section, removed or revolved.
  CHECK(section
            ->command(QStringLiteral("D1"), 0, clicksOn(1, offset),
                      {{QStringLiteral("cut"), QStringLiteral("offset")}, {QStringLiteral("depth"), QStringLiteral("20")}})
            .value(QStringLiteral("depth"))
            .toDouble() == 20.0);
  CHECK(!withDepth(QStringLiteral("20"), {{QStringLiteral("section_type"), QStringLiteral("cross_section")}})
             .contains(QStringLiteral("depth")));
  CHECK(!withDepth(QStringLiteral("20"), {{QStringLiteral("placement"), QStringLiteral("revolved")}})
             .contains(QStringLiteral("depth")));

  // A placed section view's field.
  const auto edited = [](const QString& text) {
    return viewEdit(QStringLiteral("D1"), 2, QStringLiteral("depth"), text, QJsonObject());
  };
  CHECK(edited(QStringLiteral("20")).value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_view"));
  CHECK(edited(QStringLiteral("20")).value(QStringLiteral("view")).toInt() == 2);
  CHECK(edited(QStringLiteral("20")).value(QStringLiteral("depth")).toDouble() == 20.0);
  CHECK(edited(QString()).value(QStringLiteral("depth")).isNull());
  CHECK(edited(QStringLiteral("0")).isEmpty() && edited(QStringLiteral("-4")).isEmpty() &&
        edited(QStringLiteral("deep")).isEmpty());
  return failures;
}

MITCAD_UNIT_TEST(drawingSectionCutToolsTests);
