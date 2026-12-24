// SPDX-License-Identifier: MIT
// Edit Parameters' columns (browser/ParameterColumns, mitcad#5572): at the
// dialog's default width the Comment header is whole and Comment is wider
// than each numeric column, which are as wide as their header and values
// need; every header keeps its room in a narrower window, a cut label ends
// in "…", the rows fill the table without a sideways scroll, and widths
// the user dragged stay with Comment following them. Name, Expression and
// Value are as wide as their longest text (mitcad#5632): the lookup
// formulas whole and Comment readable at the default width, and the delete
// buttons' column as wide as its header's icon. Short of room, Name stays
// whole and Expression and Comment share the rest (mitcad#5632's look
// review): no most cuts every formula while Comment stands half empty in a
// wide window, and neither text column is squeezed for the other at the
// dialog's least width. Still short of room, the slider and then the
// limits are hidden before a name is cut (mitcad#6031): at the dialog's
// least width (745 px) every user parameter name of the Gridfinity
// Baseplate, the design the look review opens, is whole.
#include "UnitTests.hpp"
#include "browser/ParameterColumns.hpp"
#include "framework/PanelTree.hpp"

#include <algorithm>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <utility>
#include <vector>

#include <QColor>
#include <QFile>
#include <QFont>
#include <QFontMetrics>
#include <QHeaderView>
#include <QHash>
#include <QIcon>
#include <QIODevice>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QPixmap>
#include <QRect>
#include <QRegularExpression>
#include <QSlider>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionHeader>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QTreeWidgetItemIterator>

// The Gridfinity Baseplate's design (app/tests/unit/parameter_columns.cmake);
// without it the test fails reading it.
#ifndef MITCAD_TEST_GRIDFINITY_BASEPLATE
#define MITCAD_TEST_GRIDFINITY_BASEPLATE ""
#endif

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "parameter_columns.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;
using namespace mitcad::parameter_columns;

const QString kComment = QStringLiteral("Comment");

// A lookup formula of a length a design usually has, and the longest ones
// the look review showed (mitcad#5632).
const QString kLookup = QStringLiteral("XLOOKUP(System; Grid; Lip_Top)");
const QString kLongLookup = QStringLiteral("XLOOKUP(System; Grid_System; Socket_Vertical)");

// The table as Edit Parameters makes it, without rows: its headers (the
// published star and the delete buttons' header icons), sortable.
std::unique_ptr<QTreeWidget> emptyParameterTable() {
  auto table = std::make_unique<QTreeWidget>();
  table->setColumnCount(Count);
  table->setHeaderLabels({QStringLiteral("Name"), QStringLiteral("Unit"), QStringLiteral("Expression"),
                          QStringLiteral("Value"), kComment, QString(), QStringLiteral("Min"), QStringLiteral("Max"),
                          QStringLiteral("Step"), QStringLiteral("Strict"), QStringLiteral("Slider"), QString()});
  QPixmap star(16, 16);
  star.fill(QColor(240, 190, 40));
  table->headerItem()->setIcon(Favorite, QIcon(star));
  QPixmap bin(16, 16);
  bin.fill(QColor(200, 60, 60));
  table->headerItem()->setIcon(Delete, QIcon(bin));
  table->header()->setSectionsClickable(true);
  table->header()->setSortIndicatorShown(true);
  setUpParameterHeader(table.get());
  return table;
}

// The table with rows like those of the design the look review showed:
// lookup formulas `expression` and long comments, two parameters with
// limits and a slider.
std::unique_ptr<QTreeWidget> parameterTable(const QString& expression = kLookup) {
  auto table = emptyParameterTable();
  auto* group = new QTreeWidgetItem(table.get(), QStringList{QStringLiteral("User Parameters")});
  for (int i = 0; i < 24; ++i) {
    auto* row = new QTreeWidgetItem(group);
    row->setText(Name, QStringLiteral("Socket_Vertical%1").arg(i));
    row->setText(Unit, QStringLiteral("mm"));
    row->setText(Expression, expression);
    row->setText(Value, QStringLiteral("1.8"));
    row->setText(Comment, QStringLiteral("Baseplate socket: the height of its vertical part between the chamfers"));
    row->setCheckState(Strict, Qt::Unchecked);
  }
  for (const char* name : {"Width", "Depth"}) {
    auto* row = new QTreeWidgetItem(group);
    row->setText(Name, QString::fromLatin1(name));
    row->setText(Unit, QStringLiteral("Number"));
    row->setText(Expression, QStringLiteral("3"));
    row->setText(Value, QStringLiteral("3"));
    row->setText(Min, QStringLiteral("1"));
    row->setText(Max, QStringLiteral("12"));
    row->setText(Step, QStringLiteral("1"));
    row->setCheckState(Strict, Qt::Unchecked);
    table->setItemWidget(row, Slider, new QSlider(Qt::Horizontal));
  }
  return table;
}

// The width at which a comment's first words read (mitcad#5632's look
// review: at 142 px nearly every comment was cut to a few words).
constexpr int kCommentReadable = 160;

// The rows' room in a dialog `dialogWidth` wide: the dialog's and the tab
// page's layout margins, the tab's frame and the table's, and a vertical
// scroll bar (the design has more rows than the dialog shows).
int roomAt(const QTreeWidget& table, int dialogWidth) {
  const QStyle* style = table.style();
  const int margins =
      style->pixelMetric(QStyle::PM_LayoutLeftMargin) + style->pixelMetric(QStyle::PM_LayoutRightMargin);
  const int frame = style->pixelMetric(QStyle::PM_DefaultFrameWidth);
  const int scrollBar = style->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, &table);
  return dialogWidth - 2 * margins - 2 * frame - 2 * table.frameWidth() - scrollBar;
}

