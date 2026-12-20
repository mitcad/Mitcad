// SPDX-License-Identifier: MIT
// Bold, Italic and Underline and Custom Table (mitcad#5430) in the app's
// own parts, plain Qt Core: a style as the model takes it (null when
// Normal) and its log words; the Text and Note tools' options put it in
// their commands only when it is not Normal; Custom Table places a table
// by one click on the sheet and its edits are `custom_table_edit`; a title
// block field's label and value styles kept in the block and left out when
// Normal.
#include "UnitTests.hpp"
#include "drawings/DrawingTools.hpp"
#include "drawings/TitleBlockEditor.hpp"

#include <cstdio>
#include <optional>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointF>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "drawing_text_style.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// A sheet with an empty 100 x 20 block holding one field, as the query
// gives it.
QJsonObject blockSheet() {
  const QJsonObject layout{
      {QStringLiteral("width"), 100.0},
      {QStringLiteral("height"), 20.0},
      {QStringLiteral("lines"), QJsonArray()},
      {QStringLiteral("fields"),
       QJsonArray{QJsonObject{{QStringLiteral("label"), QStringLiteral("TITLE")},
                              {QStringLiteral("text"), QStringLiteral("{title}")},
                              {QStringLiteral("at"), QJsonArray{0.0, 0.0}},
                              {QStringLiteral("size"), QJsonArray{100.0, 20.0}}}}}};
  return {{QStringLiteral("title_block_layout"), layout},
          {QStringLiteral("frame"), QJsonArray{QJsonArray{20.0, 10.0}, QJsonArray{410.0, 287.0}}},
          {QStringLiteral("title_box"), QJsonArray{QJsonArray{310.0, 10.0}, QJsonArray{410.0, 30.0}}}};
}

QJsonObject firstField(const QJsonObject& block) {
  return block.value(QStringLiteral("fields")).toArray().first().toObject();
}

} // namespace

int drawingTextStyleTests() {
  using namespace mitcad::drawings;

  // The style's form: null when Normal, the faces that are on otherwise.
  CHECK(textStyleValue(false, false, false).isNull());
  CHECK(textStyleValue(true, false, true).toObject() ==
        QJsonObject({{QStringLiteral("bold"), true}, {QStringLiteral("underline"), true}}));
  CHECK(textStyleWords(QJsonObject()) == QStringLiteral("normal"));
  CHECK(textStyleWords(textStyleValue(true, true, true).toObject()) == QStringLiteral("bold italic underline"));

  // The Text and Note tools: their options give the style, left out when
  // Normal.
  const DrawingToolDef* text = drawingTool(QStringLiteral("drawing.text"));
  const DrawingToolDef* note = drawingTool(QStringLiteral("drawing.note"));
  const DrawingToolDef* table = drawingTool(QStringLiteral("drawing.custom_table"));
  CHECK(text && note && table);
  if (!(text && note && table)) {
    return failures;
  }
  ToolPicks place;
  place.points = {QPointF(250.0, 250.0)};
  QHash<QString, QString> options{{QStringLiteral("text"), QStringLiteral("NOTES")}};
  QJsonObject command = text->command(QStringLiteral("D1"), 0, place, options);
  CHECK(command.value(QStringLiteral("text")).toString() == QStringLiteral("NOTES"));
  CHECK(!command.contains(QStringLiteral("style")));
  options.insert(QStringLiteral("bold"), QStringLiteral("true"));
  options.insert(QStringLiteral("underline"), QStringLiteral("true"));
  command = text->command(QStringLiteral("D1"), 0, place, options);
  CHECK(command.value(QStringLiteral("style")).toObject() ==
        QJsonObject({{QStringLiteral("bold"), true}, {QStringLiteral("underline"), true}}));
  CHECK(toolTextStyle(QStringLiteral("drawing.note"), {{QStringLiteral("italic"), QStringLiteral("true")}})
            .toObject() == QJsonObject({{QStringLiteral("italic"), true}}));
  CHECK(toolTextStyle(QStringLiteral("drawing.note"), {}).isNull());

  // Custom Table: last in the Tables group, one click on the sheet, its
  // upper left corner there.
  CHECK(toolGroup(*table) == 5 && table->pick == SheetPick::Point && !table->place);
  CHECK(table->command(QStringLiteral("D1"), 0, ToolPicks(), {}).isEmpty());
  command = table->command(QStringLiteral("D1"), 2, place, {});
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("add_drawing_annotation"));
  CHECK(command.value(QStringLiteral("type")).toString() == QStringLiteral("custom_table"));
  CHECK(command.value(QStringLiteral("sheet")).toInt() == 2);
  CHECK(command.value(QStringLiteral("at")).toArray() == QJsonArray({250.0, 250.0}));
  CHECK(annotationName(QStringLiteral("custom_table")) == QStringLiteral("Custom Table"));
  const QJsonObject edit{{QStringLiteral("insert_row"), 1}};
  command = customTableEdit(QStringLiteral("D1"), 4, edit);
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("edit_drawing_annotation"));
  CHECK(command.value(QStringLiteral("annotation")).toInt() == 4);
  CHECK(command.value(QStringLiteral("custom_table_edit")).toObject() == edit);

  // A title block field's label and value styles: kept in the block, left
  // out when Normal; setting the same style again changes nothing.
  CHECK(fieldStyleJson(FieldStyle()).isEmpty());
  FieldStyle bold;
  bold.bold = true;
  CHECK(fieldStyleOf(fieldStyleJson(bold)) == bold);
  std::optional<TitleBlockEditor> made = TitleBlockEditor::fromSheet(blockSheet());
  CHECK(made.has_value());
  if (!made) {
    return failures;
  }
  TitleBlockEditor& editor = *made;
  CHECK(!firstField(editor.toJson()).contains(QStringLiteral("style")));
  CHECK(!firstField(editor.toJson()).contains(QStringLiteral("label_style")));
  // The field selected by a click in it.
  editor.press(QPointF(360.0, 20.0), 1.0);
  CHECK(editor.selectedKind() == TitleBlockEditor::Kind::Field);
  FieldStyle italicUnderline;
  italicUnderline.italic = true;
  italicUnderline.underline = true;
  CHECK(editor.setFieldStyle(false, bold) && !editor.setFieldStyle(false, bold));
  CHECK(editor.setFieldStyle(true, italicUnderline));
  const QJsonObject field = firstField(editor.toJson());
  CHECK(field.value(QStringLiteral("style")).toObject() == QJsonObject({{QStringLiteral("bold"), true}}));
  CHECK(field.value(QStringLiteral("label_style")).toObject() ==
        QJsonObject({{QStringLiteral("italic"), true}, {QStringLiteral("underline"), true}}));
  CHECK(editor.setFieldStyle(false, FieldStyle()));
  CHECK(!firstField(editor.toJson()).contains(QStringLiteral("style")));
  return failures;
}

MITCAD_UNIT_TEST(drawingTextStyleTests);
