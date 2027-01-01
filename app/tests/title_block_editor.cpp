// SPDX-License-Identifier: MIT
// The title block editor (mitcad#1625): a block read from the `drawing`
// query's sheet, lines and fields drawn on its grid, an image placed,
// moves kept inside the block, deletes, the selected field's label, text
// and height, and the block given back as `edit_drawing_title_block` takes
// it; the sheet sizes' text forms of the dialogs; the frame and title
// block options and the templates without a block (mitcad#2325); resizes,
// numbers, Grid Off, snapping to items, Align, Label Height and the
// template's own properties (mitcad#4505); the Grid's choices, their sizes
// with a no-break space, read back with either space (mitcad#6067).
#include "UnitTests.hpp"
#include "drawings/DrawingTemplates.hpp"
#include "drawings/PaperUnits.hpp"
#include "drawings/TitleBlockEditor.hpp"

#include <cmath>
#include <cstdio>
#include <optional>

#include <QChar>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QPair>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "title_block_editor.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// An A3 sheet's frame (20, 10)–(410, 287) and a 180 x 36 block with one
// line, one field and a projection symbol, as the query gives them.
QJsonObject sheet() {
  // A list of one line, appended: MSVC takes QJsonArray{QJsonArray{...}}
  // for a copy of the inner array (one element in braces), not a list
  // holding it.
  QJsonArray lines;
  lines.append(QJsonArray{0.0, 18.0, 180.0, 18.0});
  const QJsonObject layout{
      {QStringLiteral("width"), 180.0},
      {QStringLiteral("height"), 36.0},
      {QStringLiteral("lines"), lines},
      {QStringLiteral("fields"),
       QJsonArray{QJsonObject{{QStringLiteral("label"), QStringLiteral("TITLE")},
                              {QStringLiteral("text"), QStringLiteral("{title}")},
                              {QStringLiteral("at"), QJsonArray{0.0, 18.0}},
                              {QStringLiteral("size"), QJsonArray{180.0, 18.0}}}}},
      {QStringLiteral("projection_symbol"), QJsonArray{150.0, 5.0}}};
  return {{QStringLiteral("title_block_layout"), layout},
          {QStringLiteral("frame"), QJsonArray{QJsonArray{20.0, 10.0}, QJsonArray{410.0, 287.0}}},
          {QStringLiteral("title_box"), QJsonArray{QJsonArray{230.0, 10.0}, QJsonArray{410.0, 46.0}}}};
}

} // namespace