// The rows' room at the dialog's default width.
int defaultRoom(const QTreeWidget& table) { return roomAt(table, kParametersDialogWidth); }

int width(const QTreeWidget& table, int column) {
  return table.header()->sectionSize(column);
}

int total(const QTreeWidget& table) {
  int sum = 0;
  for (int column = 0; column < Count; ++column) {
    sum += width(table, column);
  }
  return sum;
}

// The widths, each column's header room and widest value, for a failed
// check's line.
void printWidths(QTreeWidget* table, int room, int line) {
  QString text;
  for (int column = 0; column < Count; ++column) {
    text += QStringLiteral(" %1:%2(header %3, values %4)")
                .arg(column)
                .arg(width(*table, column))
                .arg(headerLabelWidth(table->header(), column, false))
                .arg(column == Expression || column == Value ? widestAlignedText(table, column)
                                                             : widestCellText(table, column));
  }
  std::fprintf(stderr, "parameter_columns.cpp:%d: room %d, least section %d, widths%s\n", line, room,
               table->header()->minimumSectionSize(), qPrintable(text));
}

// Whether the columns fill `room` exactly; the widths printed when not.
bool fills(QTreeWidget* table, int room, int line) {
  if (total(*table) == room) {
    return true;
  }
  printWidths(table, room, line);
  return false;
}

// Whether Expression and Comment share their room fairly (mitcad#5632):
// each is as wide as its longest text or at least as wide as the other
// (a pixel for the rounding of an odd room); the widths printed when not.
bool sharedFairly(QTreeWidget* table, int room, int line) {
  const QHeaderView* header = table->header();
  const int formulas = std::max(headerLabelWidth(header, Expression, false), widestAlignedText(table, Expression));
  const int comments = std::max(headerLabelWidth(header, Comment, false), widestCellText(table, Comment));
  const int expression = width(*table, Expression);
  const int comment = width(*table, Comment);
  if ((expression >= formulas || expression + 1 >= comment) && (comment >= comments || comment + 1 >= expression)) {
    return true;
  }
  printWidths(table, room, line);
  return false;
}

// Whether the header's label of `column` is drawn whole in its section
// (also in a highlighted section's bold font, and with the sort indicator
// when `sorted`): the style's label room elides nothing.
bool labelWhole(const QTreeWidget& table, int column, bool sorted) {
  const QHeaderView* header = table.header();
  QStyleOptionHeader option;
  option.initFrom(header);
  option.state |= QStyle::State_Horizontal;
  option.orientation = Qt::Horizontal;
  option.section = column;
  option.text = table.headerItem()->text(column);
  option.rect = QRect(0, 0, header->sectionSize(column), 24);
  option.sortIndicator = sorted ? QStyleOptionHeader::SortDown : QStyleOptionHeader::None;
  const QRect label = header->style()->subElementRect(QStyle::SE_HeaderLabel, &option, header);
  QFont bold = header->font();
  bold.setBold(true);
  return QFontMetrics(bold).elidedText(option.text, Qt::ElideRight, label.width()) == option.text;
}

// Whether `column` is hidden (mitcad#6031) or its label whole: a column
// shown keeps its header's room.
bool shownWhole(const QTreeWidget& table, int column, bool sorted) {
  return table.header()->isSectionHidden(column) || labelWhole(table, column, sorted);
}

void longestTextTests(QTreeWidget* table, int room);

void defaultSizeTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable();
  const int room = defaultRoom(*table);
  CHECK(room > 1000);
  // The header lets a column be narrower than the style's own least
  // section (about 40 px), which widened the short columns.
  CHECK(table->header()->minimumSectionSize() <= 30);
  fitParameterColumns(table.get(), room, -1, false);
  // The Comment header is whole; Comment is wider than each numeric column.
  CHECK(labelWhole(*table, Comment, false));
  CHECK(width(*table, Comment) >= headerLabelWidth(table->header(), Comment, false));
  for (const int column : {Min, Max, Step, Strict, Slider}) {
    CHECK(width(*table, Comment) > width(*table, column));
  }
  // The numeric columns are as wide as their header and values need, no
  // wider than a slider wants.
  for (const int column : {Min, Max, Step}) {
    CHECK(labelWhole(*table, column, false));
    CHECK(width(*table, column) >= widestCellText(table.get(), column));
    const int needed =
        std::max(headerLabelWidth(table->header(), column, false), widestCellText(table.get(), column));
    CHECK(width(*table, column) == needed);
    if (width(*table, column) != needed) {
      printWidths(table.get(), room, __LINE__);
    }
  }
  CHECK(width(*table, Slider) <= 120 || width(*table, Slider) == headerLabelWidth(table->header(), Slider, false));
  // Every header whole, and the columns fill the rows' room exactly.
  for (const int column : {Name, Unit, Expression, Value, Comment, Min, Max, Step, Strict, Slider}) {
    CHECK(labelWhole(*table, column, false));
  }
  CHECK(fills(table.get(), room, __LINE__));
  // A cut label (a column the user narrows) ends in "…".
  CHECK(table->header()->textElideMode() == Qt::ElideRight);
  longestTextTests(table.get(), room);
}

