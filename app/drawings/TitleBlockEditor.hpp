// SPDX-License-Identifier: MIT
#pragma once

// The title block editor (mitcad#1625, app/COMMANDS.md "Drawings"): a
// sheet's title block edited on the sheet. It starts from the `drawing`
// query's `title_block_layout` (the sheet's template's block, the ISO
// template's for the simple block), `title_box` and `frame`, keeps the
// block's lines, fields and images while they are drawn, moved and
// deleted, and gives the block back as `edit_drawing_title_block` takes it
// with whether the template draws its frame and its title block
// (core/model-api/src/reference/drawing-views.md, "Drawing templates and revisions"):
// Done in the workspace sends it, Cancel drops it. Points come in sheet
// millimetres and go to the block's own (from its lower left corner), on
// its grid (or as pointed with the grid off) or on a nearby item's end,
// corner or edge, and inside it. The selected item is resized by its
// handles or by numbers; a field has an alignment and a label height, the
// template properties of its own (mitcad#4505). Plain Qt Core, so that
// the tests check it without a window; DrawingSheetView paints it.

#include <optional>
#include <utility>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QLineF>
#include <QPointF>
#include <QRectF>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::drawings {

// Where a field's label and value sit across its cell (mitcad#4505; the
// template's `align`).
enum class FieldAlign { Left, Center, Right };

// A text's Bold, Italic and Underline (mitcad#5430; the template's `style`
// and `label_style`); all off: Normal, left out of the template.
struct FieldStyle {
  bool bold = false;
  bool italic = false;
  bool underline = false;
  bool normal() const { return !bold && !italic && !underline; }
  bool operator==(const FieldStyle& other) const {
    return bold == other.bold && italic == other.italic && underline == other.underline;
  }
  bool operator!=(const FieldStyle& other) const { return !(*this == other); }
};

// A style as the model reads it (`{"bold": true}`; empty when Normal), and
// back.
QJsonObject fieldStyleJson(const FieldStyle& style);
FieldStyle fieldStyleOf(const QJsonObject& json);

// A cell of the block: its label, its text with {name}s, its box (mm from
// the block's lower left corner, y up: `y()` is its bottom), the text's
// height (0: the model's 3.5 mm), the label's (0: the model's 2 mm;
// mitcad#4505), where both sit across the cell and their styles
// (mitcad#5430).
struct BlockField {
  QString label;
  QString text;
  QRectF cell;
  double height = 0.0;
  double labelHeight = 0.0;
  FieldAlign align = FieldAlign::Left;
  FieldStyle style;
  FieldStyle labelStyle;
};

// A template's own property (mitcad#4505): its name, as a field's braces
// write it, and its default value (empty: the component's property).
struct BlockProperty {
  QString name;
  QString value;
};

// A handle of the selected item (mitcad#4505): a line's ends, a cell's or
// an image's corners and the middles of its edges ("bottom" is the block's
// y down, "top" its y up).
enum class BlockHandle { None, LineStart, LineEnd, Left, Right, Bottom, Top, BottomLeft, BottomRight, TopLeft, TopRight };

// Why a name cannot be a template's own property (mitcad#4505), as the
// model refuses it.
enum class PropertyNameProblem { None, Empty, Brace, BuiltIn, Taken };

// A column of the template's revision table (mitcad#5159): its heading and
// width, mm; a description's width of 0 takes what the other columns leave
// of the block's width.
struct RevisionTableColumn {
  QString heading;
  double width = 0.0;
};

// A line's Width ("thin", "thick", "extra_thick") and Pattern
// ("continuous", "dashed", "chain", "phantom"), as the model and the sheet's
// Line tool name them, and its Pattern Scale, which multiplies the
// pattern's dashes and gaps (mitcad#6007; the template's line object). Thin,
// continuous and 1: plain, written as the line's four numbers.
struct BlockLineStyle {
  QString width = QStringLiteral("thin");
  QString pattern = QStringLiteral("continuous");
  double patternScale = 1.0;
  bool plain() const {
    return width == QStringLiteral("thin") && pattern == QStringLiteral("continuous") && patternScale == 1.0;
  }
  bool operator==(const BlockLineStyle& other) const {
    return width == other.width && pattern == other.pattern && patternScale == other.patternScale;
  }
  bool operator!=(const BlockLineStyle& other) const { return !(*this == other); }
};

// The range of a line's Pattern Scale (the model's: more than 0, at most
// MAX_PATTERN_SCALE, core/model/src/drawing/template_def.rs); the panel's
// field takes 0.01 and up.
inline constexpr double kBlockPatternScaleMin = 0.01;
inline constexpr double kBlockPatternScaleMax = 100.0;

