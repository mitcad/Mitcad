// SPDX-License-Identifier: MIT
// Edit Parameters' columns (browser/ParameterColumns, mitcad#5572): at the
// dialog's default width the Comment header is whole and Comment is wider
// than each numeric column, which are as wide as their header and values
// need; every header keeps its room in a narrower window, a cut label ends
// in "…", the rows fill the table without a sideways scroll, and widths
// the user dragged stay with Comment following them. Name, Expression and
// Value are as wide as their longest text (mitcad#5632): the lookup
// formulas whole and Comment readable at the default width, and the delete
// buttons' column as wide as its header's icon.
#include "UnitTests.hpp"
#include "browser/ParameterColumns.hpp"

#include <algorithm>
#include <cstdio>
#include <initializer_list>
#include <memory>
#include <vector>

#include <QColor>
#include <QFont>
#include <QFontMetrics>
#include <QHeaderView>
#include <QIcon>
#include <QPixmap>
#include <QRect>
#include <QSlider>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionHeader>
#include <QTreeWidget>
#include <QTreeWidgetItem>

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

// The table as Edit Parameters makes it: its headers (the published star
// and the delete buttons' header icons), sortable, and rows like those of
// the design the look review showed: lookup formulas `expression` and long
// comments, two parameters with limits and a slider.
std::unique_ptr<QTreeWidget> parameterTable(const QString& expression = kLookup) {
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

// The rows' room at the dialog's default width: the dialog's and the tab
// page's layout margins, the tab's frame and the table's, and a vertical
// scroll bar (the design has more rows than the dialog shows).
int defaultRoom(const QTreeWidget& table) {
  const QStyle* style = table.style();
  const int margins =
      style->pixelMetric(QStyle::PM_LayoutLeftMargin) + style->pixelMetric(QStyle::PM_LayoutRightMargin);
  const int frame = style->pixelMetric(QStyle::PM_DefaultFrameWidth);
  const int scrollBar = style->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, &table);
  return kParametersDialogWidth - 2 * margins - 2 * frame - 2 * table.frameWidth() - scrollBar;
}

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

// At the default width (mitcad#5632): every column has the width it
// wants, so Name, Expression and Value are as wide as their longest text
// and no wider, the formulas whole; Comment has at least the width it
// wants, readable; the delete buttons' column its header icon's room.
void longestTextTests(QTreeWidget* table, int room) {
  const int wanted = wantedParameterColumnsWidth(table, -1);
  CHECK(wanted <= room);
  if (wanted > room) {
    std::fprintf(stderr, "parameter_columns.cpp:%d: the columns want %d of %d\n", __LINE__, wanted, room);
    printWidths(table, room, __LINE__);
  }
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
  CHECK(width(*table, Comment) >= kParametersCommentWanted);
  CHECK(width(*table, Delete) >= headerLabelWidth(header, Delete, false));
  CHECK(width(*table, Delete) <= std::max(30, headerLabelWidth(header, Delete, false)));
}

// The look review's long lookup formulas (mitcad#5632) at the default
// width, at the look script's wide window and narrower: Expression is the
// widest column but Comment, wider than Name and each short column, and
// every header keeps its room.
void longFormulaTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable(kLongLookup);
  for (const int room : {defaultRoom(*table), 1040, 900}) {
    fitParameterColumns(table.get(), room, -1, false);
    for (const int column : {Name, Unit, Value, Min, Max, Step, Strict, Slider, Delete}) {
      CHECK(width(*table, Expression) > width(*table, column));
    }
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
      CHECK(labelWhole(*table, column, false));
    }
    CHECK(fills(table.get(), room, __LINE__));
    for (const int column : {Min, Max, Step, Strict}) {
      CHECK(width(*table, Comment) > width(*table, column));
    }
  }
  // Too narrow for all: each column at its least, Comment its header's
  // room, the table scrolls sideways.
  fitParameterColumns(table.get(), 300, -1, false);
  CHECK(labelWhole(*table, Comment, false));
  CHECK(width(*table, Comment) == headerLabelWidth(table->header(), Comment, false));
  CHECK(total(*table) > 300);
}

// Sorted by Comment: its header keeps the sort indicator's room too.
void sortedTests() {
  const std::unique_ptr<QTreeWidget> table = parameterTable();
  fitParameterColumns(table.get(), 900, Comment, false);
  CHECK(labelWhole(*table, Comment, true));
  CHECK(width(*table, Comment) >= headerLabelWidth(table->header(), Comment, true));
  fitParameterColumns(table.get(), 300, Min, false);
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

// The widths alone: wanted when they fit, the free column takes the rest;
// narrowed in proportion to how far each can go; each at its least when
// even those do not fit.
// A driven dimension of a linked projection (mitcad#5756): the linked
// design's parameter beside its local name counts in Name's width, so at
// the default width the name and the text beside it are whole; in a narrow
// window every header keeps its room and the rows fill the table, Name
// narrowed (the text beside it then cut, whole in the tooltip).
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
      CHECK(labelWhole(*table, column, false));
    }
    CHECK(fills(table.get(), narrow, __LINE__));
  }
}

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
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(parameterColumnsTests);