// At the default width (mitcad#5632): Name, Expression and Value are as
// wide as their longest text and no wider, the formulas whole; Comment,
// which wants its longest comment, has the rest, readable; the delete
// buttons' column its header icon's room.
void longestTextTests(QTreeWidget* table, int room) {
  const QHeaderView* header = table->header();
  for (const int column : {Expression, Value}) {
    const int needed = std::max(headerLabelWidth(header, column, false), widestAlignedText(table, column));
    CHECK(width(*table, column) == needed);
    if (width(*table, column) != needed) {
      printWidths(table, room, __LINE__);
    }
  }
  // The formula's whole text with the cell's margins.
  CHECK(widestAlignedText(table, Expression) > QFontMetrics(table->font()).horizontalAdvance(kLookup));
  // Name: its longest name with the row's indentation and icon, never
  // narrower than the empty row's placeholder needs (110 px).
  const int names = widestCellText(table, Name);
  const int indented =
      2 * table->indentation() + QFontMetrics(table->font()).horizontalAdvance(QStringLiteral("Socket_Vertical23"));
  CHECK(names > indented);
  CHECK(width(*table, Name) >= names);
  CHECK(width(*table, Name) == std::max({headerLabelWidth(header, Name, false), names, 110}));
  CHECK(width(*table, Comment) >= kCommentReadable);
  CHECK(sharedFairly(table, room, __LINE__));
  CHECK(width(*table, Delete) >= headerLabelWidth(header, Delete, false));
  CHECK(width(*table, Delete) <= std::max(30, headerLabelWidth(header, Delete, false)));
}

// The look review's long lookup formulas (mitcad#5632) at the default
// width, at the look script's wide window and narrower: Expression is
// wider than each short column, Name stays whole, Expression and Comment
// share the rest, and every header keeps its room.
void longFormulaTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable(kLongLookup);
  for (const int room : {defaultRoom(*table), 1040, 900}) {
    fitParameterColumns(table.get(), room, -1, false);
    for (const int column : {Unit, Value, Min, Max, Step, Strict, Slider, Delete}) {
      CHECK(width(*table, Expression) > width(*table, column));
    }
    CHECK(width(*table, Name) >= widestCellText(table.get(), Name));
    CHECK(sharedFairly(table.get(), room, __LINE__));
    CHECK(width(*table, Expression) <= widestAlignedText(table.get(), Expression));
    for (const int column : {Name, Unit, Expression, Value, Comment, Min, Max, Step, Strict, Slider}) {
      CHECK(labelWhole(*table, column, false));
    }
    CHECK(width(*table, Comment) >= headerLabelWidth(table->header(), Comment, false));
    CHECK(fills(table.get(), room, __LINE__));
  }
}

// The texts' widths (mitcad#5632): the numbers of a column on one decimal
// axis need their widest integer part and widest fraction together; a
// text that is no number its own width; an empty column nothing.
void alignedTextTests() {
  QTreeWidget tree;
  tree.setColumnCount(2);
  tree.setRootIsDecorated(false);
  const QStringList texts{QStringLiteral("123.5"), QStringLiteral("1.25"), QStringLiteral("4")};
  for (const QString& text : texts) {
    auto* row = new QTreeWidgetItem(&tree);
    row->setText(0, text);
  }
  QFont digits = tree.font();
  digits.setFeature("tnum", 1);
  const QFontMetrics metrics(digits);
  const int block = metrics.horizontalAdvance(QStringLiteral("123")) + metrics.horizontalAdvance(QStringLiteral(".25"));
  CHECK(widestAlignedText(&tree, 0) >= block);
  // A formula wider than the numbers' block: its own width.
  auto* formula = new QTreeWidgetItem(&tree);
  formula->setText(0, QStringLiteral("XLOOKUP(System; Grid; Lip_Top)"));
  CHECK(widestAlignedText(&tree, 0) == widestCellText(&tree, 0));
  CHECK(widestAlignedText(&tree, 1) == 0);
}

// The window the look review showed (narrower than the default), a narrow
// one, and one narrower than every column's least width.
void narrowTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable();
  for (const int room : {1040, 900}) {
    fitParameterColumns(table.get(), room, -1, false);
    for (const int column : {Name, Unit, Expression, Value, Comment, Min, Max, Step, Strict, Slider}) {
      CHECK(shownWhole(*table, column, false));
    }
    CHECK(fills(table.get(), room, __LINE__));
    for (const int column : {Min, Max, Step, Strict}) {
      CHECK(width(*table, Comment) > width(*table, column));
    }
  }
  // Too narrow for all: the slider and the limits hidden (mitcad#6031),
  // each other column at its least, Comment its header's room, the table
  // scrolls sideways.
  fitParameterColumns(table.get(), 300, -1, false);
  CHECK(labelWhole(*table, Comment, false));
  CHECK(width(*table, Comment) == headerLabelWidth(table->header(), Comment, false));
  for (const int column : {Min, Max, Step, Strict, Slider}) {
    CHECK(table->header()->isSectionHidden(column));
  }
  for (const int column : {Name, Unit, Expression, Value, Comment, Favorite, Delete}) {
    CHECK(!table->header()->isSectionHidden(column));
  }
  CHECK(width(*table, Name) == 110);
  CHECK(total(*table) > 300);
}