int titleBlockEditorTests() {
  using namespace mitcad::drawings;
  CHECK(!TitleBlockEditor::fromSheet(QJsonObject()).has_value());
  std::optional<TitleBlockEditor> made = TitleBlockEditor::fromSheet(sheet());
  CHECK(made.has_value());
  if (!made) {
    return failures;
  }
  TitleBlockEditor& editor = *made;
  // In the frame's lower right corner; points to its own millimetres.
  CHECK(editor.origin() == QPointF(230.0, 10.0));
  CHECK(editor.summary() == QStringLiteral("1 line, 1 field, 0 images"));
  CHECK(!editor.changed());
  // On the grid and inside the block.
  CHECK(editor.snapped(QPointF(240.4, 20.6)) == QPointF(10.0, 11.0));
  editor.setGrid(5.0);
  CHECK(editor.snapped(QPointF(242.4, 20.6)) == QPointF(10.0, 10.0));
  CHECK(editor.snapped(QPointF(100.0, 500.0)) == QPointF(0.0, 36.0));
  editor.setGrid(1.0);

  // A line of two clicks: its first click waits, its second makes it.
  editor.setTool(TitleBlockEditor::Tool::Line);
  CHECK(editor.press(QPointF(230.0, 40.0), 1.0).startsWith(QStringLiteral("first point")));
  CHECK(editor.firstPoint().has_value());
  CHECK(editor.press(QPointF(280.0, 40.0), 1.0) == QStringLiteral("line added: 0,30 50,30"));
  CHECK(editor.lines().size() == 2 && editor.selectedKind() == TitleBlockEditor::Kind::Line);
  CHECK(editor.tool() == TitleBlockEditor::Tool::Line);
  // Esc: the tool back to Select, then the selection goes.
  CHECK(editor.escape() && editor.tool() == TitleBlockEditor::Tool::Select);
  CHECK(editor.escape() && editor.selectedKind() == TitleBlockEditor::Kind::None);
  CHECK(!editor.escape());

  // A field of two corners, selected with Select on after it; its label,
  // text and height.
  editor.setTool(TitleBlockEditor::Tool::Field);
  editor.press(QPointF(230.0, 40.0), 1.0);
  CHECK(editor.press(QPointF(280.0, 46.0), 1.0) == QStringLiteral("field added: 0,30 50x6"));
  CHECK(editor.tool() == TitleBlockEditor::Tool::Select);
  CHECK(editor.selectedKind() == TitleBlockEditor::Kind::Field && editor.selectedIndex() == 1);
  CHECK(editor.setFieldLabel(QStringLiteral("STOCK")) && editor.setFieldText(QStringLiteral("{material}")));
  CHECK(editor.setFieldHeight(2.5) && !editor.setFieldHeight(2.5));

  // An image needs its file first; its two corners then place it.
  editor.setTool(TitleBlockEditor::Tool::Image);
  CHECK(editor.press(QPointF(232.0, 12.0), 1.0) == QStringLiteral("no image chosen"));
  editor.setPendingImage(QStringLiteral("iVBORw0KGgo="), QStringLiteral("png"));
  CHECK(editor.tool() == TitleBlockEditor::Tool::Image && editor.hasPendingImage());
  editor.press(QPointF(232.0, 12.0), 1.0);
  CHECK(editor.press(QPointF(262.0, 22.0), 1.0) == QStringLiteral("image added: png 2,2 30x10"));
  CHECK(!editor.hasPendingImage() && editor.images().size() == 1);

  // Select picks the line before the cell it crosses, the smallest cell,
  // the image over the cells.
  editor.setTool(TitleBlockEditor::Tool::Select);
  CHECK(editor.press(QPointF(300.0, 28.2), 0.5) == QStringLiteral("line 1 selected"));
  editor.release(QPointF(300.0, 28.2));
  CHECK(editor.press(QPointF(240.0, 43.0), 0.5) == QStringLiteral("field 2 selected"));
  editor.release(QPointF(240.0, 43.0));
  CHECK(editor.press(QPointF(240.0, 15.0), 0.5) == QStringLiteral("image 1 selected"));
  // A drag moves it by whole grid steps, kept inside the block.
  editor.moveTo(QPointF(200.0, 15.0));
  CHECK(editor.release(QPointF(200.0, 15.0)) == QStringLiteral("image 1 moved: 0,2"));
  CHECK(editor.images().at(0).box.topLeft() == QPointF(0.0, 2.0));
  // The field moved up 3 mm: no further than the block's top.
  editor.press(QPointF(240.0, 43.0), 0.5);
  editor.moveTo(QPointF(240.0, 46.0));
  editor.release(QPointF(240.0, 46.0));
  CHECK(editor.fields().at(1).cell.topLeft() == QPointF(0.0, 30.0));

  // Delete the line drawn first.
  editor.press(QPointF(300.0, 28.0), 0.5);
  editor.release(QPointF(300.0, 28.0));
  CHECK(editor.deleteSelected() == QStringLiteral("line 1"));
  CHECK(editor.deleteSelected().isEmpty());
  CHECK(editor.summary() == QStringLiteral("1 line, 2 fields, 1 image"));
  CHECK(editor.changed());

  // The block given back: its size, lines, fields and images, and the
  // projection symbol it had.
  editor.setSize(200.0, 40.0);
  CHECK(editor.origin() == QPointF(210.0, 10.0));
  const QJsonObject block = editor.toJson();
  CHECK(block.value(QStringLiteral("width")).toDouble() == 200.0);
  CHECK(block.value(QStringLiteral("lines")).toArray().size() == 1);
  const QJsonObject field = block.value(QStringLiteral("fields")).toArray().at(1).toObject();
  CHECK(field.value(QStringLiteral("label")).toString() == QStringLiteral("STOCK"));
  CHECK(field.value(QStringLiteral("text")).toString() == QStringLiteral("{material}"));
  CHECK(field.value(QStringLiteral("height")).toDouble() == 2.5);
  CHECK(field.value(QStringLiteral("at")).toArray() == (QJsonArray{0.0, 30.0}));
  CHECK(field.value(QStringLiteral("size")).toArray() == (QJsonArray{50.0, 6.0}));
  const QJsonObject image = block.value(QStringLiteral("images")).toArray().at(0).toObject();
  CHECK(image.value(QStringLiteral("data")).toString() == QStringLiteral("iVBORw0KGgo="));
  CHECK(image.value(QStringLiteral("size")).toArray() == (QJsonArray{30.0, 10.0}));
  CHECK(block.value(QStringLiteral("projection_symbol")).toArray() == (QJsonArray{150.0, 5.0}));

  // The images' kinds by their bytes.
  CHECK(titleBlockImageFormat(QByteArray("\x89PNG\r\n\x1a\nxx", 10)) == QStringLiteral("png"));
  CHECK(titleBlockImageFormat(QByteArray("\xff\xd8\xff\xe0", 4)) == QStringLiteral("jpeg"));
  CHECK(titleBlockImageFormat("<?xml version=\"1.0\"?><svg xmlns=\"x\"/>") == QStringLiteral("svg"));
  CHECK(titleBlockImageFormat("plain text").isEmpty());
  CHECK(titleBlockToolName(TitleBlockEditor::Tool::Field) == QStringLiteral("field"));

  // A sheet's size as the dialogs keep it (mitcad#1625).
  CHECK(sheetSizeText(QJsonValue(QStringLiteral("A3"))) == QStringLiteral("A3"));
  const QJsonObject own{{QStringLiteral("width"), 500.0}, {QStringLiteral("height"), 300.0}};
  CHECK(sheetSizeText(own) == QStringLiteral("500x300"));
  CHECK(sheetSizeValue(QStringLiteral("500x300")) == QJsonValue(own));
  CHECK(sheetSizeValue(QStringLiteral("ANSI_B")) == QJsonValue(QStringLiteral("ANSI_B")));
  double w = 0.0;
  double h = 0.0;
  CHECK(customSheetSize(QStringLiteral("250.5x400"), &w, &h) && w == 250.5 && h == 400.0);
  CHECK(!customSheetSize(QStringLiteral("A4"), &w, &h) && !customSheetSize(QStringLiteral("0x10"), &w, &h));
  // A template's size of its own comes to the dialogs as that text.
  const QJsonObject listed{
      {QStringLiteral("templates"),
       QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("company")},
                              {QStringLiteral("name"), QStringLiteral("Company")},
                              {QStringLiteral("library"), QStringLiteral("user")},
                              {QStringLiteral("choice"), QStringLiteral("user:company")},
                              {QStringLiteral("size"), own}}}}};
  CHECK(templateChoices(listed).at(0).size == QStringLiteral("500x300"));

  // Templates without a frame or a title block (mitcad#2325): a choice
  // knows whether it draws a block (the Sheet dialog hides the block's
  // fields for Blank); the simple block draws one.
  const QJsonObject offered{
      {QStringLiteral("templates"),
       QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("iso")},
                              {QStringLiteral("name"), QStringLiteral("ISO")},
                              {QStringLiteral("library"), QStringLiteral("builtin")},
                              {QStringLiteral("choice"), QStringLiteral("iso")}},
                  QJsonObject{{QStringLiteral("id"), QStringLiteral("blank")},
                              {QStringLiteral("name"), QStringLiteral("Blank")},
                              {QStringLiteral("library"), QStringLiteral("builtin")},
                              {QStringLiteral("show_frame"), false},
                              {QStringLiteral("show_title_block"), false},
                              {QStringLiteral("choice"), QStringLiteral("blank")}}}}};
  const QList<TemplateChoice> choices = templateChoices(offered);
  CHECK(choices.size() == 3);
  CHECK(choices.at(0).titleBlock && !choices.at(1).titleBlock && choices.at(2).titleBlock);
  CHECK(choices.at(1).label == QStringLiteral("Blank") && choices.at(1).value == QJsonValue(QStringLiteral("blank")));
  // The editor reads the sheet's template's options (both on for the
  // simple block, which has none) and counts their change as a change.
  std::optional<TitleBlockEditor> plain = TitleBlockEditor::fromSheet(sheet());
  CHECK(plain.has_value() && plain->showFrame() && plain->showTitleBlock() && !plain->changed());
  QJsonObject blankSheet = sheet();
  blankSheet.insert(QStringLiteral("template"), QJsonObject{{QStringLiteral("id"), QStringLiteral("blank")},
                                                           {QStringLiteral("show_frame"), false},
                                                           {QStringLiteral("show_title_block"), false}});
  std::optional<TitleBlockEditor> blank = TitleBlockEditor::fromSheet(blankSheet);
  CHECK(blank.has_value());
  if (blank) {
    CHECK(!blank->showFrame() && !blank->showTitleBlock() && !blank->changed());
    CHECK(!blank->setShowFrame(false) && !blank->changed());
    CHECK(blank->setShowTitleBlock(true) && blank->showTitleBlock() && blank->changed());
    CHECK(blank->setShowFrame(true) && blank->showFrame());
  }
  // Zones (mitcad#6959): off unless the template says so, none without the
  // frame, and back as chosen with it.
  CHECK(plain && !plain->zones() && !plain->setZones(false) && !plain->changed());
  if (plain) {
    CHECK(plain->setZones(true) && plain->zones() && plain->changed());
    CHECK(plain->setShowFrame(false) && !plain->zones() && !plain->setZones(false));
    CHECK(plain->setShowFrame(true) && plain->zones());
  }
  QJsonObject zonedSheet = sheet();
  zonedSheet.insert(QStringLiteral("template"),
                    QJsonObject{{QStringLiteral("id"), QStringLiteral("iso")}, {QStringLiteral("zones"), true}});
  const std::optional<TitleBlockEditor> zoned = TitleBlockEditor::fromSheet(zonedSheet);
  CHECK(zoned.has_value() && zoned->zones() && !zoned->changed());

  // Esc with the button still held during a move (mitcad#4402): the item
  // goes back where the move started, the move ends and the release that
  // follows moves nothing; the next Esc clears the selection.
  std::optional<TitleBlockEditor> held = TitleBlockEditor::fromSheet(sheet());
  CHECK(held.has_value());
  if (held) {
    TitleBlockEditor& e = *held;
    // A line.
    CHECK(e.press(QPointF(300.0, 28.0), 0.5) == QStringLiteral("line 1 selected"));
    e.moveTo(QPointF(300.0, 31.0));
    CHECK(e.moving() && e.lines().at(0) == QLineF(0.0, 21.0, 180.0, 21.0));
    CHECK(e.escape() && !e.moving());
    CHECK(e.lines().at(0) == QLineF(0.0, 18.0, 180.0, 18.0));
    CHECK(e.selectedKind() == TitleBlockEditor::Kind::Line && e.selectedIndex() == 0);
    CHECK(e.release(QPointF(300.0, 31.0)).isEmpty());
    CHECK(e.lines().at(0) == QLineF(0.0, 18.0, 180.0, 18.0));
    CHECK(e.escape() && e.selectedKind() == TitleBlockEditor::Kind::None);
    // A field.
    CHECK(e.press(QPointF(300.0, 40.0), 0.5) == QStringLiteral("field 1 selected"));
    e.moveTo(QPointF(300.0, 37.0));
    CHECK(e.fields().at(0).cell.topLeft() == QPointF(0.0, 15.0));
    CHECK(e.escape() && !e.moving());
    CHECK(e.fields().at(0).cell.topLeft() == QPointF(0.0, 18.0));
    CHECK(e.release(QPointF(300.0, 37.0)).isEmpty());
    CHECK(e.fields().at(0).cell.topLeft() == QPointF(0.0, 18.0));
    CHECK(e.escape() && e.selectedKind() == TitleBlockEditor::Kind::None);
    // The selection cleared during a drag: the move ends, the line back,
    // and the release with nothing selected reads nothing.
    e.press(QPointF(300.0, 28.0), 0.5);
    e.moveTo(QPointF(300.0, 31.0));
    e.select(TitleBlockEditor::Kind::None, -1);
    CHECK(!e.moving() && e.lines().at(0) == QLineF(0.0, 18.0, 180.0, 18.0));
    e.moveTo(QPointF(300.0, 33.0));
    CHECK(e.release(QPointF(300.0, 33.0)).isEmpty());
    CHECK(e.lines().at(0) == QLineF(0.0, 18.0, 180.0, 18.0));
    CHECK(!e.changed());
    // A plain drag and release still moves it.
    e.press(QPointF(300.0, 28.0), 0.5);
    e.moveTo(QPointF(300.0, 31.0));
    CHECK(e.release(QPointF(300.0, 31.0)) == QStringLiteral("line 1 moved: 0,21 180,21"));
    CHECK(e.changed() && !e.moving());
    CHECK(e.escape() && e.selectedKind() == TitleBlockEditor::Kind::None);
    // An image.
    e.setTool(TitleBlockEditor::Tool::Image);
    e.setPendingImage(QStringLiteral("iVBORw0KGgo="), QStringLiteral("png"));
    e.press(QPointF(232.0, 12.0), 1.0);
    CHECK(e.press(QPointF(262.0, 22.0), 1.0) == QStringLiteral("image added: png 2,2 30x10"));
    CHECK(e.escape() && e.selectedKind() == TitleBlockEditor::Kind::None);
    CHECK(e.press(QPointF(240.0, 15.0), 0.5) == QStringLiteral("image 1 selected"));
    e.moveTo(QPointF(250.0, 15.0));
    CHECK(e.images().at(0).box.topLeft() == QPointF(12.0, 2.0));
    CHECK(e.escape() && !e.moving());
    CHECK(e.images().at(0).box.topLeft() == QPointF(2.0, 2.0));
    CHECK(e.release(QPointF(250.0, 15.0)).isEmpty());
    CHECK(e.images().at(0).box.topLeft() == QPointF(2.0, 2.0));
    // Delete during a drag: the release after it moves nothing.
    e.press(QPointF(300.0, 31.0), 0.5);
    e.moveTo(QPointF(300.0, 33.0));
    CHECK(e.deleteSelected() == QStringLiteral("line 1"));
    e.moveTo(QPointF(300.0, 34.0));
    CHECK(e.release(QPointF(300.0, 34.0)).isEmpty());
    CHECK(e.lines().isEmpty() && e.selectedKind() == TitleBlockEditor::Kind::None);
  }

  // mitcad#4505 (GitHub #1540): resizes by the handles, numbers, Grid Off,
  // snapping to an imported block's items off the grid, a field's Align
  // and Label Height, and the template's own properties.
  std::optional<TitleBlockEditor> sized = TitleBlockEditor::fromSheet(sheet());
  CHECK(sized.has_value());
  if (sized) {
    TitleBlockEditor& e = *sized;
    // No handles before a selection; a field's eight once selected.
    CHECK(e.handles().isEmpty());
    CHECK(e.press(QPointF(300.0, 40.0), 0.5) == QStringLiteral("field 1 selected"));
    e.release(QPointF(300.0, 40.0));
    CHECK(e.handles().size() == 8);
    // Its top right corner (180,36) dragged to (150,30): one change, on
    // the grid; Esc during it puts it back.
    CHECK(e.press(QPointF(410.0, 46.0), 0.5) == QStringLiteral("field 1 handle top right"));
    e.moveTo(QPointF(380.2, 39.8));
    CHECK(e.resizing() && e.fields().at(0).cell == QRectF(0.0, 18.0, 150.0, 12.0));
    CHECK(e.escape() && !e.moving() && e.fields().at(0).cell == QRectF(0.0, 18.0, 180.0, 18.0));
    CHECK(e.release(QPointF(380.0, 40.0)).isEmpty() && !e.changed());
    CHECK(e.press(QPointF(410.0, 46.0), 0.5) == QStringLiteral("field 1 handle top right"));
    e.moveTo(QPointF(380.2, 39.8));
    CHECK(e.release(QPointF(380.2, 39.8)) == QStringLiteral("field 1 resized: 0,18 150x12"));
    CHECK(e.changed() && !e.moving());
    // Its left edge past its right one: a grid step wide at least.
    CHECK(e.press(QPointF(230.0, 34.0), 0.5) == QStringLiteral("field 1 handle left"));
    e.moveTo(QPointF(400.0, 34.0));
    CHECK(e.release(QPointF(400.0, 34.0)) == QStringLiteral("field 1 resized: 149,18 1x12"));
    // Numbers typed: kept inside the block.
    CHECK(e.setSelectedBox(QRectF(10.0, 20.0, 40.0, 8.0)) && e.fields().at(0).cell == QRectF(10.0, 20.0, 40.0, 8.0));
    CHECK(!e.setSelectedBox(QRectF(10.0, 20.0, 40.0, 8.0)));
    CHECK(e.setSelectedBox(QRectF(170.0, 30.0, 40.0, 20.0)) &&
          e.fields().at(0).cell == QRectF(140.0, 16.0, 40.0, 20.0));
    CHECK(e.setSelectedLine(QLineF(0.0, 0.0, 1.0, 1.0)) == false);
    // A line's end dragged: the other end stays.
    CHECK(e.escape() && e.selectedKind() == TitleBlockEditor::Kind::None);
    CHECK(e.press(QPointF(300.0, 28.0), 0.5) == QStringLiteral("line 1 selected"));
    e.release(QPointF(300.0, 28.0));
    CHECK(e.handles().size() == 2);
    CHECK(e.press(QPointF(410.0, 28.0), 0.5) == QStringLiteral("line 1 handle line end"));
    e.moveTo(QPointF(330.0, 28.0));
    CHECK(e.release(QPointF(330.0, 28.0)) == QStringLiteral("line 1 resized: 0,18 100,18"));
    CHECK(e.setSelectedLine(QLineF(0.0, 18.0, 500.0, 18.0)) && e.lines().at(0) == QLineF(0.0, 18.0, 180.0, 18.0));
    // Not while another tool is on.
    e.setTool(TitleBlockEditor::Tool::Line);
    CHECK(e.handles().isEmpty());
    e.setTool(TitleBlockEditor::Tool::Select);

    // Grid Off: points go where the pointer is.
    e.setGrid(0.0);
    CHECK(e.grid() == 0.0);
    CHECK(e.snapped(QPointF(240.37, 20.61)).x() > 10.36 && e.snapped(QPointF(240.37, 20.61)).x() < 10.38);
    CHECK(e.snapped(QPointF(100.0, 500.0)) == QPointF(0.0, 36.0));
    e.setGrid(1.0);
  }

  // A block imported from a DWG: its lines off the grid. A new line's
  // ends and a new field's corners snap to them within reach, per axis to
  // an edge; a move brings an item's edge onto one.
  QJsonObject imported = sheet();
  {
    QJsonObject layout = imported.value(QStringLiteral("title_block_layout")).toObject();
    QJsonArray lines;
    lines.append(QJsonArray{0.0, 12.37, 120.0, 12.37});
    lines.append(QJsonArray{47.83, 0.0, 47.83, 12.37});
    layout.insert(QStringLiteral("lines"), lines);
    layout.insert(QStringLiteral("fields"), QJsonArray());
    imported.insert(QStringLiteral("title_block_layout"), layout);
  }
  std::optional<TitleBlockEditor> dwg = TitleBlockEditor::fromSheet(imported);
  CHECK(dwg.has_value());
  if (dwg) {
    TitleBlockEditor& e = *dwg;
    // A line's end: (47.83, 12.37), not the grid's (48, 12).
    CHECK(e.snappedNear(QPointF(230.0 + 48.0, 10.0 + 12.0), 1.0) == QPointF(47.83, 12.37));
    // Near the level line's middle: its y, the grid's x.
    CHECK(e.snappedNear(QPointF(230.0 + 80.2, 10.0 + 12.1), 1.0) == QPointF(80.0, 12.37));
    // Out of reach: the grid.
    CHECK(e.snappedNear(QPointF(230.0 + 80.2, 10.0 + 14.1), 1.0) == QPointF(80.0, 14.0));
    // Grid Off, near nothing: as pointed.
    e.setGrid(0.0);
    const QPointF free = e.snappedNear(QPointF(230.0 + 80.25, 10.0 + 25.5), 1.0);
    CHECK(std::abs(free.x() - 80.25) < 1e-9 && std::abs(free.y() - 25.5) < 1e-9);
    e.setGrid(1.0);
    // A field drawn on the imported lines' corner and the block's.
    e.setTool(TitleBlockEditor::Tool::Field);
    e.press(QPointF(230.0 + 48.0, 10.0 + 12.0), 1.0);
    CHECK(e.press(QPointF(230.0 + 120.0, 10.0 + 0.3), 1.0) == QStringLiteral("field added: 47.83,0 72.17x12.37"));
    // A line from the upright line to the block's right side, at its top.
    e.setTool(TitleBlockEditor::Tool::Line);
    e.press(QPointF(230.0 + 47.6, 10.0 + 6.2), 1.0);
    CHECK(e.press(QPointF(230.0 + 179.6, 10.0 + 6.2), 1.0) == QStringLiteral("line added: 47.83,6 180,6"));
    e.setTool(TitleBlockEditor::Tool::Select);
    // The field moved up 0.4 mm and right 0.3 mm: its corners and edges
    // stay on the imported lines (the snap within reach beats the
    // grid's step).
    CHECK(e.press(QPointF(230.0 + 100.0, 10.0 + 9.0), 0.5) == QStringLiteral("field 1 selected"));
    e.moveTo(QPointF(230.0 + 100.3, 10.0 + 9.4));
    CHECK(e.release(QPointF(230.0 + 100.3, 10.0 + 9.4)).isEmpty());
    CHECK(e.fields().at(0).cell.topLeft() == QPointF(47.83, 0.0));
    // A resize of its top to the line drawn at 6 mm.
    CHECK(e.press(QPointF(230.0 + 83.915, 10.0 + 12.37), 0.5) == QStringLiteral("field 1 handle top"));
    e.moveTo(QPointF(230.0 + 83.9, 10.0 + 6.3));
    CHECK(e.release(QPointF(230.0 + 83.9, 10.0 + 6.3)) == QStringLiteral("field 1 resized: 47.83,0 72.17x6"));
  }

  // A field's Align and Label Height: read, set, given back (left out
  // while they are as before).
  QJsonObject styled = sheet();
  {
    QJsonObject layout = styled.value(QStringLiteral("title_block_layout")).toObject();
    QJsonArray fields = layout.value(QStringLiteral("fields")).toArray();
    QJsonObject first = fields.at(0).toObject();
    first.insert(QStringLiteral("align"), QStringLiteral("right"));
    first.insert(QStringLiteral("label_height"), 2.5);
    fields.replace(0, first);
    layout.insert(QStringLiteral("fields"), fields);
    styled.insert(QStringLiteral("title_block_layout"), layout);
    styled.insert(QStringLiteral("template"),
                  QJsonObject{{QStringLiteral("id"), QStringLiteral("company")},
                              {QStringLiteral("properties"),
                               QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Checked By")},
                                                      {QStringLiteral("default"), QStringLiteral("QA")}}}}});
  }
  std::optional<TitleBlockEditor> look = TitleBlockEditor::fromSheet(styled);
  CHECK(look.has_value());
  if (look) {
    TitleBlockEditor& e = *look;
    CHECK(e.fields().at(0).align == FieldAlign::Right && e.fields().at(0).labelHeight == 2.5);
    CHECK(!e.setFieldAlign(FieldAlign::Center)); // nothing selected
    e.select(TitleBlockEditor::Kind::Field, 0);
    CHECK(e.setFieldAlign(FieldAlign::Center) && !e.setFieldAlign(FieldAlign::Center));
    CHECK(e.setFieldLabelHeight(1.8) && !e.setFieldLabelHeight(1.8));
    QJsonObject firstField = e.toJson().value(QStringLiteral("fields")).toArray().at(0).toObject();
    CHECK(firstField.value(QStringLiteral("align")).toString() == QStringLiteral("center"));
    CHECK(firstField.value(QStringLiteral("label_height")).toDouble() == 1.8);
    CHECK(e.setFieldAlign(FieldAlign::Left) && e.setFieldLabelHeight(0.0));
    firstField = e.toJson().value(QStringLiteral("fields")).toArray().at(0).toObject();
    CHECK(!firstField.contains(QStringLiteral("align")) && !firstField.contains(QStringLiteral("label_height")));
    CHECK(fieldAlignOf(QStringLiteral("right")) == FieldAlign::Right && fieldAlignOf(QString()) == FieldAlign::Left);

    // The template's own properties: read, added, renamed (the fields'
    // {name}s with them), refused names, given back.
    CHECK(e.properties().size() == 1 && e.properties().at(0).name == QStringLiteral("Checked By"));
    CHECK(e.setFieldText(QStringLiteral("{ checked by } / {title}")));
    const int added = e.addProperty();
    CHECK(added == 1 && e.properties().at(1).name == QStringLiteral("Property 1"));
    CHECK(e.propertyNameProblem(1, QStringLiteral("Title")) == PropertyNameProblem::BuiltIn);
    CHECK(e.propertyNameProblem(1, QStringLiteral("param:Length")) == PropertyNameProblem::BuiltIn);
    CHECK(e.propertyNameProblem(1, QStringLiteral("CHECKED BY")) == PropertyNameProblem::Taken);
    CHECK(e.propertyNameProblem(1, QStringLiteral("a{b")) == PropertyNameProblem::Brace);
    CHECK(e.propertyNameProblem(1, QStringLiteral("  ")) == PropertyNameProblem::Empty);
    CHECK(!e.renameProperty(1, QStringLiteral("title")));
    CHECK(e.renameProperty(1, QStringLiteral("Customer")) && e.setPropertyValue(1, QStringLiteral("ACME")));
    CHECK(e.renameProperty(0, QStringLiteral("Checker")));
    CHECK(e.fields().at(0).text == QStringLiteral("{Checker} / {title}"));
    const QJsonArray properties = e.propertiesJson();
    CHECK(properties.size() == 2);
    CHECK(properties.at(0).toObject() == (QJsonObject{{QStringLiteral("name"), QStringLiteral("Checker")},
                                                      {QStringLiteral("default"), QStringLiteral("QA")}}));
    CHECK(properties.at(1).toObject().value(QStringLiteral("default")).toString() == QStringLiteral("ACME"));
    CHECK(e.removeProperty(0) && e.properties().size() == 1 && !e.removeProperty(5));
    CHECK(e.changed());
    CHECK(titleBlockNames().size() == 21 && titleBlockNames().contains(QStringLiteral("sheet_number")));
    // A name filled in since mitcad#8131: refused for a property, but one
    // the template had before keeps it, another case of it too.
    CHECK(e.propertyNameProblem(0, QStringLiteral("part_name")) == PropertyNameProblem::BuiltIn);
    styled.insert(QStringLiteral("template"),
                  QJsonObject{{QStringLiteral("id"), QStringLiteral("company")},
                              {QStringLiteral("properties"),
                               QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("part_name")}}}}});
    const std::optional<TitleBlockEditor> old = TitleBlockEditor::fromSheet(styled);
    CHECK(old && old->propertyNameProblem(0, QStringLiteral("Part_Name")) == PropertyNameProblem::None);
    CHECK(titleBlockHandleName(BlockHandle::TopRight) == QStringLiteral("top right"));
  }

  // A line's Width, Pattern and Pattern Scale (mitcad#6007): read from the
  // template's line object, drawn so by the Line tool, set on the selected
  // line, given back as the model takes them; a bare line stays its four
  // numbers.
  {
    QJsonObject withStyle = sheet();
    QJsonObject layout = withStyle.value(QStringLiteral("title_block_layout")).toObject();
    QJsonArray lines = layout.value(QStringLiteral("lines")).toArray();
    const QJsonObject dashed{{QStringLiteral("points"), QJsonArray{0.0, 9.0, 90.0, 9.0}},
                             {QStringLiteral("width"), QStringLiteral("thick")},
                             {QStringLiteral("pattern"), QStringLiteral("dashed")},
                             {QStringLiteral("pattern_scale"), 2.0}};
    lines.append(dashed);
    layout.insert(QStringLiteral("lines"), lines);
    withStyle.insert(QStringLiteral("title_block_layout"), layout);
    std::optional<TitleBlockEditor> read = TitleBlockEditor::fromSheet(withStyle);
    CHECK(read.has_value());
    if (read) {
      TitleBlockEditor& e = *read;
      CHECK(e.lines().size() == 2 && e.lineStyles().size() == 2);
      CHECK(e.lineStyles().at(0).plain());
      CHECK(e.lines().at(1) == QLineF(0.0, 9.0, 90.0, 9.0));
      const BlockLineStyle& dashedStyle = e.lineStyles().at(1);
      CHECK(dashedStyle.width == QStringLiteral("thick") && dashedStyle.pattern == QStringLiteral("dashed") &&
            dashedStyle.patternScale == 2.0);
      CHECK(blockLinePen(dashedStyle) == QStringLiteral("dashed_thick"));
      // Given back as read: the bare line four numbers, the other its
      // object.
      QJsonArray back = e.toJson().value(QStringLiteral("lines")).toArray();
      CHECK(back.size() == 2 && back.at(0).isArray() && back.at(1).toObject() == dashed);

      // The Line tool: Thin, Continuous and 1 to start with; a style chosen
      // while it is on and nothing is selected is the tool's, no change of
      // the block.
      e.setTool(TitleBlockEditor::Tool::Line);
      CHECK(e.lineStyle().plain() && e.shownLineStyle().plain());
      BlockLineStyle chain;
      chain.width = QStringLiteral("extra_thick");
      chain.pattern = QStringLiteral("chain");
      chain.patternScale = 1.5;
      CHECK(e.setLineStyle(chain) && !e.setLineStyle(chain));
      CHECK(e.lineStyle() == chain && !e.changed());
      e.press(QPointF(230.0, 40.0), 1.0);
      CHECK(e.press(QPointF(280.0, 40.0), 1.0) == QStringLiteral("line added: 0,30 50,30"));
      CHECK(e.lineStyles().size() == 3 && e.lineStyles().at(2) == chain && e.shownLineStyle() == chain);
      // The new line selected: a style sets it, and the tool's with it
      // while the tool is on.
      BlockLineStyle phantom;
      phantom.pattern = QStringLiteral("phantom");
      phantom.patternScale = 0.5;
      CHECK(e.setLineStyle(phantom) && e.lineStyles().at(2) == phantom && e.lineStyle() == phantom);
      CHECK(e.changed());
      // With Select on, the selected line's alone.
      e.setTool(TitleBlockEditor::Tool::Select);
      e.select(TitleBlockEditor::Kind::Line, 0);
      CHECK(e.shownLineStyle().plain());
      BlockLineStyle thick;
      thick.width = QStringLiteral("thick");
      CHECK(e.setLineStyle(thick) && e.lineStyles().at(0) == thick && e.lineStyle() == phantom);
      // Refused: a width or a pattern the model has not, a scale of 0 or
      // more than 100.
      BlockLineStyle bad;
      bad.width = QStringLiteral("bold");
      CHECK(!e.setLineStyle(bad));
      bad = BlockLineStyle();
      bad.pattern = QStringLiteral("dotted");
      CHECK(!e.setLineStyle(bad));
      bad = BlockLineStyle();
      bad.patternScale = 0.0;
      CHECK(!e.setLineStyle(bad));
      bad.patternScale = 101.0;
      CHECK(!e.setLineStyle(bad));
      CHECK(e.lineStyles().at(0) == thick);
      // Given back as the model writes them: what each has of its own.
      back = e.toJson().value(QStringLiteral("lines")).toArray();
      CHECK(back.size() == 3);
      CHECK(back.at(0).toObject() == (QJsonObject{{QStringLiteral("points"), QJsonArray{0.0, 18.0, 180.0, 18.0}},
                                                  {QStringLiteral("width"), QStringLiteral("thick")}}));
      CHECK(back.at(2).toObject() == (QJsonObject{{QStringLiteral("points"), QJsonArray{0.0, 30.0, 50.0, 30.0}},
                                                  {QStringLiteral("pattern"), QStringLiteral("phantom")},
                                                  {QStringLiteral("pattern_scale"), 0.5}}));
      // A line deleted takes its style with it.
      e.select(TitleBlockEditor::Kind::Line, 1);
      CHECK(e.deleteSelected() == QStringLiteral("line 2"));
      CHECK(e.lines().size() == 2 && e.lineStyles().size() == 2 && e.lineStyles().at(1) == phantom);
      // The sheet's pens of the styles (the model's sketch_pen).
      BlockLineStyle pen;
      CHECK(blockLinePen(pen) == QStringLiteral("thin"));
      pen.pattern = QStringLiteral("dashed");
      CHECK(blockLinePen(pen) == QStringLiteral("hidden"));
      pen.width = QStringLiteral("extra_thick");
      pen.pattern = QStringLiteral("phantom");
      CHECK(blockLinePen(pen) == QStringLiteral("phantom_extra_thick"));
      pen.width = QStringLiteral("thick");
      pen.pattern = QStringLiteral("continuous");
      CHECK(blockLinePen(pen) == QStringLiteral("thick"));
      pen.pattern = QStringLiteral("chain");
      CHECK(blockLinePen(pen) == QStringLiteral("chain_thick"));
    }
  }

  // A typed Grid step (mitcad#6007): 0.25 mm and 3 mm snap points, clicks
  // and moves to them; Off leaves a point where the pointer is.
  {
    std::optional<TitleBlockEditor> stepped = TitleBlockEditor::fromSheet(sheet());
    CHECK(stepped.has_value());
    if (stepped) {
      TitleBlockEditor& e = *stepped;
      e.setGrid(0.25);
      CHECK(e.grid() == 0.25);
      CHECK(e.snapped(QPointF(240.4, 20.6)) == QPointF(10.5, 10.5));
      e.setGrid(3.0);
      CHECK(e.snapped(QPointF(240.4, 20.6)) == QPointF(9.0, 12.0));
      // A line of two clicks on the 3 mm grid.
      e.setTool(TitleBlockEditor::Tool::Line);
      CHECK(e.press(QPointF(241.0, 30.0), 0.1) == QStringLiteral("first point 12,21"));
      CHECK(e.press(QPointF(271.0, 30.0), 0.1) == QStringLiteral("line added: 12,21 42,21"));
      // Moved by whole steps of 3 mm.
      e.setTool(TitleBlockEditor::Tool::Select);
      CHECK(e.press(QPointF(250.0, 31.0), 0.1) == QStringLiteral("line 2 selected"));
      e.moveTo(QPointF(256.2, 38.4));
      CHECK(e.release(QPointF(256.2, 38.4)).startsWith(QStringLiteral("line 2 moved: ")));
      const QLineF moved = e.lines().at(1);
      CHECK(moved != QLineF(12.0, 21.0, 42.0, 21.0));
      for (const double v : {moved.x1(), moved.y1(), moved.x2(), moved.y2()}) {
        CHECK(std::abs(std::remainder(v, 3.0)) < 1e-9);
      }
      // A 0.25 mm step for the next click.
      e.setGrid(0.25);
      e.setTool(TitleBlockEditor::Tool::Line);
      CHECK(e.press(QPointF(300.37, 40.13), 0.1) == QStringLiteral("first point 70.25,30.25"));
      CHECK(e.escape() && !e.firstPoint().has_value());
      // Off: where the pointer is.
      e.setGrid(0.0);
      const QPointF free = e.snapped(QPointF(240.43, 20.61));
      CHECK(std::abs(free.x() - 10.43) < 1e-9 && std::abs(free.y() - 10.61) < 1e-9);
    }
  }

  // The Grid's list (mitcad#6067): Off, the fixed steps and a step typed
  // before, every size with a no-break space before "mm"; a step is read
  // by its caption with that space or an ordinary one.
  {
    const QChar noBreak(0x00A0);
    const QString mm = QStringLiteral("mm");
    const QString off = QStringLiteral("Off");
    const QList<QPair<QString, QString>> fixed = titleBlockGridChoices(1.0, off);
    const QStringList sizes{QStringLiteral("0.5"), QStringLiteral("1"), QStringLiteral("2"),
                            QStringLiteral("2.5"), QStringLiteral("5"), QStringLiteral("10")};
    CHECK(fixed.size() == sizes.size() + 1);
    CHECK(fixed.value(0) == qMakePair(QStringLiteral("0"), off));
    for (qsizetype i = 0; i < sizes.size(); ++i) {
      CHECK(fixed.value(i + 1) == qMakePair(sizes.at(i), QString(sizes.at(i) + noBreak + mm)));
    }
    // Off and a listed step add nothing; a typed one is the last.
    CHECK(titleBlockGridChoices(0.0, off) == fixed);
    const QList<QPair<QString, QString>> typed = titleBlockGridChoices(0.25, off);
    CHECK(typed.size() == fixed.size() + 1);
    CHECK(typed.value(typed.size() - 1) ==
          qMakePair(QStringLiteral("0.25"), QString(QStringLiteral("0.25") + noBreak + mm)));
    const QList<QPair<QString, QString>> steps = typed.mid(1);
    for (const auto& [value, caption] : steps) {
      QString ordinary = caption;
      ordinary.replace(noBreak, QLatin1Char(' '));
      CHECK(ordinary != caption);
      CHECK(paperGridStep(caption, steps, mm) == value.toDouble());
      CHECK(paperGridStep(ordinary, steps, mm) == value.toDouble());
    }
    // A step that is not in the list, with either space.
    CHECK(paperGridStep(QStringLiteral("3 mm"), steps, mm) == 3.0);
    CHECK(paperGridStep(QString(QStringLiteral("3") + noBreak + mm), steps, mm) == 3.0);
  }
  return failures;
}
MITCAD_UNIT_TEST(titleBlockEditorTests);