// The sheet's pen of a line of this style (the model's `sketch_pen`: "thin",
// "dashed_thick", "chain", "phantom_extra_thick", …), the name the `drawing`
// query's `pens` lists.
QString blockLinePen(const BlockLineStyle& style);

// An image of the block (a logo): its box as `BlockField::cell`, the
// file's bytes as base64 and what they are ("png", "jpeg", "svg").
struct BlockImage {
  QRectF box;
  QString data;
  QString format;
};

class TitleBlockEditor {
public:
  enum class Tool { Select, Line, Field, Image };
  enum class Kind { None, Line, Field, Image };

  // The editor of a `drawing` query's sheet; none when the sheet has no
  // layout to edit (a cut sheet).
  static std::optional<TitleBlockEditor> fromSheet(const QJsonObject& sheet);
  // The block as `edit_drawing_title_block`'s `title_block` takes it: the
  // layout it started from with its size, lines, fields and images
  // replaced (its projection symbol kept).
  QJsonObject toJson() const;

  double width() const { return m_width; }
  double height() const { return m_height; }
  // The block's size, mm (each at least 5): it stays in the frame's lower
  // right corner, so its left edge moves.
  void setSize(double width, double height);
  // The block's lower left corner on the sheet.
  QPointF origin() const;
  QPointF toBlock(const QPointF& sheet) const { return sheet - origin(); }
  QPointF toSheet(const QPointF& block) const { return block + origin(); }
  // The grid points snap to, mm; 0 for Off (mitcad#4505: points go where
  // the pointer is).
  double grid() const { return m_grid; }
  void setGrid(double grid);
  // A sheet point in the block's own millimetres, on the grid (where the
  // grid is on), inside the block.
  QPointF snapped(const QPointF& sheet) const;
  // As `snapped`, but within `reach` (mm) of an item's point first
  // (mitcad#4505): a line's end, a cell's or an image's corner, a corner
  // of the block; else, per axis, of an edge (a cell's or an image's
  // side, a level or upright line, the block's outline), so that new items
  // meet an imported block's lines that are off the grid. The selected
  // item is left out while it is moved or resized.
  QPointF snappedNear(const QPointF& sheet, double reach) const;

  Tool tool() const { return m_tool; }
  // Another tool: a first click of the one before is dropped.
  void setTool(Tool tool);
  // The image the Image tool places with its next two clicks (its box's
  // corners): the file as base64 and what it is.
  void setPendingImage(const QString& base64, const QString& format);
  bool hasPendingImage() const { return !m_pendingData.isEmpty(); }

  // A press of the left button on the sheet (sheet mm); `reach` is how far
  // from a line a press still picks it, and how far a point snaps to an
  // item (mm). The Select tool takes a press on a handle of the selected
  // item as the start of its resize (mitcad#4505), else picks what is
  // there (a line, an image, the smallest field) and starts its move; the
  // other tools take the press as a corner or an end, their second one
  // making what they make. What happened, for the log ("" for nothing).
  QString press(const QPointF& sheet, double reach);
  // The pointer at a sheet point: a move or resize under way follows it
  // (on the grid, or snapped to an item), a tool's first click shows its
  // line or box to it; `reach` (when 0 or more) as `press` takes it, else
  // the last press's.
  void moveTo(const QPointF& sheet, double reach = -1.0);
  // The button released: a move or resize ends. What changed, for the log
  // ("" for nothing, also when it was cancelled or its item is gone).
  QString release(const QPointF& sheet);
  bool moving() const { return m_moving; }
  // Whether the drag under way resizes (a handle's), not moves.
  bool resizing() const { return m_moving && m_handle != BlockHandle::None; }
  // The selected item's handles and where they are (block mm), while the
  // Select tool is on; none otherwise (drawn only when they can be
  // dragged).
  QVector<std::pair<BlockHandle, QPointF>> handles() const;
  // Esc: a move under way cancelled (its item back where the move started,
  // mitcad#4402), else a first click dropped, else the tool back to
  // Select, else the selection cleared; false when there was nothing to
  // end.
  bool escape();
  // Deletes what is selected; what went, for the log ("" for nothing).
  QString deleteSelected();