// Sorted by Comment: its header keeps the sort indicator's room too.
void sortedTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable();
  fitParameterColumns(table.get(), 900, Comment, false);
  CHECK(labelWhole(*table, Comment, true));
  CHECK(width(*table, Comment) >= headerLabelWidth(table->header(), Comment, true));
  // The sorted column and its group are never hidden (mitcad#6031).
  fitParameterColumns(table.get(), 300, Min, false);
  CHECK(!table->header()->isSectionHidden(Min));
  CHECK(!table->header()->isSectionHidden(Strict));
  CHECK(table->header()->isSectionHidden(Slider));
  CHECK(labelWhole(*table, Min, true));
}

// Widths the user dragged stay; Comment takes what is left, never less
// than its header's room.
void userWidthTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable();
  const int room = defaultRoom(*table);
  fitParameterColumns(table.get(), room, -1, false);
  table->header()->resizeSection(Name, width(*table, Name) + 50);
  const int name = width(*table, Name);
  const int min = width(*table, Min);
  fitParameterColumns(table.get(), room, -1, true);
  CHECK(width(*table, Name) == name);
  CHECK(width(*table, Min) == min);
  CHECK(fills(table.get(), room, __LINE__));
  table->header()->resizeSection(Name, room);
  fitParameterColumns(table.get(), room, -1, true);
  CHECK(width(*table, Name) == room);
  CHECK(width(*table, Comment) == headerLabelWidth(table->header(), Comment, false));
}

// Widths dragged in an earlier Parameters window (mitcad#6043): each such
// column wants its width, also one narrower than its least, and Comment
// takes the free width (a width kept for Comment is none); in a window too
// narrow for them they narrow as any column does and the rows still fill
// the table.
void keptWidthTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable();
  const int wide = roomAt(*table, 1600);
  fitParameterColumns(table.get(), wide, -1, false);
  const int name = width(*table, Name) + 50;
  const int min = width(*table, Min) + 20;
  std::vector<int> kept(static_cast<std::size_t>(Count), 0);
  kept[static_cast<std::size_t>(Name)] = name;
  kept[static_cast<std::size_t>(Min)] = min;
  kept[static_cast<std::size_t>(Value)] = 40;
  kept[static_cast<std::size_t>(Comment)] = 30;
  fitParameterColumns(table.get(), wide, -1, false, kept);
  CHECK(width(*table, Name) == name);
  CHECK(width(*table, Min) == min);
  CHECK(width(*table, Value) == 40);
  CHECK(width(*table, Comment) > 30);
  CHECK(fills(table.get(), wide, __LINE__));
  // Before the first show: the room the kept widths want, Name's 50 more.
  kept[static_cast<std::size_t>(Value)] = 0;
  kept[static_cast<std::size_t>(Min)] = 0;
  CHECK(wantedParameterColumnsWidth(table.get(), -1, kept) == wantedParameterColumnsWidth(table.get(), -1) + 50);
  kept[static_cast<std::size_t>(Value)] = 40;
  kept[static_cast<std::size_t>(Min)] = min;
  fitParameterColumns(table.get(), 900, -1, false, kept);
  CHECK(width(*table, Min) < min);
  CHECK(fills(table.get(), 900, __LINE__));
  for (const int column : {Name, Unit, Expression, Comment, Max, Step, Strict, Slider}) {
    CHECK(shownWhole(*table, column, false));
  }
  // Too narrow for all, the slider and the limits hidden, a dragged one
  // too (mitcad#6031); shown again in a wide window at its dragged width.
  fitParameterColumns(table.get(), 300, -1, false, kept);
  CHECK(table->header()->isSectionHidden(Min));
  CHECK(table->header()->isSectionHidden(Slider));
  fitParameterColumns(table.get(), wide, -1, false, kept);
  CHECK(!table->header()->isSectionHidden(Min));
  CHECK(width(*table, Min) == min);
  CHECK(width(*table, Name) == name);
  CHECK(fills(table.get(), wide, __LINE__));
  // No kept widths: as before.
  const std::unique_ptr<QTreeWidget> plain = parameterTable();
  fitParameterColumns(plain.get(), wide, -1, false);
  fitParameterColumns(table.get(), wide, -1, false, std::vector<int>(static_cast<std::size_t>(Count), 0));
  for (int column = 0; column < Count; ++column) {
    CHECK(width(*table, column) == width(*plain, column));
  }
}

// A driven dimension of a linked projection (mitcad#5756): the linked
// design's parameter beside its local name counts in Name's width, so at
// the default width the name and the text beside it are whole; in a narrow
// window every header keeps its room and the rows fill the table, Name
// still whole while Expression and Comment can give room (mitcad#5632),
// narrowed only after them (the text beside it then cut, whole in the
// tooltip).
void sourceTextTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable();
  auto* models = new QTreeWidgetItem(table.get(), QStringList{QStringLiteral("Model Parameters")});
  auto* measured = new QTreeWidgetItem(models);
  measured->setText(Name, QStringLiteral("d1"));
  measured->setText(Unit, QStringLiteral("mm"));
  measured->setText(Expression, QStringLiteral("30"));
  measured->setText(Value, QStringLiteral("30"));
  const QString source = QStringLiteral("from Tube_Outer_Diameter_Common");
  measured->setData(Name, kParameterSourceRole, source);
  const QFontMetrics metrics(table->font());
  const int names = widestCellText(table.get(), Name);
  const int whole = 2 * table->indentation() + metrics.horizontalAdvance(QStringLiteral("d1")) +
                    parameterSourceGap(metrics) + metrics.horizontalAdvance(source);
  CHECK(names > whole);
  // Wide: whole, the Name column at most its own most.
  const int room = defaultRoom(*table);
  fitParameterColumns(table.get(), room, -1, false);
  CHECK(width(*table, Name) >= std::min(names, 260));
  CHECK(fills(table.get(), room, __LINE__));
  // Narrow: every header keeps its room, the rows fill the table.
  for (const int narrow : {1040, 900}) {
    fitParameterColumns(table.get(), narrow, -1, false);
    for (const int column : {Name, Unit, Expression, Value, Comment, Min, Max, Step, Strict, Slider}) {
      CHECK(shownWhole(*table, column, false));
    }
    CHECK(fills(table.get(), narrow, __LINE__));
  }
  fitParameterColumns(table.get(), 1040, -1, false);
  CHECK(width(*table, Name) >= std::min(names, 260));
}

// Rows like the look review's design (mitcad#5632): long lookup formulas
// ending in their parameter's name and comments of many lengths, in a
// group two levels deep, at the look run's wide window (1600 px), the
// dialog's default width and its least (1059 px). Every name is whole at
// every width; in the wide window every formula and every comment is
// whole too; at the default and the least width Expression and Comment
// share the room left beside Name, both readable.
std::unique_ptr<QTreeWidget> lookupTable() {
  auto table = parameterTable(QStringLiteral("3"));
  auto* group = new QTreeWidgetItem(table.get(), QStringList{QStringLiteral("User Parameters")});
  auto* system = new QTreeWidgetItem(group, QStringList{QStringLiteral("System")});
  const QStringList names{QStringLiteral("Socket_Bottom"), QStringLiteral("Socket_Vertical"),
                          QStringLiteral("Magnet_Depth"), QStringLiteral("Lip_Top"), QStringLiteral("Gap")};
  const QStringList comments{QStringLiteral("Baseplate socket: the 45 degree chamfer at the bottom"),
                             QStringLiteral("Baseplate socket: the straight part"), QStringLiteral("Magnet hole depth"),
                             QStringLiteral("Stacking lip: the 45 degree part up to its peak"),
                             QStringLiteral("How far the sockets' cut reaches past the top and the bottom")};
  for (int i = 0; i < names.size(); ++i) {
    auto* row = new QTreeWidgetItem(system);
    row->setText(Name, names[i]);
    row->setText(Unit, QStringLiteral("mm"));
    row->setText(Expression, QStringLiteral("XLOOKUP(System; Grid_Systems; Grid_Systems.%1)").arg(names[i]));
    row->setText(Value, QStringLiteral("2.15"));
    row->setText(Comment, comments[i]);
    row->setCheckState(Strict, Qt::Unchecked);
  }
  // The base table's rows: short names, short formulas and comments.
  for (QTreeWidgetItemIterator it(table.get()); *it != nullptr; ++it) {
    if ((*it)->text(Name).startsWith(QStringLiteral("Socket_Vertical")) && (*it)->parent() != system) {
      (*it)->setText(Name, QStringLiteral("Pad_%1").arg((*it)->parent()->indexOfChild(*it)));
      (*it)->setText(Comment, QStringLiteral("No padding"));
    }
  }
  return table;
}

void lookupLookTests() {
  const std::unique_ptr<QTreeWidget> table = lookupTable();
  const QHeaderView* header = table->header();
  const int names = widestCellText(table.get(), Name);
  const int formulas = std::max(headerLabelWidth(header, Expression, false), widestAlignedText(table.get(), Expression));
  const int comments = std::max(headerLabelWidth(header, Comment, false), widestCellText(table.get(), Comment));
  // The deepest name with its indentation.
  CHECK(names > 3 * table->indentation() +
                    QFontMetrics(table->font()).horizontalAdvance(QStringLiteral("Socket_Vertical")));
  for (const int dialogWidth : {1600, kParametersDialogWidth, 1059}) {
    const int room = roomAt(*table, dialogWidth);
    fitParameterColumns(table.get(), room, -1, false);
    CHECK(width(*table, Name) >= names);
    for (const int column : {Name, Unit, Expression, Value, Comment, Min, Max, Step, Strict, Slider}) {
      CHECK(labelWhole(*table, column, false));
    }
    CHECK(fills(table.get(), room, __LINE__));
    CHECK(sharedFairly(table.get(), room, __LINE__));
    CHECK(width(*table, Expression) <= formulas);
    CHECK(width(*table, Comment) >= kCommentReadable);
    CHECK(width(*table, Expression) >= kCommentReadable);
    if (dialogWidth == 1600) {
      // Wide: no most cuts the formulas while Comment has room.
      CHECK(width(*table, Expression) == formulas);
      CHECK(width(*table, Comment) >= comments);
    }
    if (width(*table, Name) < names || width(*table, Comment) < kCommentReadable ||
        width(*table, Expression) < kCommentReadable) {
      printWidths(table.get(), room, __LINE__);
    }
  }
}