  Kind selectedKind() const { return m_selectedKind; }
  int selectedIndex() const { return m_selectedIndex; }
  // Another selection (or none, for an index outside its list) cancels a
  // move under way, as Esc does.
  void select(Kind kind, int index);
  const QVector<QLineF>& lines() const { return m_lines; }
  // Each line's Width, Pattern and Pattern Scale (mitcad#6007), in the
  // order of `lines()`.
  const QVector<BlockLineStyle>& lineStyles() const { return m_lineStyles; }
  // The style the Line tool draws new lines with (Thin, Continuous, 1 to
  // start with).
  const BlockLineStyle& lineStyle() const { return m_lineStyle; }
  // The panel's Line Width, Line Pattern and Pattern Scale: the selected
  // line's style while a line is selected, else the Line tool's.
  BlockLineStyle shownLineStyle() const;
  // A style chosen in the panel: the selected line's (a change of the
  // block), and the Line tool's while it is on or no line is selected, so
  // that the next lines are drawn alike. False when nothing changed or the
  // style is none (a Width, Pattern or Pattern Scale the model does not
  // take).
  bool setLineStyle(const BlockLineStyle& style);
  const QVector<BlockField>& fields() const { return m_fields; }
  const QVector<BlockImage>& images() const { return m_images; }
  // The selected field's label, text and text height (0: the model's).
  bool setFieldLabel(const QString& label);
  bool setFieldText(const QString& text);
  bool setFieldHeight(double height);
  // The selected field's label height (0: the model's 2 mm) and alignment
  // (mitcad#4505); false when it was so already.
  bool setFieldLabelHeight(double height);
  bool setFieldAlign(FieldAlign align);
  // The selected field's label's (`label`) or value's Bold, Italic and
  // Underline (mitcad#5430); false when it was so already.
  bool setFieldStyle(bool label, const FieldStyle& style);
  // The selected field's or image's box, or the selected line, as typed
  // in the panel (mitcad#4505): kept inside the block, a box at least
  // 0.1 mm a side; false when nothing changed.
  bool setSelectedBox(const QRectF& box);
  bool setSelectedLine(const QLineF& line);

  // The template's own properties (mitcad#4505), as `edit_drawing_title_
  // block`'s `properties` takes them.
  const QVector<BlockProperty>& properties() const { return m_properties; }
  QJsonArray propertiesJson() const;
  // A new property ("Property 1", the first free number); its index.
  int addProperty();
  // Why `name` cannot be property `index`'s name (None when it can).
  PropertyNameProblem propertyNameProblem(int index, const QString& name) const;
  // Renames a property, and the fields' {old name} to the new one; false
  // when it cannot (see `propertyNameProblem`) or it was so already.
  bool renameProperty(int index, const QString& name);
  bool setPropertyValue(int index, const QString& value);
  bool removeProperty(int index);

  // The tool's first click (block mm), none before it.
  std::optional<QPointF> firstPoint() const { return m_first; }
  // The pointer, block mm, on the grid.
  QPointF pointer() const { return m_pointer; }
  // Whether the sheet's template draws its frame and its title block
  // (mitcad#2325: the panel's Frame and Title block check boxes; from the
  // `drawing` query's `template`, both true for the simple block). A
  // change counts as a change of the block.
  bool showFrame() const { return m_showFrame; }
  bool showTitleBlock() const { return m_showTitleBlock; }
  // False when it was so already.
  bool setShowFrame(bool shown);
  bool setShowTitleBlock(bool shown);
  // Whether the template marks its frame with zones (mitcad#6959: the
  // panel's Zones, from the query's `template`): never without the frame.
  // The choice is kept while the frame is off, for when it is on again.
  bool zones() const { return m_zones && m_showFrame; }
  // False when it was so already, and without the frame.
  bool setZones(bool shown);
  // The template's revision table (mitcad#5159: the panel's Revision table
  // and Revision Rows, the columns of its Columns… dialog), from the
  // `drawing` query's `revision_table_layout`. Cleared, it keeps its rows
  // and columns for when it is checked again; a new one has 4 rows and
  // MitCad's columns. A change counts as a change of the block.
  bool hasRevisionTable() const { return m_revisionTable; }
  int revisionRows() const { return m_revisionRows; }
  // Where it is drawn (mitcad#6259, the panel's Place): `above_block` or
  // `frame_top_right`, the frame's upper right corner.
  const QString& revisionPlace() const { return m_revisionPlace; }
  // Its four columns (the revision's letter, description, date and
  // author), MitCad's REV 12, DESCRIPTION the rest (0), DATE 24 and BY 28
  // mm while the template gives none.
  const QVector<RevisionTableColumn>& revisionColumns() const { return m_revisionColumns; }
  // False when it was so already; rows go 1 to 50, a width at least 1 mm
  // (the description's 0: the rest).
  bool setRevisionTable(bool shown);
  bool setRevisionRows(int rows);
  // False for another place than the two too.
  bool setRevisionPlace(const QString& place);
  bool setRevisionHeading(int column, const QString& heading);
  bool setRevisionWidth(int column, double width);
  // As `edit_drawing_title_block`'s `revision_table` takes it: null when it
  // has none; its columns only once the template has its own or one is
  // typed, so that a table without them draws as before; its place only
  // when it is not above the title block.
  QJsonValue revisionTableJson() const;
  // Whether anything changed since it started.
  bool changed() const { return m_changed; }
  // "3 lines, 9 fields, 1 image".
  QString summary() const;

private:
  QPointF clampedPoint(const QPointF& block) const;
  // A block point on the grid (where it is on), inside the block.
  QPointF onGrid(const QPointF& block) const;
  // An item's point or edge within `reach` of a block point (see
  // `snappedNear`): the point, or the edge's x (or y) alone.
  std::optional<QPointF> nearPoint(const QPointF& block, double reach) const;
  std::optional<double> nearEdgeX(const QPointF& block, double reach) const;
  std::optional<double> nearEdgeY(const QPointF& block, double reach) const;
  QPointF snappedBlock(const QPointF& block, double reach) const;
  // Whether an item is the one moved or resized (left out of snapping).
  bool isDragged(Kind kind, int index) const;
  // The selected item's handle within `reach` of a block point.
  BlockHandle handleAt(const QPointF& block, double reach) const;
  // The smallest side a resize leaves, mm.
  double minimumSide() const;
  QRectF boxOf(const QPointF& a, const QPointF& b) const;
  // The thing under a block point; Kind::None for nothing.
  std::pair<Kind, int> itemAt(const QPointF& block, double reach) const;
  // Whether the selection names an item of its list (mitcad#4402: a move
  // never reads or writes outside the lists).
  bool selectionValid() const;
  // The move under way ended with its item back where it started.
  void cancelMove();