// The Gridfinity Baseplate's parameters (mitcad#6031) as Edit Parameters
// shows them, read from the library's design
// (tools/libraries/gridfinity/gridfinity-baseplate.json, the design the
// Gridfinity look opens): the sections Published, User Parameters and
// Model Parameters, the user parameters in their groups (a group row with
// its folder icon), the published ones under Published too, each row's
// unit as the Unit column says it, a literal in its unit without the unit
// (`0` of `0 mm`), the comments, Strict's check box, and a slider on a
// parameter with a minimum and a maximum; the tree's indentation. Its user
// parameters' names in `names`; nothing when the design is not read.
std::unique_ptr<QTreeWidget> gridfinityTable(QStringList* names) {
  QFile file(QStringLiteral(MITCAD_TEST_GRIDFINITY_BASEPLATE));
  if (!file.open(QIODevice::ReadOnly)) {
    std::fprintf(stderr, "parameter_columns.cpp: cannot read %s\n", MITCAD_TEST_GRIDFINITY_BASEPLATE);
    return nullptr;
  }
  const QJsonArray commands = QJsonDocument::fromJson(file.readAll()).array();
  auto table = emptyParameterTable();
  table->setIndentation(panel::kTreeIndentation);
  QStringList publishedGroups;
  for (const QJsonValue& value : commands) {
    const QJsonObject command = value.toObject();
    if (command.value(QStringLiteral("cmd")).toString() == QStringLiteral("set_parameter_group_properties") &&
        command.value(QStringLiteral("published")).toBool()) {
      publishedGroups << command.value(QStringLiteral("group")).toString();
    }
  }
  auto* published = new QTreeWidgetItem(table.get(), QStringList{QStringLiteral("Published")});
  auto* users = new QTreeWidgetItem(table.get(), QStringList{QStringLiteral("User Parameters")});
  new QTreeWidgetItem(table.get(), QStringList{QStringLiteral("Model Parameters")});
  QPixmap folder(16, 16);
  folder.fill(QColor(120, 120, 120));
  QHash<QString, QTreeWidgetItem*> groups;
  const auto groupRow = [&](const QString& path) {
    QTreeWidgetItem* parent = users;
    QString sofar;
    for (const QString& leaf : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
      sofar = sofar.isEmpty() ? leaf : sofar + QLatin1Char('/') + leaf;
      QTreeWidgetItem*& row = groups[sofar];
      if (row == nullptr) {
        row = new QTreeWidgetItem(parent, QStringList{leaf});
        row->setIcon(Name, QIcon(folder));
        row->setFirstColumnSpanned(true);
      }
      parent = row;
    }
    return parent;
  };
  const QRegularExpression literal(QStringLiteral("^(-?[0-9.]+) mm$"));
  const auto addRow = [&](QTreeWidgetItem* parent, const QJsonObject& parameter) {
    auto* row = new QTreeWidgetItem(parent);
    const QString unit = parameter.value(QStringLiteral("unit")).toString();
    const bool text = unit == QStringLiteral("Text");
    QString expression = parameter.value(QStringLiteral("expression")).toString();
    const QRegularExpressionMatch number = literal.match(expression);
    if (number.hasMatch()) {
      expression = number.captured(1);
    }
    row->setText(Name, parameter.value(QStringLiteral("name")).toString());
    row->setText(Unit, unit.isEmpty() ? QStringLiteral("Number") : unit);
    row->setText(Expression, expression);
    row->setText(Value, text ? expression.mid(1, expression.size() - 2) : QStringLiteral("2.15"));
    row->setText(Comment, parameter.value(QStringLiteral("comment")).toString());
    row->setCheckState(Favorite, Qt::Unchecked);
    if (!text) {
      row->setCheckState(Strict, Qt::Unchecked);
    }
    const bool limited = parameter.contains(QStringLiteral("min")) && parameter.contains(QStringLiteral("max"));
    row->setText(Min, parameter.value(QStringLiteral("min")).toString());
    row->setText(Max, parameter.value(QStringLiteral("max")).toString());
    row->setText(Step, parameter.value(QStringLiteral("step")).toString());
    if (limited) {
      table->setItemWidget(row, Slider, new QSlider(Qt::Horizontal));
    }
  };
  for (const QJsonValue& value : commands) {
    const QJsonObject command = value.toObject();
    if (command.value(QStringLiteral("cmd")).toString() != QStringLiteral("add_parameter")) {
      continue;
    }
    const QString group = command.value(QStringLiteral("group")).toString();
    addRow(groupRow(group), command);
    for (const QString& shared : std::as_const(publishedGroups)) {
      if (group == shared || group.startsWith(shared + QLatin1Char('/'))) {
        addRow(published, command);
        break;
      }
    }
    *names << command.value(QStringLiteral("name")).toString();
  }
  return table;
}

// The depth of `item` in `table`, as the tree indents it: one step for the
// root's decoration, one for each parent.
int depthOf(const QTreeWidget& table, const QTreeWidgetItem* item) {
  int depth = table.rootIsDecorated() ? 1 : 0;
  for (const QTreeWidgetItem* parent = item->parent(); parent != nullptr; parent = parent->parent()) {
    ++depth;
  }
  return depth;
}

// Whether the Name cell of `item` shows its name whole: the text within
// the cell's room after the row's indentation and the style's text margins.
bool nameWhole(const QTreeWidget& table, const QTreeWidgetItem* item) {
  const int margin = table.style()->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, &table) + 1;
  const int room = width(table, Name) - depthOf(table, item) * table.indentation() - 2 * margin;
  const QString name = item->text(Name);
  return QFontMetrics(table.font()).elidedText(name, Qt::ElideRight, room) == name;
}

// The Gridfinity Baseplate (mitcad#6031) at the dialog's least width
// (745 px, the look's narrow pictures), its default and the look's wide
// window: every user parameter's name whole, every shown header whole and
// the rows filling the table. At the least width the slider (and, when
// still short, the limits with Strict) are hidden, never the sorted column;
// at the default width nothing is hidden and Expression and Comment are
// readable; in the wide window every formula and comment is whole
// (mitcad#5632's result kept). A column hidden comes back in a wider
// window, also when the user dragged widths.
void gridfinityTests() {
  QStringList names;
  const std::unique_ptr<QTreeWidget> table = gridfinityTable(&names);
  CHECK(table != nullptr);
  if (table == nullptr) {
    return;
  }
  CHECK(names.size() > 30);
  CHECK(names.contains(QStringLiteral("Socket_Vertical")));
  QHeaderView* header = table->header();
  const int formulas =
      std::max(headerLabelWidth(header, Expression, false), widestAlignedText(table.get(), Expression));
  const int comments = std::max(headerLabelWidth(header, Comment, false), widestCellText(table.get(), Comment));
  for (const int dialogWidth : {745, kParametersDialogWidth, 1600}) {
    const int room = roomAt(*table, dialogWidth);
    fitParameterColumns(table.get(), room, -1, false);
    int cut = 0;
    for (QTreeWidgetItemIterator it(table.get()); *it != nullptr; ++it) {
      // A parameter's row (a group row may have a parameter's name).
      if ((*it)->childCount() == 0 && names.contains((*it)->text(Name)) && !nameWhole(*table, *it)) {
        std::fprintf(stderr, "parameter_columns.cpp:%d: at %d px the name %s is cut\n", __LINE__, dialogWidth,
                     qPrintable((*it)->text(Name)));
        ++cut;
      }
    }
    CHECK(cut == 0);
    CHECK(width(*table, Name) >= widestCellText(table.get(), Name));
    for (const int column : {Name, Unit, Expression, Value, Comment, Min, Max, Step, Strict, Slider}) {
      CHECK(shownWhole(*table, column, false));
    }
    for (const int column : {Name, Unit, Expression, Value, Comment, Favorite, Delete}) {
      CHECK(!header->isSectionHidden(column));
    }
    CHECK(fills(table.get(), room, __LINE__));
    if (dialogWidth == 745) {
      // The limits go only after the slider.
      CHECK(!header->isSectionHidden(Min) || header->isSectionHidden(Slider));
    } else {
      for (const int column : {Min, Max, Step, Strict, Slider}) {
        CHECK(!header->isSectionHidden(column));
      }
      CHECK(width(*table, Expression) >= kCommentReadable);
      CHECK(width(*table, Comment) >= kCommentReadable);
    }
    if (dialogWidth == 1600) {
      CHECK(width(*table, Expression) == formulas);
      CHECK(width(*table, Comment) >= comments);
    }
    if (cut > 0) {
      printWidths(table.get(), room, __LINE__);
    }
  }
  // Sorted by the slider: it stays, the names still whole.
  const int narrow = roomAt(*table, 745);
  fitParameterColumns(table.get(), narrow, Slider, false);
  CHECK(!header->isSectionHidden(Slider));
  CHECK(width(*table, Name) >= widestCellText(table.get(), Name));
  CHECK(fills(table.get(), narrow, __LINE__));
  // Widths the user dragged: what the fitting hid in a window too narrow
  // for all comes back in the wide window.
  fitParameterColumns(table.get(), 300, -1, false);
  CHECK(header->isSectionHidden(Slider));
  CHECK(header->isSectionHidden(Min));
  const int wide = roomAt(*table, 1600);
  fitParameterColumns(table.get(), wide, -1, true);
  for (const int column : {Min, Max, Step, Strict, Slider}) {
    CHECK(!header->isSectionHidden(column));
    CHECK(labelWhole(*table, column, false));
  }
  CHECK(fills(table.get(), wide, __LINE__));
}