  QJsonObject m_layout;
  double m_width = 180.0;
  double m_height = 36.0;
  // The frame's right edge and bottom on the sheet.
  double m_right = 0.0;
  double m_bottom = 0.0;
  double m_grid = 1.0;
  QVector<QLineF> m_lines;
  // Beside `m_lines`, one per line (mitcad#6007).
  QVector<BlockLineStyle> m_lineStyles;
  BlockLineStyle m_lineStyle;
  QVector<BlockField> m_fields;
  QVector<BlockImage> m_images;
  QVector<BlockProperty> m_properties;
  bool m_showFrame = true;
  bool m_showTitleBlock = true;
  bool m_zones = false;
  // The revision table (mitcad#5159): whether there is one, the layout it
  // started from (its other keys kept), its rows, place and columns, and
  // whether its columns are the template's own (or typed).
  bool m_revisionTable = false;
  QJsonObject m_revisionLayout;
  int m_revisionRows = 4;
  QString m_revisionPlace = QStringLiteral("above_block");
  QVector<RevisionTableColumn> m_revisionColumns;
  bool m_revisionColumnsOwn = false;
  Tool m_tool = Tool::Select;
  std::optional<QPointF> m_first;
  QPointF m_pointer;
  QString m_pendingData;
  QString m_pendingFormat;
  Kind m_selectedKind = Kind::None;
  int m_selectedIndex = -1;
  // A move or a resize (by `m_handle`): where it started (block mm, on the
  // grid, and as pressed) and the item's place then; how far points snap
  // to items (the last press's reach, mm).
  bool m_moving = false;
  bool m_moved = false;
  BlockHandle m_handle = BlockHandle::None;
  QPointF m_moveFrom;
  QPointF m_moveFromRaw;
  double m_reach = 0.0;
  QLineF m_lineBefore;
  QRectF m_boxBefore;
  bool m_changed = false;
};

// The tool's name in the log ("select", "line", "field", "image").
QString titleBlockToolName(TitleBlockEditor::Tool tool);

// A handle's name in the log ("top right", "line start").
QString titleBlockHandleName(BlockHandle handle);

// An alignment's name in the template and the log ("left", "center",
// "right"), and back (Left for any other).
QString fieldAlignName(FieldAlign align);
FieldAlign fieldAlignOf(const QString& name);

// A revision table's columns while its template gives none (the model's
// REVISION_HEADINGS and REVISION_WIDTHS, core/model/src/drawing/
// template_def.rs; the description's width 0, the rest).
QVector<RevisionTableColumn> defaultRevisionColumns();

// The names a field fills in by itself (the model's TITLE_NAMES,
// core/model/src/drawing/template_def.rs), in its order.
const QStringList& titleBlockNames();

// What an image file's bytes are: "png", "jpeg" or "svg" (by the PNG's and
// the JPEG's signatures, an SVG's root element), empty for none of them.
QString titleBlockImageFormat(const QByteArray& bytes);

} // namespace mitcad::drawings