// The widths alone (mitcad#5632), with the look review's columns: all
// wanted when they fit, Comment taking the rest; short of room the slider
// gives first, then Expression and Comment share what is left beside the
// whole Name, and Name narrows only when both are at their least.
void shareTests() {
  // Name, Unit, Expression, Value, Comment, Favorite, Min, Max, Step,
  // Strict, Slider, Delete: the short columns want 426 together, 396 at
  // their least.
  const std::vector<ColumnRoom> rooms{{148, 110}, {60, 60}, {390, 120}, {65, 65}, {375, 70}, {32, 32},
                                {30, 30},   {35, 35}, {34, 34},   {40, 40}, {100, 70}, {30, 30}};
  const auto at = [](const std::vector<int>& widths, int column) { return widths[static_cast<std::size_t>(column)]; };
  const auto sum = [](const std::vector<int>& widths) {
    int total = 0;
    for (const int width : widths) {
      total += width;
    }
    return total;
  };
  // Wide: every column its wanted width, Comment the rest.
  std::vector<int> widths = shareParameterRooms(1560, rooms);
  CHECK(at(widths, Expression) == 390);
  CHECK(at(widths, Comment) == 375 + 1560 - 1339);
  CHECK(at(widths, Slider) == 100);
  CHECK(sum(widths) == 1560);
  // 14 px short: only the slider narrows.
  widths = shareParameterRooms(1325, rooms);
  CHECK(at(widths, Slider) == 86);
  CHECK(at(widths, Expression) == 390);
  CHECK(at(widths, Comment) == 375);
  CHECK(sum(widths) == 1325);
  // The slider at its least: Comment whole, Expression the rest.
  widths = shareParameterRooms(1300, rooms);
  CHECK(at(widths, Slider) == 70);
  CHECK(at(widths, Name) == 148);
  CHECK(at(widths, Comment) == 375);
  CHECK(at(widths, Expression) == 1300 - 396 - 148 - 375);
  // The default and the least width: an equal share, Name whole.
  widths = shareParameterRooms(1160, rooms);
  CHECK(at(widths, Name) == 148);
  CHECK(at(widths, Expression) == 308);
  CHECK(at(widths, Comment) == 308);
  widths = shareParameterRooms(1020, rooms);
  CHECK(at(widths, Name) == 148);
  CHECK(at(widths, Expression) == 238);
  CHECK(at(widths, Comment) == 238);
  CHECK(sum(widths) == 1020);
  // A short formula whole, Comment the rest of the share.
  std::vector<ColumnRoom> shortFormula = rooms;
  shortFormula[static_cast<std::size_t>(Expression)] = ColumnRoom{200, 120};
  widths = shareParameterRooms(1020, shortFormula);
  CHECK(at(widths, Expression) == 200);
  CHECK(at(widths, Comment) == 276);
  // Both at their least: Name narrows, never below its least.
  widths = shareParameterRooms(720, rooms);
  CHECK(at(widths, Expression) == 120);
  CHECK(at(widths, Comment) == 70);
  CHECK(at(widths, Name) == 720 - 396 - 190);
  CHECK(sum(widths) == 720);
  widths = shareParameterRooms(600, rooms);
  CHECK(at(widths, Name) == 110);
  CHECK(sum(widths) == 396 + 110 + 190);
  // With the slider hidden at stage 1 and the limits with Strict at 2
  // (mitcad#6031): the same while Name is whole beside the others.
  std::vector<int> stages(static_cast<std::size_t>(Count), 0);
  stages[static_cast<std::size_t>(Slider)] = 1;
  for (const int column : {Min, Max, Step, Strict}) {
    stages[static_cast<std::size_t>(column)] = 2;
  }
  CHECK(shareParameterRooms(1560, rooms, stages) == shareParameterRooms(1560, rooms));
  CHECK(shareParameterRooms(1020, rooms, stages) == shareParameterRooms(1020, rooms));
  // Name would narrow: the slider is hidden first, Name whole, Expression
  // and Comment sharing the rest.
  widths = shareParameterRooms(720, rooms, stages);
  CHECK(at(widths, Slider) == 0);
  CHECK(at(widths, Min) == 30);
  CHECK(at(widths, Strict) == 40);
  CHECK(at(widths, Name) == 148);
  CHECK(at(widths, Expression) == 123);
  CHECK(at(widths, Comment) == 123);
  CHECK(sum(widths) == 720);
  // Then the limits with Strict.
  widths = shareParameterRooms(600, rooms, stages);
  for (const int column : {Min, Max, Step, Strict, Slider}) {
    CHECK(at(widths, column) == 0);
  }
  CHECK(at(widths, Name) == 148);
  CHECK(at(widths, Unit) == 60);
  CHECK(at(widths, Expression) == 132);
  CHECK(at(widths, Comment) == 133);
  CHECK(sum(widths) == 600);
  // All hidden and the others at their least: only now Name narrows,
  // never below its least.
  widths = shareParameterRooms(500, rooms, stages);
  CHECK(at(widths, Slider) == 0);
  CHECK(at(widths, Min) == 0);
  CHECK(at(widths, Expression) == 120);
  CHECK(at(widths, Comment) == 70);
  CHECK(at(widths, Name) == 500 - 377);
  CHECK(sum(widths) == 500);
  widths = shareParameterRooms(450, rooms, stages);
  CHECK(at(widths, Name) == 110);
  CHECK(sum(widths) == 377 + 110);
}

// The widths alone: wanted when they fit, the free column takes the rest;
// narrowed in proportion to how far each can go; each at its least when
// even those do not fit.
void fitTests() {
  const std::vector<ColumnRoom> columns{{100, 50}, {40, 40}, {60, 30}, {80, 20}};
  CHECK((fitColumnRooms(400, columns, 1) == std::vector<int>{100, 160, 60, 80}));
  CHECK((fitColumnRooms(280, columns, 1) == std::vector<int>{100, 40, 60, 80}));
  // 40 missing of a slack of 140 (50, 30 and the free column's 60): the
  // others give in proportion, the free column takes what is left.
  const std::vector<int> narrowed = fitColumnRooms(240, columns, 3);
  CHECK(narrowed[0] == 100 - 50 * 40 / 140);
  CHECK(narrowed[1] == 40);
  CHECK(narrowed[2] == 60 - 30 * 40 / 140);
  CHECK(narrowed[0] + narrowed[1] + narrowed[2] + narrowed[3] == 240);
  CHECK((fitColumnRooms(100, columns, 3) == std::vector<int>{50, 40, 30, 20}));
  // A least above the wanted width counts as wanted.
  CHECK((fitColumnRooms(10, std::vector<ColumnRoom>{{10, 30}}, 0) == std::vector<int>{30}));
}

int parameterColumnsTests() {
  failures = 0;
  fitTests();
  alignedTextTests();
  defaultSizeTests();
  longFormulaTests();
  narrowTests();
  sortedTests();
  userWidthTests();
  sourceTextTests();
  shareTests();
  lookupLookTests();
  gridfinityTests();
  keptWidthTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(parameterColumnsTests);
