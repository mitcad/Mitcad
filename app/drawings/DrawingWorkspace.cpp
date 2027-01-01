// SPDX-License-Identifier: MIT
#include "DrawingWorkspace.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <functional>
#include <iterator>
#include <memory>
#include <optional>
#include <tuple>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QCheckBox>
#include <QClipboard>
#include <QSignalBlocker>
#include <QComboBox>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QIcon>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QDoubleSpinBox>
#include <QEvent>
#include <QFile>
#include <QFileInfo>
#include <QButtonGroup>
#include <QFormLayout>
#include <QFrame>
#include <QGuiApplication>
#include <QGridLayout>
#include <QHash>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QItemSelectionModel>
#include <QJsonArray>
#include <QJsonDocument>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QMenu>
#include <QMimeData>
#include <QMouseEvent>
#include <QPainter>
#include <QPixmap>
#include <QPlainTextEdit>
#include <QPointer>
#include <QPushButton>
#include <QScopedValueRollback>
#include <QScreen>
#include <QScrollArea>
#include <QScrollBar>
#include <QSet>
#include <QSettings>
#include <QSizePolicy>
#include <QSpinBox>
#include <QStyle>
#include <QStyleOption>
#include <QStyleOptionViewItem>
#include <QTabBar>
#include <QTextDocument>
#include <QTimer>
#include <QToolButton>
#include <QtMath>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QWheelEvent>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../browser/DocumentHost.hpp"
#include "../files/Print3d.hpp"
#include "../files/StartPage.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/CommandDockWidth.hpp"
#include "../framework/Icons.hpp"
#include "../framework/LengthField.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/Numbers.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/SheetStockFields.hpp"
#include "../framework/Theme.hpp"
#include "../view/AnnotationDialogs.hpp"
#include "../view/VersionWatermark.hpp"
#include "AssemblyInstructions.hpp"
#include "DraftLayerList.hpp"
#include "DrawingPreferences.hpp"
#include "MoveToSheet.hpp"
#include "PaperUnits.hpp"
#include "../agent/PrivateMark.hpp"
#include "DrawingSheetView.hpp"
#include "ParameterInsert.hpp"
#include "SheetDrawnPicks.hpp"
#include "SheetSizeRows.hpp"
#include "StaleView.hpp"
#include "ViewName.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/UserText.hpp"
#include "../framework/MessageLog.hpp"
#include "DraftCommandLine.hpp"
#include "DraftImages.hpp"
#include "DraftSnapToggles.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad::drawings {
namespace {

// The width of the panel beside the sheet, pixels: dragged by its edge
// between these, remembered in the settings (mitcad#1692); 280 until it
// is dragged (mitcad#5543: the drafting panel's lists whole, with no
// sideways scroll bar at either width).
constexpr int kPanelMinWidth = 230;
constexpr int kPanelDefaultWidth = 280;
constexpr int kPanelMaxWidth = 640;
const char* const kPanelWidthKey = "drawings/panelWidth";
// A bar button of a tool kept apart (DrawingToolDef::spacedApart).
const char* const kSpacedApartProperty = "mitcadSpacedApart";

// The names of the drawing's jobs (DocumentHost::queryInJob): a sheet whose
// views the kernel projects, and what the picks on its views need.
QString sheetJob() { return QStringLiteral("drawing sheet"); }
QString picksJob() { return QStringLiteral("drawing picks"); }

// The rows a base view's open Shows list has in sight at most before it
// scrolls (mitcad#1692; fewer when the panel has no room for them,
// mitcad#2498), and at least.
constexpr int kShowsMinRows = 3;
constexpr int kShowsMaxRows = 14;

// The panel's edge toward the sheet (mitcad#1692): a strip along its left
// side with the resize cursor, painted by nothing (the panel's margin is
// under it). A drag to the left widens the panel; `dragged` gets each
// width on the way, `chosen` the one it is let go at.
class PanelEdgeGrip : public QWidget {
public:
  static constexpr int kWidth = 6;

  PanelEdgeGrip(QWidget* panel, std::function<void(int)> dragged, std::function<void(int)> chosen)
      : QWidget(panel), m_dragged(std::move(dragged)), m_chosen(std::move(chosen)) {
    setObjectName(QStringLiteral("drawingPanelEdge"));
    setAttribute(Qt::WA_NoSystemBackground);
    setFocusPolicy(Qt::NoFocus);
    setCursor(Qt::SizeHorCursor);
    panel->installEventFilter(this);
    place();
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == parentWidget() && (event->type() == QEvent::Resize || event->type() == QEvent::Show)) {
      place();
    }
    return false;
  }

  void mousePressEvent(QMouseEvent* event) override {
    if (event->button() != Qt::LeftButton) {
      event->ignore();
      return;
    }
    m_dragging = true;
    m_startX = event->globalPosition().x();
    m_startWidth = parentWidget()->width();
    m_width = m_startWidth;
    event->accept();
  }

  void mouseMoveEvent(QMouseEvent* event) override {
    if (!m_dragging) {
      event->ignore();
      return;
    }
    const int moved = static_cast<int>(std::lround(event->globalPosition().x() - m_startX));
    const int width = std::clamp(m_startWidth - moved, kPanelMinWidth, kPanelMaxWidth);
    if (width != m_width) {
      m_width = width;
      m_dragged(width);
    }
    event->accept();
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (!m_dragging) {
      event->ignore();
      return;
    }
    m_dragging = false;
    m_chosen(m_width);
    event->accept();
  }

private:
  void place() {
    setGeometry(0, 0, kWidth, parentWidget()->height());
    raise();
  }

  std::function<void(int)> m_dragged;
  std::function<void(int)> m_chosen;
  bool m_dragging = false;
  qreal m_startX = 0;
  int m_startWidth = 0;
  int m_width = 0;
};

// A press on a text field of the panel gives it the keyboard (mitcad#1841),
// as the system's click does: also where the press does not come from the
// system (Qt gives a click's focus only for those; the UI tests' driver
// sends its own presses), so that what is typed next goes into the field
// and never to the drawing's or the window's single-key shortcuts (Shift+E
// and the command search's S took a title block field's text on Windows).
// fillPanel builds the fields again on every selection: they are watched
// as they come into the panel.
class PanelFieldFocus : public QObject {
public:
  explicit PanelFieldFocus(QWidget* panel) : QObject(panel), m_panel(panel) {
    panel->installEventFilter(this);
    watchFields();
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_panel) {
      if (event->type() == QEvent::ChildAdded || event->type() == QEvent::LayoutRequest) {
        watchFields();
      }
      return false;
    }
    if (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonDblClick) {
      // A line edit, or a box of lines whose viewport takes the press (a
      // hole callout's own texts, mitcad#2054).
      QWidget* field = qobject_cast<QLineEdit*>(watched);
      if (field == nullptr) {
        field = qobject_cast<QPlainTextEdit*>(watched->parent());
      }
      if (field != nullptr && field->isEnabled() && !field->hasFocus() &&
          (field->focusPolicy() & Qt::ClickFocus) != 0 && m_panel->isAncestorOf(field)) {
        field->setFocus(Qt::MouseFocusReason);
        // A spin box's or a combo box's line edit: the box's name.
        const QWidget* named = field;
        while ((named->objectName().isEmpty() || named->objectName().startsWith(QLatin1String("qt_"))) &&
               named->parentWidget() != nullptr && named->parentWidget() != m_panel) {
          named = named->parentWidget();
        }
        qDebug().noquote() << QStringLiteral("Drawing panel %1 takes the keyboard (click)").arg(named->objectName());
      }
    }
    return false;
  }

private:
  // Every line edit of the panel, a spin box's and an editable combo
  // box's too (installing again on one already watched keeps one filter).
  void watchFields() {
    const QList<QLineEdit*> fields = m_panel->findChildren<QLineEdit*>();
    for (QLineEdit* field : fields) {
      field->installEventFilter(this);
    }
    const QList<QPlainTextEdit*> boxes = m_panel->findChildren<QPlainTextEdit*>();
    for (QPlainTextEdit* box : boxes) {
      box->viewport()->installEventFilter(this);
    }
  }

  QWidget* m_panel;
};

// An order list as high as its rows (a few at most, more scroll), worked
// out each time the layout asks, with the font and style it has then: a
// height fixed once left the list taller than the row the panel's layout
// gave it, which cut its last row off (a table's Column Order, mitcad#4758).
class RowsList : public QListWidget {
public:
  explicit RowsList(int rows) : m_rows(rows) {
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    // A panel list never scrolls sideways (mitcad#5543): a long row is
    // elided.
    setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    setTextElideMode(Qt::ElideRight);
  }

  QSize sizeHint() const override { return {QListWidget::sizeHint().width(), rowsHeight()}; }
  QSize minimumSizeHint() const override { return {QListWidget::minimumSizeHint().width(), rowsHeight()}; }

  int rowsHeight() const {
    const int row = count() > 0 ? sizeHintForRow(0) : fontMetrics().height();
    return row * m_rows + 2 * frameWidth();
  }

private:
  int m_rows;
};

// The height the panel's form needs at the width it has: what its rows ask
// there (word-wrapped texts take more lines the narrower they are), its
// rows' least heights without word-wrapped ones (mitcad#4758).
int formNeed(const QFormLayout* form) {
  const int width = form->geometry().width();
  return form->hasHeightForWidth() && width > 0 ? form->heightForWidth(width) : form->minimumSize().height();
}

// Where the first shown row after a form's row starts in its page (the
// top of its label or field), "none" after its last one (mitcad#4968).
QString formRowTopAfter(const QFormLayout* form, int row) {
  for (int next = row + 1; next < form->rowCount(); ++next) {
    if (!form->isRowVisible(next)) {
      continue;
    }
    int top = -1;
    for (const QFormLayout::ItemRole role :
         {QFormLayout::LabelRole, QFormLayout::FieldRole, QFormLayout::SpanningRole}) {
      const QLayoutItem* item = form->itemAt(next, role);
      if (item != nullptr && !item->isEmpty()) {
        top = top < 0 ? item->geometry().top() : std::min(top, item->geometry().top());
      }
    }
    if (top >= 0) {
      return QString::number(top);
    }
  }
  return QStringLiteral("none");
}

// The panel's form, which leaves its least width to the panel (its fields
// take the panel's width, the narrow one's too, and the fields' own least
// width is 1 px), so that the column holding it gives it the height it
// needs at the width it gets (mitcad#4758). A vertical box layout gives a
// word-wrapped layout the height it needs at the layout's least width,
// even when it is laid out narrower: the narrow panel's form, 194 px wide,
// got 765 px where its rows need 901 (its wrapped texts take more lines
// there), the page's stretch under it got the rest, and the form took the
// missing height from its rows, a table's Column Order the first: the row
// after it lay over its last 20 px.
//
// Its rows are worked out for the width it is laid out at (mitcad#4968).
// QFormLayout keeps one set of row heights but takes it as worked out for
// two widths: the last width its height was asked at, and the width of its
// size hint. The scroll area asks the fields' size hint, which asks the
// form's height at its size hint's width (wider than the narrow panel):
// that replaced the rows of the panel's width with the wider width's rows,
// while the form still took them as the panel's. When the page then grew
// (608 to 901 px on a table's first fill), the form was laid out with those
// rows: its word-wrapped texts one or two lines high (17 and 34 px of the
// 85 and 170 they need), the rest of its height empty under its last row,
// and after the next fill everything under the texts moved down. Asked at
// another width first, the form works its rows out again for the width it
// gets.
//
// No value is cut (mitcad#5501, docs/ui-conventions.md "A narrow form"):
// the form wraps long rows, so a field that does not fit beside the label
// column goes under its label and takes the row's width. Qt decides that by
// the field's minimum, so a drop-down's minimum is its longest choice and a
// text's its whole line (keepWhole), each with the spacing between a label
// and its field, which Qt leaves out of that test but takes from the field
// (as ReadableFieldBox). A label wider than the label column may be (45 %
// of the form, keepLabelColumn) and a text wider than the whole form wrap
// their words. The panel at 230 px showed its Drawing settings'
// drop-downs two letters wide beside Center Line Reach (mm), "The Design's"
// as "The De" and New Sections Only Along the Line cut.
class PanelForm : public QFormLayout {
public:
  PanelForm() { setRowWrapPolicy(QFormLayout::WrapLongRows); }

  // Called when the form was laid out again with new wraps and minimums,
  // after its layout pass (setGeometry): its rows are at new places then.
  std::function<void()> relaid;

  QSize minimumSize() const override { return {0, QFormLayout::minimumSize().height()}; }

  // A plain text label's width on one line (its own lines where it has
  // line breaks): 0 for a rich text, a picture or no text.
  static int lineWidth(const QLabel* label) {
    const QString text = label->text();
    if (text.isEmpty() || label->textFormat() == Qt::RichText ||
        (label->textFormat() != Qt::PlainText && Qt::mightBeRichText(text))) {
      return 0;
    }
    const QMargins margins = label->contentsMargins();
    return label->fontMetrics().size(0, text).width() + margins.left() + margins.right() +
           2 * (label->frameWidth() + label->margin()) + std::max(0, label->indent());
  }

  // The width a drop-down needs to show each of its choices whole.
  static int choicesWidth(const QComboBox* combo) { return combo->minimumSizeHint().width(); }

  void setGeometry(const QRect& rect) override {
    // The minimums and wraps for this width are set after the layout pass,
    // not inside it: a change there lays the page out again, and inside the
    // pass the scroll area's own layout (its bar shown or hidden, the page
    // 20 px wider or narrower) ran into this one again before it was done.
    // The form is then laid out once more with them (keepWhole gives the
    // same result the next time, so this ends).
    m_width = rect.width();
    if (!m_wholeQueued) {
      m_wholeQueued = true;
      QMetaObject::invokeMethod(
          this,
          [this] {
            m_wholeQueued = false;
            if (keepWhole(m_width)) {
              invalidate();
              activate();
              // Its rows moved after their places were given out.
              if (relaid) {
                relaid();
              }
            }
          },
          Qt::QueuedConnection);
    }
    // A rectangle it already has (and is not dirty for) is not laid out
    // again: its rows stay where they are.
    if (rect != geometry() && hasHeightForWidth()) {
      // Neither the width it gets nor its size hint's, the other width the
      // form takes as worked out.
      int other = rect.width() + 1;
      if (other == QFormLayout::sizeHint().width()) {
        ++other;
      }
      static_cast<void>(QFormLayout::heightForWidth(other));
    }
    QFormLayout::setGeometry(rect);
  }

private:
  // Set on a label whose words the form wraps, and the minimum width the
  // form gave a field: what a row's owner set itself is left as it is.
  static constexpr const char* kWrapped = "mitcadPanelFormWrapped";
  static constexpr const char* kMinimum = "mitcadPanelFormMinimum";
  // The width the form fixed a wrapped label at (0: none).
  static constexpr const char* kLabelWidth = "mitcadPanelFormLabelWidth";
  static constexpr int kLabelColumnMost = 220;
  // The width of the last layout pass, and whether keepWhole is queued for
  // it.
  int m_width = 0;
  bool m_wholeQueued = false;

  // The minimums and word wraps that keep every value whole at `width`;
  // whether one changed (the form is then laid out again, with the same
  // result the next time).
  bool keepWhole(int width) {
    if (width <= 0) {
      return false;
    }
    bool changed = false;
    const int spacing = std::max(0, horizontalSpacing());
    for (int row = 0; row < rowCount(); ++row) {
      for (const QFormLayout::ItemRole role : {QFormLayout::LabelRole, QFormLayout::FieldRole}) {
        const QLayoutItem* item = itemAt(row, role);
        QWidget* widget = item != nullptr ? item->widget() : nullptr;
        if (widget == nullptr) {
          continue;
        }
        if (auto* label = qobject_cast<QLabel*>(widget)) {
          const int line = lineWidth(label);
          // A label its owner wraps (a table's value) stays as it is.
          if (line <= 0 || (label->wordWrap() && !label->property(kWrapped).toBool())) {
            continue;
          }
          if (role == QFormLayout::LabelRole) {
            changed = keepLabelColumn(label, line, width) || changed;
            continue;
          }
          const bool wrap = line > width;
          if (label->wordWrap() != wrap) {
            label->setWordWrap(wrap);
            label->setProperty(kWrapped, wrap);
            changed = true;
          }
          const int whole = wrap ? 0 : std::max(line, label->minimumSizeHint().width()) + spacing;
          changed = setFieldMinimum(label, whole) || changed;
        } else if (const auto* combo = qobject_cast<QComboBox*>(widget); combo != nullptr && role == QFormLayout::FieldRole) {
          changed = setFieldMinimum(widget, choicesWidth(combo) + spacing) || changed;
        }
      }
    }
    return changed;
  }

  // The label column at most 45 % of the form's width and 220 px, as a
  // parameter form's (docs/ui-conventions.md "One label column for the
  // whole form"): a label wider than that wraps its words at exactly that
  // width, so that the fields keep room beside it. Without it the widest
  // label that fits (Local Section Depth From, Center Line Reach (mm))
  // took about 150 of the default panel's 194 px and put every drop-down
  // under its label: the panel grew past the window and the rows at its
  // end went out of sight. Whether the label changed.
  static bool keepLabelColumn(QLabel* label, int line, int width) {
    const QVariant given = label->property(kLabelWidth);
    const int own = given.isValid() ? given.toInt() : 0;
    // A width of the label's own (not the form's): kept.
    if (own == 0 && (label->minimumWidth() != 0 || label->maximumWidth() != QWIDGETSIZE_MAX)) {
      return false;
    }
    const int column = std::min(kLabelColumnMost, width * 45 / 100);
    const int wanted = line > column ? column : 0;
    if (wanted == own && label->wordWrap() == (wanted > 0)) {
      return false;
    }
    label->setWordWrap(wanted > 0);
    label->setProperty(kWrapped, wanted > 0);
    if (wanted > 0) {
      label->setFixedWidth(wanted);
    } else {
      label->setMinimumWidth(0);
      label->setMaximumWidth(QWIDGETSIZE_MAX);
    }
    label->setProperty(kLabelWidth, wanted);
    return true;
  }

  // Whether the field's minimum width changed.
  static bool setFieldMinimum(QWidget* field, int minimum) {
    const QVariant given = field->property(kMinimum);
    // A minimum of the field's own (not the form's): kept.
    if (field->minimumWidth() != (given.isValid() ? given.toInt() : 0) || field->minimumWidth() == minimum) {
      return false;
    }
    field->setMinimumWidth(minimum);
    field->setProperty(kMinimum, minimum);
    return true;
  }
};

// A box of a few lines in the panel that sends its text when it is left
// (a hole callout's own texts, mitcad#2054, and a dimension's, mitcad#3664:
// a line break in one makes a line of its own on the sheet). Tab leaves
// it, as it leaves a line edit.
class LinesEdit : public QPlainTextEdit {
public:
  explicit LinesEdit(const QString& text) : QPlainTextEdit(text) {
    setTabChangesFocus(true);
    setFixedHeight(fontMetrics().lineSpacing() * 3 + 2 * frameWidth() + 8);
  }

  std::function<void(const QString&)> left;

protected:
  void focusOutEvent(QFocusEvent* event) override {
    QPlainTextEdit::focusOutEvent(event);
    if (left) {
      left(toPlainText());
    }
  }
};

// A base view's Shows row's body uid (empty for an occurrence) and its
// occurrence path (mitcad#1293).
constexpr int kShowsBody = Qt::UserRole;
constexpr int kShowsPath = Qt::UserRole + 1;
// Its columns (mitcad#5158): the name with the visibility box, then the
// Hidden and the Tangent boxes.
constexpr int kShowsHiddenColumn = 1;
constexpr int kShowsTangentColumn = 2;
constexpr int kShowsColumns = 3;

// The properties of a base view's Shows tree with its drawing and view
// ("D1/3", the key of its kept place) and its view's id (mitcad#2434).
const char* const kShowsPlaceKey = "mitcadShowsPlace";
const char* const kShowsView = "mitcadShowsView";

// A Shows row by its occurrence path and body uid (mitcad#2434): the same
// row in the tree the panel builds again.
QString showsRowKey(const QTreeWidgetItem* item) {
  return item->data(0, kShowsPath).toString() + QLatin1Char('|') + item->data(0, kShowsBody).toString();
}

// The row a Shows tree has at its top (none when empty).
QTreeWidgetItem* showsTopRow(const QTreeWidget* tree) { return tree->itemAt(QPoint(1, 1)); }

// A Shows tree's place as the log says it (mitcad#2434): how many of its
// occurrences are unfolded, its row at the top and its current row.
QString showsPlaceText(QTreeWidget* tree) {
  int open = 0;
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    open += (*it)->childCount() > 0 && (*it)->isExpanded() ? 1 : 0;
  }
  const QTreeWidgetItem* top = showsTopRow(tree);
  const QTreeWidgetItem* current = tree->currentItem();
  return QStringLiteral("%1 unfolded, top row %2, current row %3")
      .arg(open)
      .arg(top != nullptr ? top->text(0) : QStringLiteral("none"),
           current != nullptr ? current->text(0) : QStringLiteral("none"));
}

// A Shows column's name in the log (mitcad#5377).
QString showsColumnName(int column) {
  return column == kShowsHiddenColumn    ? QStringLiteral("Hidden")
         : column == kShowsTangentColumn ? QStringLiteral("Tangent")
                                         : QStringLiteral("Name");
}

// A base view's Shows tree (mitcad#5158, mitcad#5377). A click anywhere on
// a row makes its name's cell current, so that Space then checks or clears
// the row's visibility box. The keys reach every box of a row: Right moves
// the current cell from a body's name to its Hidden box and on to its
// Tangent box (on an occurrence's name it unfolds the occurrence, or goes
// into an unfolded one's first row, as before), Left moves it back (from
// the name it folds the occurrence or goes to the one above, as before),
// Up and Down keep the column (so an occurrence's boxes are reached from a
// body's beside it), and Space checks or clears the current cell's box. Typing a name's first
// letters finds its row from any column.
class ShowsTree : public QTreeWidget {
public:
  // Makes a row's cell current with its column kept, a box's too (the
  // place of a tree built again).
  void setCurrentCell(QTreeWidgetItem* item, int column) {
    const QScopedValueRollback<bool> keep(m_keepColumn, true);
    setCurrentItem(item, std::clamp(column, 0, kShowsTangentColumn));
  }

  // Whether the current cell is moved by a key or set by setCurrentCell
  // now: it may then be a box's.
  bool keepsColumn() const { return m_keepColumn; }

  // The cell the last click or key acted on, taken once (mitcad#5377): a
  // box toggled by it is that cell's, though Qt reports an occurrence's
  // bodies changed before it, the same order as a body's change followed
  // by its occurrence's (one body under an occurrence looks alike both
  // ways).
  QModelIndex takeActedCell() {
    const QModelIndex cell = m_acted;
    m_acted = QPersistentModelIndex();
    return cell;
  }

  // The place of a row's box in `column` (its visibility box in the name's
  // column), in viewport coordinates, as the item delegate checks a click
  // on it.
  QRect boxRect(QTreeWidgetItem* item, int column) const {
    const QModelIndex index = indexFromItem(item, column);
    QStyleOptionViewItem option;
    initViewItemOption(&option);
    option.rect = visualRect(index);
    option.index = index;
    option.features |= QStyleOptionViewItem::HasCheckIndicator;
    option.checkState = item->checkState(column);
    if (column == 0) {
      option.features |= QStyleOptionViewItem::HasDisplay;
      option.text = item->text(0);
    }
    return style()->subElementRect(QStyle::SE_ItemViewItemCheckIndicator, &option, this);
  }

  // The width a row's name needs in the name's column with its box and its
  // place in the tree, and the width the tree needs for every name whole
  // beside the Hidden and Tangent columns (docs/ui-conventions.md,
  // "Columns: the name keeps its room"): each row's, also under a folded
  // occurrence, so that unfolding one does not change it. Each box column
  // as wide as the header view makes it (ResizeToContents: its header's
  // text or its widest box), whether the header shows or not.
  int nameNeeds(QTreeWidgetItem* item) const {
    int depth = rootIsDecorated() ? 1 : 0;
    for (const QTreeWidgetItem* up = item->parent(); up != nullptr; up = up->parent()) {
      ++depth;
    }
    return depth * indentation() + sizeHintForIndex(indexFromItem(item, 0)).width();
  }

  void keyboardSearch(const QString& search) override {
    if (QTreeWidgetItem* item = currentItem(); item != nullptr && currentColumn() != 0) {
      setCurrentCell(item, 0);
    }
    QTreeWidget::keyboardSearch(search);
  }

  int namesWidth() {
    int names = 0;
    int boxes[kShowsColumns] = {0, header()->sectionSizeHint(kShowsHiddenColumn),
                                header()->sectionSizeHint(kShowsTangentColumn)};
    for (QTreeWidgetItemIterator it(this); *it != nullptr; ++it) {
      names = std::max(names, nameNeeds(*it));
      for (const int column : {kShowsHiddenColumn, kShowsTangentColumn}) {
        boxes[column] = std::max(boxes[column], sizeHintForIndex(indexFromItem(*it, column)).width());
      }
    }
    const int bar = verticalScrollBar()->isVisibleTo(this) ? verticalScrollBar()->sizeHint().width() : 0;
    return names + boxes[kShowsHiddenColumn] + boxes[kShowsTangentColumn] + 2 * frameWidth() + bar;
  }

protected:
  void keyPressEvent(QKeyEvent* event) override {
    const QScopedValueRollback<bool> keep(m_keepColumn, true);
    // Space toggles the current cell's box (the item delegate).
    m_acted = currentIndex();
    QTreeWidget::keyPressEvent(event);
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    // A click toggles the box under it as the button is released.
    m_acted = indexAt(event->position().toPoint());
    QTreeWidget::mouseReleaseEvent(event);
  }

  QModelIndex moveCursor(CursorAction action, Qt::KeyboardModifiers modifiers) override {
    const QModelIndex current = currentIndex();
    if (current.isValid() && (action == MoveLeft || action == MoveRight)) {
      // Right to left, the keys swap, as the tree's own do.
      const bool right = (action == MoveRight) != isRightToLeft();
      const QModelIndex name = current.siblingAtColumn(0);
      // On an occurrence's name Right does what it did before: it unfolds
      // a folded one and goes into an unfolded one's first row (where the
      // style goes into children); its boxes are reached by Up and Down
      // from a body's boxes, which keep the column.
      const bool folded = model()->hasChildren(name) && !isExpanded(name);
      const bool descends = model()->hasChildren(name) && isExpanded(name) &&
                            style()->styleHint(QStyle::SH_ItemView_ArrowKeysNavigateIntoChildren, nullptr, this) != 0;
      if (right && current.column() < kShowsTangentColumn && !(current.column() == 0 && (folded || descends))) {
        return current.siblingAtColumn(current.column() + 1);
      }
      if (!right && current.column() > 0) {
        return current.siblingAtColumn(current.column() - 1);
      }
      if (current.column() != 0) {
        return current;
      }
    }
    return QTreeWidget::moveCursor(action, modifiers);
  }

private:
  bool m_keepColumn = false;
  QPersistentModelIndex m_acted;
};

// Puts a Shows tree built again back at the place of the one before it
// (mitcad#2434) once it is shown: its scroll range is known only when it
// is laid out. Its current row first (setting it scrolls to it) in its
// current column (a Hidden or Tangent box reached by the keys stays
// current, mitcad#5377), then its row at the top. The unfolded occurrences
// were unfolded as it was built. Owned by the tree; gone after it.
class ShowsPlaceKeeper : public QObject {
public:
  ShowsPlaceKeeper(ShowsTree* tree, QString top, QString current, int column, std::function<void()> done)
      : QObject(tree), m_tree(tree), m_top(std::move(top)), m_current(std::move(current)), m_column(column),
        m_done(std::move(done)) {
    tree->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_tree && event->type() == QEvent::Show) {
      m_tree->removeEventFilter(this);
      QTreeWidgetItem* top = nullptr;
      for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
        const QString key = showsRowKey(*it);
        if (key == m_current) {
          m_tree->setCurrentCell(*it, m_column);
        }
        if (key == m_top) {
          top = *it;
        }
      }
      if (top != nullptr) {
        m_tree->scrollToItem(top, QAbstractItemView::PositionAtTop);
      }
      if (m_done) {
        m_done();
      }
      deleteLater();
    }
    return false;
  }

private:
  ShowsTree* m_tree;
  QString m_top;
  QString m_current;
  int m_column;
  std::function<void()> m_done;
};

// Fits a base view's Shows tree to the room the panel has (mitcad#2498):
// calls `fit` when the tree is shown (before a ShowsPlaceKeeper made before
// it scrolls it: the filter installed last runs first), when the panel's
// page view (`room`) is resized and when the page (`page`) is laid out
// again. The first time the tree is shown, `fit` gets `keptHeight`, the
// height of the tree before the panel was built again (0: none): the rows
// under the tree are shown only after it, so the room is known only when
// the page is laid out with them. Otherwise it gets 0: fitted to the room.
// Owned by the tree.
class ShowsFitter : public QObject {
public:
  ShowsFitter(QTreeWidget* tree, QWidget* room, QWidget* page, int keptHeight, std::function<void(int)> fit)
      : QObject(tree), m_tree(tree), m_room(room), m_page(page), m_keptHeight(keptHeight), m_fit(std::move(fit)) {
    tree->installEventFilter(this);
    room->installEventFilter(this);
    page->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_tree && event->type() == QEvent::Show) {
      m_fit(std::exchange(m_keptHeight, 0));
    } else if ((watched == m_room && event->type() == QEvent::Resize) ||
               (watched == m_page && event->type() == QEvent::LayoutRequest)) {
      m_fit(0);
    }
    return false;
  }

private:
  QTreeWidget* m_tree;
  QWidget* m_room;
  QWidget* m_page;
  int m_keptHeight;
  std::function<void(int)> m_fit;
};

QString compact(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

QString compact(const QJsonArray& array) {
  return QString::fromUtf8(QJsonDocument(array).toJson(QJsonDocument::Compact));
}

// An annotation's first pick that names a face a linked design no longer
// has (mitcad#3643); -1 for none.
int gonePick(const QJsonArray& picks) {
  for (qsizetype i = 0; i < picks.size(); ++i) {
    if (compact(picks.at(i).toObject()).contains(QStringLiteral(":replaced("))) {
      return static_cast<int>(i);
    }
  }
  return -1;
}

// The views' projections a drawing command or the `drawing` query asked
// for, one line each in the log (mitcad#1033): how many bodies, how long,
// and whether the kernel projected them or the cache had them.
void logProjections(const QJsonObject& answer) {
  for (const QString& line : projectionLines(answer.value(QStringLiteral("projections")).toArray())) {
    qDebug().noquote() << line;
  }
}

QComboBox* comboOf(const QList<QPair<QString, QString>>& choices, const QString& current) {
  auto* combo = new QComboBox;
  for (const auto& [value, label] : choices) {
    combo->addItem(label, value);
  }
  int index = combo->findData(current);
  if (index < 0 && !current.isEmpty()) {
    combo->addItem(current, current);
    index = combo->count() - 1;
  }
  combo->setCurrentIndex(std::max(0, index));
  return combo;
}

// What gives a sheet its scale, of the drawing query's sheet: the first base
// view, with `other` the first view of a sheet without one, else the scale
// chosen for the sheet itself (mitcad#8198), which has no `id`; empty for none.
QJsonObject sheetScaleSource(const QJsonObject& sheet, bool other) {
  QJsonObject first;
  for (const QJsonValue& value : sheet.value(QStringLiteral("views")).toArray()) {
    const QJsonObject view = value.toObject();
    const QString type = view.value(QStringLiteral("type")).toString();
    if (type == QStringLiteral("base")) {
      return view;
    }
    if (first.isEmpty() && type != QStringLiteral("linked")) {
      first = view;
    }
  }
  return other && !first.isEmpty() ? first : sheet.value(QStringLiteral("chosen_scale")).toObject();
}

// The length units a sheet's Units (mitcad#725) and a drawing's Paper
// Units (mitcad#4580) offer, after the choice that inherits.
QList<QPair<QString, QString>> lengthUnitChoices(const QString& inherited) {
  return {{QString(), inherited},
          {QStringLiteral("mm"), DrawingWorkspace::tr("Millimeters (mm)")},
          {QStringLiteral("cm"), DrawingWorkspace::tr("Centimeters (cm)")},
          {QStringLiteral("m"), DrawingWorkspace::tr("Meters (m)")},
          {QStringLiteral("in"), DrawingWorkspace::tr("Inches (in)")},
          {QStringLiteral("ft"), DrawingWorkspace::tr("Feet (ft)")},
          {QStringLiteral("um"), DrawingWorkspace::tr("Micrometres (um)")},
          {QStringLiteral("mil"), DrawingWorkspace::tr("Mils (mil)")}};
}

// Whether an annotation takes a color of its own (mitcad#3188; texts,
// symbols, balloons and tables too since mitcad#5680), as the model's
// drawing query says of its entry (`takes_color`): no second list here.
bool takesColor(const QJsonObject& json) {
  return json.value(QStringLiteral("takes_color")).toBool();
}

// Whether it takes a color of its texts apart from its lines (mitcad#5680,
// `takes_text_color`): what takes a color and writes a text.
bool takesTextColor(const QJsonObject& json) {
  return json.value(QStringLiteral("takes_text_color")).toBool();
}

// A drafting color's name in words (mitcad#3188), by its name in commands.
QString colorName(const QString& color) {
  if (color == QStringLiteral("red")) {
    return QCoreApplication::translate("DrawingWorkspace", "Red");
  }
  if (color == QStringLiteral("yellow")) {
    return QCoreApplication::translate("DrawingWorkspace", "Yellow");
  }
  if (color == QStringLiteral("green")) {
    return QCoreApplication::translate("DrawingWorkspace", "Green");
  }
  if (color == QStringLiteral("cyan")) {
    return QCoreApplication::translate("DrawingWorkspace", "Cyan");
  }
  if (color == QStringLiteral("blue")) {
    return QCoreApplication::translate("DrawingWorkspace", "Blue");
  }
  if (color == QStringLiteral("magenta")) {
    return QCoreApplication::translate("DrawingWorkspace", "Magenta");
  }
  if (color == QStringLiteral("gray")) {
    return QCoreApplication::translate("DrawingWorkspace", "Gray");
  }
  return color;
}

// An annotation's Color (mitcad#3188): Auto (the sheet's ink, no value),
// then the drafting colors the drawing query lists (`annotation_colors`),
// each named in words beside a swatch of it, so that no color stands
// alone. `current` is the shown one's name, empty for Auto; `mixed`: the
// annotations selected differ, nothing is shown chosen.
// Its Text Color (`text`, mitcad#5680): Same as Color first (no value, the
// default), then Auto (`auto`, the sheet's ink) and the same colors.
QComboBox* colorCombo(const QJsonArray& colors, const QString& current, bool mixed, bool text = false) {
  QList<QPair<QString, QString>> choices;
  if (text) {
    choices.append({QString(), QCoreApplication::translate("DrawingWorkspace", "Same as Color")});
    choices.append({QStringLiteral("auto"), QCoreApplication::translate("DrawingWorkspace", "Auto")});
  } else {
    choices.append({QString(), QCoreApplication::translate("DrawingWorkspace", "Auto")});
  }
  const int first = static_cast<int>(choices.size());
  for (const QJsonValue& value : colors) {
    const QString name = value.toObject().value(QStringLiteral("color")).toString();
    choices.append({name, colorName(name)});
  }
  QComboBox* combo = comboOf(choices, current);
  const int side = combo->style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, combo);
  for (int i = 0; i < static_cast<int>(colors.size()); ++i) {
    const QColor swatch(colors.at(i).toObject().value(QStringLiteral("rgb")).toString());
    if (!swatch.isValid()) {
      continue;
    }
    QPixmap pixmap(side, side);
    pixmap.fill(swatch);
    // Its edge in the text's color, so that a light swatch shows on a light
    // list.
    QPainter painter(&pixmap);
    painter.setPen(combo->palette().color(QPalette::Text));
    painter.drawRect(0, 0, side - 1, side - 1);
    painter.end();
    combo->setItemIcon(i + first, QIcon(pixmap));
  }
  if (mixed) {
    combo->setCurrentIndex(-1);
  }
  return combo;
}

// The edit that sets an annotation's color (mitcad#3188, `color`: `null`
// for Auto) or its texts' (mitcad#5680, `text_color`: `null` for Same as
// Color).
QJsonObject colorEdit(const QString& drawing, int id, const QString& color,
                      const QString& key = QStringLiteral("color")) {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
          {QStringLiteral("drawing"), drawing},
          {QStringLiteral("annotation"), id},
          {key, color.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(color)}};
}

// A choice shown as icon buttons (ToolOption::Kind::Icons, mitcad#2350: a
// weld symbol's basic symbols), one checked, each named
// drawingOption_<id>_<value> with its label as its tooltip; `chosen` gets
// the value clicked.
QWidget* iconChoices(const ToolOption& option, const QString& current,
                     const std::function<void(const QString&)>& chosen) {
  constexpr int kColumns = 4;
  auto* box = new QWidget;
  box->setObjectName(QStringLiteral("drawingOption_") + option.id);
  auto* grid = new QGridLayout(box);
  grid->setContentsMargins(0, 0, 0, 0);
  grid->setSpacing(2);
  auto* group = new QButtonGroup(box);
  group->setExclusive(true);
  int i = 0;
  for (const auto& [value, label] : option.choices) {
    auto* b = new QToolButton;
    b->setObjectName(QStringLiteral("drawingOption_%1_%2").arg(option.id, value));
    b->setIcon(themeIcon(choiceIcon(option, value)));
    b->setIconSize(QSize(24, 24));
    b->setToolTip(label);
    b->setAccessibleName(label);
    b->setCheckable(true);
    b->setAutoRaise(true);
    b->setChecked(value == current);
    group->addButton(b);
    grid->addWidget(b, i / kColumns, i % kColumns);
    const QString picked = value;
    QObject::connect(b, &QToolButton::clicked, box, [chosen, picked] { chosen(picked); });
    ++i;
  }
  return box;
}

// Delete deletes; on macOS the delete key of the keyboard (Backspace) too.
bool isDeleteKey(int key) { return key == Qt::Key_Delete || key == Qt::Key_Backspace; }

// A key pressed without Ctrl, Alt, Shift or Meta (the keypad's flag aside).
bool unmodified(const QKeyEvent* key) {
  return !(key->modifiers() & (Qt::ShiftModifier | Qt::ControlModifier | Qt::AltModifier | Qt::MetaModifier));
}

// A revision's fields as its dialog edits them (mitcad#707 phase 4).
struct RevisionFields {
  QString description;
  QString date;
  QString author;
  bool remove = false;
};

// The revision dialog: its description (needed), date (today's when
// empty) and who made it; with `deletable` a Delete button too. None when
// cancelled.
std::optional<RevisionFields> askRevision(QWidget* parent, const QString& title, const RevisionFields& current,
                                          bool deletable) {
  QDialog dialog(parent);
  dialog.setWindowTitle(title);
  auto* form = new QFormLayout(&dialog);
  auto* description = new QLineEdit(current.description);
  description->setObjectName(QStringLiteral("drawingRevisionDescription"));
  form->addRow(QObject::tr("&Description"), description);
  auto* date = new QLineEdit(current.date);
  date->setPlaceholderText(QObject::tr("Today"));
  form->addRow(QObject::tr("Da&te"), date);
  auto* author = new QLineEdit(current.author);
  form->addRow(QObject::tr("&By"), author);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  bool removed = false;
  if (deletable) {
    QPushButton* deleteButton = buttons->addButton(QObject::tr("Delete"), QDialogButtonBox::DestructiveRole);
    QObject::connect(deleteButton, &QPushButton::clicked, &dialog, [&dialog, &removed] {
      removed = true;
      dialog.accept();
    });
  }
  // OK once it has a description.
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setEnabled(!description->text().trimmed().isEmpty());
  QObject::connect(description, &QLineEdit::textChanged, ok,
                   [ok](const QString& text) { ok->setEnabled(!text.trimmed().isEmpty()); });
  form->addRow(buttons);
  description->setFocus(Qt::OtherFocusReason);
  qDebug().noquote() << QStringLiteral("Drawing revision dialog opened: %1").arg(title);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return std::nullopt;
  }
  RevisionFields out;
  out.description = description->text().trimmed();
  out.date = date->text().trimmed();
  out.author = author->text().trimmed();
  out.remove = removed;
  return out;
}

// The annotations that snap to the spacing of the one before (mitcad#1173):
// the dimensions.
bool spacedType(const QString& type) {
  // "dimension": the type its picks choose (mitcad#1272).
  return type == QStringLiteral("linear") || type == QStringLiteral("ordinate") || type == QStringLiteral("angle") ||
         type == QStringLiteral("radius") || type == QStringLiteral("diameter") ||
         type == QStringLiteral("dimension");
}

// The annotations whose drag snaps their leader to multiples of 45 degrees
// (mitcad#1294): a note's text, a datum's square, a frame, a hole
// callout's text (mitcad#2054), a weld symbol's reference line
// (mitcad#2350), an edge break symbol's (mitcad#3793).
bool leaderType(const QString& type) {
  return type == QStringLiteral("note") || type == QStringLiteral("datum") || type == QStringLiteral("frame") ||
         type == QStringLiteral("hole_callout") || type == QStringLiteral("weld") ||
         type == QStringLiteral("edge_break");
}

// The annotations whose drag shows them where they go, with their number
// and their leader from their anchor, by the model's preview (mitcad#4558):
// a balloon.
bool previewedType(const QString& type) { return type == QStringLiteral("balloon"); }

// The tables, whose drag snaps onto the sheet's frame and title block
// (mitcad#5473): a hole table, a bill of materials, a bend table, an
// inspection table (mitcad#6963).
bool tableType(const QString& type) {
  return type == QStringLiteral("hole_table") || type == QStringLiteral("parts_list") ||
         type == QStringLiteral("bend_table") || type == QStringLiteral("inspection_table") ||
         type == QStringLiteral("parameter_table");
}

// How many shaded areas the sheet's quick answer from the cache may bring
// (mitcad#4558, the `drawing` query's `shade_limit`); more are read in a
// job, off the window's thread.
constexpr int kSyncShadedAreas = 50000;

// A tool whose clicks snap to a view's points (mitcad#1272): a line, an
// arc, a circle or a rectangle drawn outside the model (mitcad#729,
// mitcad#4685), a section's line or a break's sides (mitcad#1362).
bool snapsToPoints(const DrawingToolDef* tool) {
  return tool != nullptr && (drawsOutside(tool->pick) || tool->pick == SheetPick::Line);
}

// Line drawn In the View Clicked (mitcad#5003): its second end turns onto
// 0°, 45°, 90° and a hovered edge's direction (setSegmentAngles); On the
// Sheet as before.
bool lineTurnsEnd(const DrawingToolDef* tool, const QHash<QString, QString>& options) {
  return tool != nullptr && tool->id == QStringLiteral("drawing.line") &&
         optionValue(*tool, options, QStringLiteral("attach")) == QStringLiteral("view");
}

// The Dimension tool with its Type Radius or Diameter (mitcad#4324): its
// clicks take only circles, arcs and rounded faces, which its hint names.
bool dimensionWantsRound(const DrawingToolDef* tool, const QHash<QString, QString>& options) {
  if (tool == nullptr || tool->id != QStringLiteral("drawing.dimension")) {
    return false;
  }
  const QString type = options.value(QStringLiteral("type"));
  return type == QStringLiteral("radius") || type == QStringLiteral("diameter");
}

// The Dimension tool with its Type Parallel to Edge or Perpendicular to
// Edge (mitcad#5429): its third pick is the straight edge that sets the
// direction.
bool dimensionTakesReference(const DrawingToolDef* tool, const QHash<QString, QString>& options) {
  if (tool == nullptr || tool->id != QStringLiteral("drawing.dimension")) {
    return false;
  }
  const QString type = options.value(QStringLiteral("type"));
  return type == QStringLiteral("parallel_to_edge") || type == QStringLiteral("perpendicular_to_edge");
}

QString millimetres(double value) { return QString::number(value, 'f', 2); }

// Where a table is docked (mitcad#5473), in words: "Frame, upper right
// corner", "Title block, top edge"; empty for a dock it does not know.
QString dockWords(const QJsonObject& dock) {
  const QString outline = dock.value(QStringLiteral("outline")).toString();
  const QString at = dock.value(QStringLiteral("at")).toString();
  if (outline == QStringLiteral("frame")) {
    if (at == QStringLiteral("upper_left")) {
      return DrawingWorkspace::tr("Frame, upper left corner");
    }
    if (at == QStringLiteral("upper_right")) {
      return DrawingWorkspace::tr("Frame, upper right corner");
    }
    if (at == QStringLiteral("lower_left")) {
      return DrawingWorkspace::tr("Frame, lower left corner");
    }
    if (at == QStringLiteral("lower_right")) {
      return DrawingWorkspace::tr("Frame, lower right corner");
    }
    if (at == QStringLiteral("top")) {
      return DrawingWorkspace::tr("Frame, top edge");
    }
    if (at == QStringLiteral("bottom")) {
      return DrawingWorkspace::tr("Frame, bottom edge");
    }
    if (at == QStringLiteral("left")) {
      return DrawingWorkspace::tr("Frame, left edge");
    }
    if (at == QStringLiteral("right")) {
      return DrawingWorkspace::tr("Frame, right edge");
    }
  } else if (outline == QStringLiteral("title_block")) {
    if (at == QStringLiteral("upper_left")) {
      return DrawingWorkspace::tr("Title block, upper left corner");
    }
    // Where its top meets the frame's right edge, and where its left edge
    // meets the frame's bottom.
    if (at == QStringLiteral("upper_right")) {
      return DrawingWorkspace::tr("Title block, upper right corner");
    }
    if (at == QStringLiteral("lower_left")) {
      return DrawingWorkspace::tr("Title block, lower left corner");
    }
    if (at == QStringLiteral("top")) {
      return DrawingWorkspace::tr("Title block, top edge");
    }
    if (at == QStringLiteral("left")) {
      return DrawingWorkspace::tr("Title block, left edge");
    }
  }
  return {};
}

// A table's dock for the log (mitcad#5473): "frame upper_right", as the
// model names it.
QString dockKeys(const QJsonObject& dock) {
  return QStringLiteral("%1 %2").arg(dock.value(QStringLiteral("outline")).toString(),
                                     dock.value(QStringLiteral("at")).toString());
}

// A `drawing_snap` answer's hint beside the snapped place: "12 mm × 2";
// a leader's angle, "45°" (mitcad#1294); a table's dock on the frame or
// the title block (mitcad#5473).
QString snapHint(const QJsonObject& answer) {
  if (answer.contains(QStringLiteral("dock"))) {
    return dockWords(answer.value(QStringLiteral("dock")).toObject());
  }
  if (answer.contains(QStringLiteral("angle"))) {
    return QObject::tr("%1°").arg(QString::number(answer.value(QStringLiteral("angle")).toDouble(), 'g', 4));
  }
  // On the grid (mitcad#4137): the grid's points show where; no hint.
  if (answer.contains(QStringLiteral("grid"))) {
    return {};
  }
  return QObject::tr("%1 mm × %2")
      .arg(QString::number(answer.value(QStringLiteral("spacing")).toDouble(), 'g', 4))
      .arg(answer.value(QStringLiteral("multiple")).toInt());
}

// What an annotation tool's click would pick under the pointer, in words
// (mitcad#1691): its kind (the `drawing_pick` answer's `seen`, "center
// line" for a centre picked on its mark's line) and the body it is on,
// "Corner of Tube 2"; never its ids. A round face's circle, centre, rim
// point or seam by the feature that made it when the answer names one
// (its `feature`, mitcad#3175: "Center of Hole1", "Rim point of Hole1"),
// so that a centre and a point beside it read differently.
QString pickWords(const QString& seen, const QJsonObject& answer, const QString& body) {
  const QJsonObject pick = answer.value(QStringLiteral("pick")).toObject();
  const QString of = body.isEmpty() ? DrawingWorkspace::tr("a body") : body;
  const QString feature = answer.value(QStringLiteral("feature")).toString();
  const QString roundOf = feature.isEmpty() ? of : feature;
  // Where the lines of an Edge Extension of two edges cross (mitcad#4117):
  // a point of the annotation, not of the body.
  if (answer.value(QStringLiteral("extension_crossing")).toBool()) {
    return DrawingWorkspace::tr("Intersection of Edge Extension");
  }
  // Where two edges the view draws cross (mitcad#4626): both named, by
  // what each is (a straight edge or a circle, an arc too) and their body,
  // once when both are of one body.
  const QJsonObject intersection = answer.value(QStringLiteral("intersection")).toObject();
  if (!intersection.isEmpty()) {
    const bool firstEdge = intersection.value(QStringLiteral("first")).toString() == QStringLiteral("edge");
    const bool secondEdge = intersection.value(QStringLiteral("second")).toString() == QStringLiteral("edge");
    if (intersection.value(QStringLiteral("one_body")).toBool()) {
      if (firstEdge && secondEdge) {
        return DrawingWorkspace::tr("Intersection of two edges of %1").arg(of);
      }
      if (!firstEdge && !secondEdge) {
        return DrawingWorkspace::tr("Intersection of two circles of %1").arg(of);
      }
      return DrawingWorkspace::tr("Intersection of edge and circle of %1").arg(of);
    }
    const QString second = intersection.value(QStringLiteral("second_name")).toString();
    const QString other = second.isEmpty() ? DrawingWorkspace::tr("a body") : second;
    if (firstEdge && secondEdge) {
      return DrawingWorkspace::tr("Intersection of edge of %1 and edge of %2").arg(of, other);
    }
    if (firstEdge) {
      return DrawingWorkspace::tr("Intersection of edge of %1 and circle of %2").arg(of, other);
    }
    if (secondEdge) {
      return DrawingWorkspace::tr("Intersection of circle of %1 and edge of %2").arg(of, other);
    }
    return DrawingWorkspace::tr("Intersection of circle of %1 and circle of %2").arg(of, other);
  }
  // An Edge Extension's line or a Line drawn in the view (mitcad#4500): an
  // angle's line of the annotation, not of the body.
  const QString drawnLine = answer.value(QStringLiteral("drawn_line")).toString();
  if (drawnLine == QStringLiteral("edge_extension")) {
    return DrawingWorkspace::tr("Line of Edge Extension");
  }
  if (drawnLine == QStringLiteral("line")) {
    return DrawingWorkspace::tr("Line in View");
  }
  // An end of a Line drawn in the view (mitcad#5003): a dimension's point.
  if (drawnLine == QStringLiteral("line_end")) {
    return DrawingWorkspace::tr("End of Line in View");
  }
  // A Circle or an Arc drawn in the view (mitcad#6705): itself, its center,
  // or its tangent point from a dimension's first pick.
  if (drawnLine == QStringLiteral("circle")) {
    return DrawingWorkspace::tr("Circle in View");
  }
  if (drawnLine == QStringLiteral("arc")) {
    return DrawingWorkspace::tr("Arc in View");
  }
  if (drawnLine == QStringLiteral("circle_center")) {
    return DrawingWorkspace::tr("Center of Circle in View");
  }
  if (drawnLine == QStringLiteral("arc_center")) {
    return DrawingWorkspace::tr("Center of Arc in View");
  }
  if (drawnLine == QStringLiteral("circle_point") || drawnLine == QStringLiteral("arc_point")) {
    const bool circle = drawnLine == QStringLiteral("circle_point");
    const QString side = answer.value(QStringLiteral("tangent")).toString();
    if (side == QStringLiteral("near")) {
      return circle ? DrawingWorkspace::tr("Tangent near point of Circle in View")
                    : DrawingWorkspace::tr("Tangent near point of Arc in View");
    }
    if (side == QStringLiteral("far")) {
      return circle ? DrawingWorkspace::tr("Tangent far point of Circle in View")
                    : DrawingWorkspace::tr("Tangent far point of Arc in View");
    }
    // Its top, bottom, left or right (mitcad#7829), as a model circle's and
    // a model arc's are named.
    return circle ? DrawingWorkspace::tr("Rim point of Circle in View")
                  : DrawingWorkspace::tr("Extreme point of Arc in View");
  }
  // The outer end of a Center Mark's line or an end of a Centerline
  // (mitcad#4289): a point of the annotation, not of the body.
  const QString centerEnd = answer.value(QStringLiteral("center_end")).toString();
  if (centerEnd == QStringLiteral("center_mark")) {
    return DrawingWorkspace::tr("End of Center Mark");
  }
  if (centerEnd == QStringLiteral("centerline")) {
    return DrawingWorkspace::tr("End of Centerline");
  }
  // A thread's lines the view draws (mitcad#4573): the thread, by its
  // designation, "Thread M40x3 of Shaft".
  const QString thread = answer.value(QStringLiteral("thread")).toString();
  // The line across a thread's end (mitcad#5472): "End Line of Thread
  // M36x4 of Base Plate".
  if (!thread.isEmpty() && answer.value(QStringLiteral("thread_end")).toBool()) {
    return DrawingWorkspace::tr("End Line of Thread %1 of %2").arg(thread, of);
  }
  if (!thread.isEmpty()) {
    return DrawingWorkspace::tr("Thread %1 of %2").arg(thread, of);
  }
  // A seam, which the view never draws, and a circle's rim point
  // (mitcad#3175): only a held press's list offers them.
  if (answer.value(QStringLiteral("seam")).toBool()) {
    return seen == QStringLiteral("line") ? DrawingWorkspace::tr("Seam of %1").arg(roundOf)
                                          : DrawingWorkspace::tr("Seam point of %1").arg(roundOf);
  }
  // A circle's, an arc's or a round face's near or far tangent point from a
  // dimension's first pick (mitcad#4285), as the right-click menu's Tangent
  // Near and Tangent Far take it.
  const QString tangent = answer.value(QStringLiteral("tangent")).toString();
  if (tangent == QStringLiteral("near")) {
    return DrawingWorkspace::tr("Tangent near point of %1").arg(roundOf);
  }
  if (tangent == QStringLiteral("far")) {
    return DrawingWorkspace::tr("Tangent far point of %1").arg(roundOf);
  }
  if (answer.value(QStringLiteral("rim")).toBool()) {
    return DrawingWorkspace::tr("Rim point of %1").arg(roundOf);
  }
  // An edge or a point of one on a hidden line or a tangent line the view
  // does not draw (mitcad#3499): only a held press's list offers it.
  const QString undrawn = answer.value(QStringLiteral("undrawn")).toString();
  // A round face seen from the side that the part hides there (its outline
  // on a hidden line the view leaves out, mitcad#3615); one left out for a
  // tangent line keeps its plain words below.
  if (seen == QStringLiteral("axis") && !undrawn.isEmpty()) {
    return undrawn == QStringLiteral("hidden") ? DrawingWorkspace::tr("Hidden round face of %1").arg(roundOf)
                                               : DrawingWorkspace::tr("Round face of %1").arg(roundOf);
  }
  if (undrawn == QStringLiteral("hidden")) {
    return seen == QStringLiteral("point") ? DrawingWorkspace::tr("Hidden point of %1").arg(of)
                                           : DrawingWorkspace::tr("Hidden edge of %1").arg(of);
  }
  if (undrawn == QStringLiteral("tangent")) {
    return seen == QStringLiteral("point") ? DrawingWorkspace::tr("Tangent edge point of %1").arg(of)
                                           : DrawingWorkspace::tr("Tangent edge of %1").arg(of);
  }
  // One on a line the view leaves out by its own choice (mitcad#6952: Hide
  // Edge, Show line cleared), which lies in front of the part.
  if (undrawn == QStringLiteral("left_out")) {
    return seen == QStringLiteral("point") ? DrawingWorkspace::tr("Point of %1, not shown").arg(of)
                                           : DrawingWorkspace::tr("Edge of %1, not shown").arg(of);
  }
  // Where the straight line drawn for a circle seen edge on or a round face
  // seen from the side ends (mitcad#7745): a corner as any other.
  if (answer.value(QStringLiteral("corner")).toBool()) {
    return DrawingWorkspace::tr("Corner of %1").arg(roundOf);
  }
  // An extreme point of a curve, a curved face's outline (mitcad#1909).
  if (pick.contains(QStringLiteral("extreme"))) {
    return DrawingWorkspace::tr("Extreme point of %1").arg(of);
  }
  if (pick.contains(QStringLiteral("outline"))) {
    return DrawingWorkspace::tr("Outline of %1").arg(of);
  }
  // Where a detail view's circle cuts an edge (mitcad#4411).
  const QString pointKind = pick.value(QStringLiteral("point")).toString();
  if (pointKind == QStringLiteral("detail_start") || pointKind == QStringLiteral("detail_end")) {
    return DrawingWorkspace::tr("Detail boundary point of %1").arg(of);
  }
  if (seen == QStringLiteral("point") || seen == QStringLiteral("center line")) {
    return pick.value(QStringLiteral("point")).toString() == QStringLiteral("center")
               ? DrawingWorkspace::tr("Center of %1").arg(roundOf)
               : DrawingWorkspace::tr("Corner of %1").arg(of);
  }
  if (seen == QStringLiteral("line")) {
    return DrawingWorkspace::tr("Edge of %1").arg(of);
  }
  // A circle seen edge on, drawn as a straight line (mitcad#5416): a
  // Centerline takes it as that line beside a parallel one.
  if (seen == QStringLiteral("circle") && !pick.contains(QStringLiteral("face")) &&
      answer.value(QStringLiteral("edge_on")).toBool()) {
    return DrawingWorkspace::tr("Edge-on circle of %1").arg(roundOf);
  }
  if (seen == QStringLiteral("circle") && !pick.contains(QStringLiteral("face"))) {
    return DrawingWorkspace::tr("Circle of %1").arg(roundOf);
  }
  if (seen == QStringLiteral("circle") || seen == QStringLiteral("axis")) {
    return DrawingWorkspace::tr("Round face of %1").arg(roundOf);
  }
  if (seen == QStringLiteral("face")) {
    return DrawingWorkspace::tr("Face of %1").arg(of);
  }
  return {};
}

// What a `drawing_snap` answer says of the place, for the log: "line_offset
// -24.00, beyond 12.00 mm, snapped to 12.00 mm x2 of annotation 1" (or
// "free" with Shift or Alt, "not snapped").
QString placedText(const QJsonObject& answer, bool freely) {
  QStringList parts;
  const QJsonValue offset = answer.value(QStringLiteral("line_offset"));
  const QJsonArray text = answer.value(QStringLiteral("text_offset")).toArray();
  if (offset.isDouble()) {
    parts << QStringLiteral("line_offset %1").arg(millimetres(offset.toDouble()));
  } else if (text.size() == 2) {
    parts << QStringLiteral("text_offset %1,%2")
                 .arg(millimetres(text.at(0).toDouble()), millimetres(text.at(1).toDouble()));
  }
  const QJsonValue beyond = answer.value(QStringLiteral("beyond"));
  if (beyond.isDouble()) {
    parts << QStringLiteral("beyond %1 mm").arg(millimetres(beyond.toDouble()));
  }
  if (answer.value(QStringLiteral("snapped")).toBool() && answer.contains(QStringLiteral("dock"))) {
    // A table on the frame or the title block (mitcad#5473).
    parts << QStringLiteral("docked to %1").arg(dockKeys(answer.value(QStringLiteral("dock")).toObject()));
  } else if (answer.value(QStringLiteral("snapped")).toBool() && answer.contains(QStringLiteral("grid"))) {
    // Snap to Grid (mitcad#4137).
    parts << QStringLiteral("on the %1 mm grid").arg(millimetres(answer.value(QStringLiteral("grid")).toDouble()));
  } else if (answer.value(QStringLiteral("snapped")).toBool()) {
    parts << QStringLiteral("snapped to %1 mm x%2 of annotation %3")
                 .arg(millimetres(answer.value(QStringLiteral("spacing")).toDouble()))
                 .arg(answer.value(QStringLiteral("multiple")).toInt())
                 .arg(answer.value(QStringLiteral("from")).toInt());
  } else {
    parts << (freely ? QStringLiteral("free") : QStringLiteral("not snapped"));
  }
  return parts.join(QStringLiteral(", "));
}

// The design's parameters for Insert Parameter (mitcad#2483): the model's
// `parameters` query, asked when the menu's entry is chosen.
ParameterList designParameters(DocumentHost& host) {
  return [&host] { return host.model().queryArray(QStringLiteral("parameters")); };
}

// A window's command on the bar as the log names it: its name without the
// mnemonic and the "…" ("Edit Parameters", mitcad#1582).
QString loggedName(const QAction* action) {
  QString name = action->text();
  name.remove(QLatin1Char('&'));
  if (name.endsWith(QChar(char16_t(0x2026)))) {
    name.chop(1);
  }
  return name;
}

// The drawing panel's scroll area (GitHub mitcad/Mitcad#694). Its
// minimum height is what its fields need while the screen has room for
// that, so the window makes room for them as it did before the panel
// scrolled; beyond what the screen leaves it (its available height less
// the rest of the window), it scrolls, and the panel never asks the
// window to be taller than its screen: a view's 141 warnings did, and the
// window stopped answering.
class PanelScroll : public QScrollArea {
public:
  QSize minimumSizeHint() const override {
    QSize hint = QScrollArea::minimumSizeHint();
    const QWidget* inner = widget();
    const QScreen* shownOn = screen();
    if (inner == nullptr || shownOn == nullptr) {
      return hint;
    }
    int content = inner->minimumSizeHint().height();
    // Word-wrapped text is taller the narrower it is: at the width it has.
    if (const QLayout* layout = inner->layout(); layout != nullptr && layout->hasHeightForWidth()) {
      content = std::max(content, layout->totalHeightForWidth(std::max(1, viewport()->width())));
    }
    content += 2 * frameWidth();
    const QWidget* top = window();
    const int rest = top == this ? 0 : std::max(0, top->frameGeometry().height() - height());
    const int room = shownOn->availableGeometry().height() - rest;
    hint.setHeight(std::max(hint.height(), std::min(content, room)));
    return hint;
  }

protected:
  // A change of its fields (the panel built again) makes its hint, which
  // the panel's layout keeps, stale.
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == widget() && event->type() == QEvent::LayoutRequest) {
      updateGeometry();
    }
    return QScrollArea::eventFilter(watched, event);
  }
};

// A warning as the panel and the status bar say it: one that came more
// than once with how many times (GitHub mitcad/Mitcad#694).
QString timesText(const RepeatedText& warning) {
  return warning.count > 1 ? DrawingWorkspace::tr("%1 (%n times)", nullptr, warning.count).arg(warning.text)
                           : warning.text;
}

// Why a view of the `drawing` query draws no hidden edges whatever its
// style's Hidden Edges (its `no_hidden_lines`, mitcad#2447), for the
// switch's tooltip; empty when its style decides, as for an isometric view
// since mitcad#4116.
QString noHiddenLinesReason(const QJsonObject& view) {
  const QString why = view.value(QStringLiteral("no_hidden_lines")).toString();
  if (why == QStringLiteral("section")) {
    return QCoreApplication::translate("DrawingWorkspace", "A section view shows no hidden edges");
  }
  return QString();
}

// Edges (mitcad#4621): what it does, and why Base View's waits while its
// Shaded is off.
QString edgesTip() {
  return QCoreApplication::translate("DrawingWorkspace", "Draws the view's edges over its shaded faces");
}

QString edgesUnshadedReason() {
  return QCoreApplication::translate("DrawingWorkspace", "Only a shaded view can leave out its edges");
}

// Show Zone in Label (mitcad#6959): what it adds, and what it needs.
QString showZoneTip() {
  return QCoreApplication::translate("DrawingWorkspace",
                                     "Adds the sheet and zone of the circle or section line, on a sheet with zones");
}

// Whether Section View's options cut a local section (mitcad#3519), and
// whether its boundary is a loop of lines and arcs drawn in the view,
// picked by one click on it (mitcad#3589), rather than corners.
bool localSectionOn(const QHash<QString, QString>& options) {
  return options.value(QStringLiteral("local")) == QStringLiteral("true");
}

bool sketchedBoundary(const QHash<QString, QString>& options) {
  return options.value(QStringLiteral("local_boundary")) == QStringLiteral("sketched");
}

// Whether Section View's options revolve a cross-section onto its line
// (mitcad#3892): nothing placed after the line.
bool revolvedSection(const QHash<QString, QString>& options) {
  return options.value(QStringLiteral("placement")) == QStringLiteral("revolved");
}

// The sheet's pick for a local section: one click on a drawn line or arc,
// or the corners of a boundary.
SheetPick localSectionPick(const QHash<QString, QString>& options) {
  return sketchedBoundary(options) ? SheetPick::Point : SheetPick::Polygon;
}

// How many clicks Section View's line takes (mitcad#3954,
// DrawingSheetView::setLineCorners): an offset or an angled section's
// corners until the last is clicked again (mitcad#6983), else a straight
// line's two ends.
void takeSectionCorners(DrawingSheetView* sheet, const QHash<QString, QString>& options) {
  const QString cut = options.value(QStringLiteral("cut"));
  const bool offset = cut == QStringLiteral("offset");
  sheet->setLineCorners(offset || cut == QStringLiteral("angled") ? 0 : 2, offset);
}

// Why a cross-section's Section Depth is grayed (mitcad#6983), and what the
// field does for a section view.
QString sectionDepthTip(bool crossSection) {
  return crossSection
             ? QCoreApplication::translate("DrawingWorkspace", "A cross-section shows nothing behind its plane")
             : QCoreApplication::translate("DrawingWorkspace",
                                           "How far behind the cut the view shows; empty for everything behind it");
}

// Whether a section's Cut is Straight (Section View's options, or a section
// view's `cut` from the drawing query): a revolved cross-section is turned
// about a straight line, so Placement offers Revolved only then
// (mitcad#4032; the model refuses one along an offset or angled line).
bool straightCut(const QString& cut) { return cut.isEmpty() || cut == QStringLiteral("straight"); }

// The Placement choices offered with the Cut: Revolved only with a Straight
// one.
QList<QPair<QString, QString>> placementChoices(QList<QPair<QString, QString>> choices, bool straight) {
  if (!straight) {
    choices.erase(std::remove_if(choices.begin(), choices.end(),
                                 [](const QPair<QString, QString>& c) { return c.first == QStringLiteral("revolved"); }),
                  choices.end());
  }
  return choices;
}

// The Placement choices a combo offers, logged for the UI tests.
void logPlacements(const QComboBox* placement) {
  QStringList offered;
  for (int i = 0; i < placement->count(); ++i) {
    offered << placement->itemData(i).toString();
  }
  qDebug().noquote() << QStringLiteral("Drawing Section View placements: %1").arg(offered.join(QStringLiteral(", ")));
}

// Section View's Placement following its Cut (mitcad#4032): Revolved offered
// (as `label`) with a Straight Cut alone. A Revolved chosen gives way to
// Removed first, which runs as that choice made by hand does.
void offerRevolved(QComboBox* placement, const QString& label, bool offered) {
  const int at = placement->findData(QStringLiteral("revolved"));
  if (offered && at < 0) {
    placement->addItem(label, QStringLiteral("revolved"));
  } else if (!offered && at >= 0) {
    if (placement->currentIndex() == at) {
      placement->setCurrentIndex(placement->findData(QStringLiteral("removed")));
    }
    placement->removeItem(at);
  }
  logPlacements(placement);
}

// A tool option's row: a check box carries the option's label itself, on a
// row of its own (docs/ui-conventions.md, "A switch is a check box that
// carries its own label", mitcad#5885); any other field beside its label.
void addOptionRow(QFormLayout* form, const QString& label, QWidget* field) {
  if (auto* check = qobject_cast<QCheckBox*>(field)) {
    check->setText(label);
    form->addRow(check);
    return;
  }
  form->addRow(label, field);
}

// A base view's Step (mitcad#7285): what it does, and why it waits.
QString explodeStepTip() {
  return DrawingWorkspace::tr("One step as the design is put together: what it adds in color, the rest light");
}
QString explodeStepWaitsTip() {
  return DrawingWorkspace::tr("Choose an Exploded View to show one of its steps");
}

} // namespace

QList<TemplateChoice> availableTemplates(const DocumentHost& host) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_templates")}};
  const QString project = host.projectFolder();
  if (!project.isEmpty()) {
    query.insert(QStringLiteral("project"), project);
  }
  QJsonObject answer;
  try {
    answer = host.model().queryObject(query);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing templates not listed: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
  for (const QJsonValue& problem : answer.value(QStringLiteral("problems")).toArray()) {
    qDebug().noquote() << QStringLiteral("Drawing template not read: %1").arg(logname::text(problem.toString()));
  }
  return templateChoices(answer);
}

DrawingWorkspace::DrawingWorkspace(OcctViewer* viewer, DocumentHost& host, std::function<QString()> title,
                                   std::function<QJsonObject()> camera,
                                   std::function<bool(const QKeySequence&)> modelShortcut)
    : QWidget(viewer), m_viewer(viewer), m_host(host), m_title(std::move(title)), m_camera(std::move(camera)),
      m_modelShortcut(std::move(modelShortcut)) {
  setObjectName(QStringLiteral("drawingWorkspace"));
  setAutoFillBackground(true);
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(0);
  m_column = column;

  // The bar, two rows: Close Drawing, the drawing's name, the sheets,
  // Sheet… and Add Revision…; under them the tools in their groups, each
  // with its caption, and Export… last (mitcad#725). In one row the tools
  // left the sheets' tabs too little room once the annotations' tools
  // came: the tab bar was squeezed and a second tab went under its scroll
  // buttons. With the window's ribbon (setRibbonTools, mitcad#1008) the
  // first row alone, without Close Drawing: the ribbon's DRAWING tab has
  // it and the tools.
  m_bar = new QWidget;
  m_bar->setObjectName(QStringLiteral("drawingBar"));
  auto* rows = new QVBoxLayout(m_bar);
  rows->setContentsMargins(6, 4, 6, 4);
  rows->setSpacing(2);
  auto* bar = new QHBoxLayout;
  bar->setContentsMargins(0, 0, 0, 0);
  bar->setSpacing(4);
  rows->addLayout(bar);
  m_barRow = bar;
  m_bar->installEventFilter(this);
  // The tools in a row of their own, which a cut sheet's row replaces
  // (mitcad#853).
  m_toolRow = new QWidget;
  auto* toolRow = new QHBoxLayout(m_toolRow);
  toolRow->setContentsMargins(0, 0, 0, 0);
  toolRow->setSpacing(4);
  rows->addWidget(m_toolRow);
  m_cutRow = new QWidget;
  auto* cutRow = new QHBoxLayout(m_cutRow);
  cutRow->setContentsMargins(0, 0, 0, 0);
  cutRow->setSpacing(4);
  rows->addWidget(m_cutRow);
  m_cutRow->hide();
  const auto button = [](const QString& icon, const QString& text, const QString& tooltip) {
    auto* b = new QToolButton;
    b->setIcon(themeIcon(icon));
    b->setText(text);
    b->setToolTip(tooltip);
    b->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    b->setAutoRaise(true);
    b->setFocusPolicy(Qt::NoFocus);
    return b;
  };
  m_close = button(QStringLiteral("view-arrow-left"), tr("Close Drawing"), tr("Shows the 3D view again"));
  connect(m_close, &QToolButton::clicked, this, [this] { static_cast<void>(leaveDrawing()); });
  bar->addWidget(m_close);
  m_titleLabel = new QLabel;
  QFont bold = m_titleLabel->font();
  bold.setBold(true);
  m_titleLabel->setFont(bold);
  bar->addWidget(m_titleLabel);
  m_tabs = new QTabBar;
  m_tabs->setObjectName(QStringLiteral("drawingSheets"));
  m_tabs->setDocumentMode(true);
  m_tabs->setExpanding(false);
  m_tabs->setFocusPolicy(Qt::NoFocus);
  m_tabs->setContextMenuPolicy(Qt::CustomContextMenu);
  // As wide as its tabs at most, never stretched past them; narrower, with
  // its scroll buttons, only when the bar has no room for them, and not
  // under its minimum (a few tabs, `showSheet`), so that a few sheets'
  // tabs never go under the buttons (mitcad#725).
  m_tabs->setSizePolicy(QSizePolicy::Maximum, QSizePolicy::Fixed);
  // A sheet is shown on the press on its tab, seen by the workspace itself
  // (eventFilter), not only on the tab bar's currentChanged: on Windows a
  // click on a tab did not switch sheets (mitcad#725), and currentChanged
  // only comes when the bar's own current tab changes. The keyboard and the
  // wheel still come through currentChanged.
  m_tabs->installEventFilter(this);
  // A tab dragged along the bar moves its sheet (mitcad#3187): the bar
  // moves the tab while the button is down (and makes the tab current at
  // its new place, which is no other sheet); the model moves the sheet when
  // the button goes up (finishTabDrag).
  m_tabs->setMovable(true);
  connect(m_tabs, &QTabBar::tabMoved, this, [this] {
    if (m_tabDragSheet >= 0) {
      m_tabsMoved = true;
    }
  });
  connect(m_tabs, &QTabBar::currentChanged, this, [this](int index) {
    if (!m_updatingTabs && m_tabDragSheet < 0) {
      // The Model tab first, then the sheets' (mitcad#4737, owner's
      // decisions of 14.12.2026).
      if (index == kModelTab && m_tabs->tabData(index).toInt() == kModelTabData) {
        showModelSpace(true);
      } else {
        switchSheet(index - kFirstSheetTab);
      }
    }
  });
  // A tab's menu, also for the right click's release that the workspace
  // keeps from the 3D view (mousePressEvent, mitcad#3644). The bar's scroll
  // buttons hand their menu request on to it: they cover a tab's end, but
  // are no tab, so they have none.
  // The Model tab has none: it is no sheet.
  connect(m_tabs, &QTabBar::customContextMenuRequested, this, [this](const QPoint& at) {
    const QWidget* over = m_tabs->childAt(at);
    const int tab = over == nullptr ? m_tabs->tabAt(at) : -1;
    sheetMenu(tab >= kFirstSheetTab ? tab - kFirstSheetTab : -1, m_tabs->mapToGlobal(at));
  });
  // The Model tab, the bar's first (mitcad#4737, owner's decisions of
  // 14.12.2026).
  setUpModelTab();
  bar->addWidget(m_tabs);
  m_addSheet = button(QStringLiteral("add"), QString(),
                      tr("Adds a sheet with a size, an orientation and a scale of its own"));
  m_addSheet->setToolButtonStyle(Qt::ToolButtonIconOnly);
  connect(m_addSheet, &QToolButton::clicked, this, [this] { addSheet(); });
  bar->addWidget(m_addSheet);
  bar->addStretch(1);
  m_sheetButton = button(QStringLiteral("settings"), tr("Sheet…"),
                         tr("The sheet's size, scale, projection, units, template and title block"));
  connect(m_sheetButton, &QToolButton::clicked, this, [this] { editSheet(); });
  bar->addWidget(m_sheetButton);
  m_addRevision = button(QStringLiteral("version-history"), tr("Add Revision…"),
                         tr("Adds a row to the drawing's revision table"));
  connect(m_addRevision, &QToolButton::clicked, this, [this] { addRevision(); });
  bar->addWidget(m_addRevision);
  // Snap to Grid (mitcad#4137), the ribbon's Sheet group's with
  // setRibbonTools: checked as the drawing's switch is.
  m_snapGridButton = button(QStringLiteral("snap-grid"), tr("Snap to Grid"),
                            tr("Views snap to the sheet's grid, annotations to their view's grid; Alt places freely"));
  m_snapGridButton->setCheckable(true);
  connect(m_snapGridButton, &QToolButton::clicked, this, [this](bool on) { setSnapGrid(on); });
  connect(this, &DrawingWorkspace::snapGridChanged, m_snapGridButton, [this](bool on) {
    const QSignalBlocker quiet(m_snapGridButton);
    m_snapGridButton->setChecked(on);
    // For the UI tests (mitcad#4276): the bar's button as it shows, when
    // that changes (a click checks it before the drawing says so).
    if (m_snapGridButton->isVisible() && m_snapGridLogged != static_cast<int>(on)) {
      m_snapGridLogged = static_cast<int>(on);
      qDebug().noquote() << QStringLiteral("Drawing bar Snap to Grid: %1")
                                .arg(on ? QStringLiteral("checked") : QStringLiteral("unchecked"));
    }
  });
  bar->addWidget(m_snapGridButton);

  // The tools by their groups, each group's buttons over its caption,
  // separated by lines (mitcad#725).
  QFont captionFont = font();
  captionFont.setPointSizeF(std::max(6.0 * uiTextScale(), captionFont.pointSizeF() * 0.85));
  const auto group = [&captionFont, toolRow](const QString& caption, const QList<QWidget*>& buttons,
                                       QList<QLabel*>& captions) {
    if (!captions.isEmpty()) {
      auto* line = new QFrame;
      line->setFrameShape(QFrame::VLine);
      line->setFrameShadow(QFrame::Sunken);
      toolRow->addWidget(line);
    }
    auto* box = new QWidget;
    auto* stack = new QVBoxLayout(box);
    stack->setContentsMargins(0, 0, 0, 0);
    stack->setSpacing(0);
    auto* row = new QHBoxLayout;
    row->setContentsMargins(0, 0, 0, 0);
    row->setSpacing(2);
    const QWidget* previous = nullptr;
    for (QWidget* b : buttons) {
      // Kept apart as on the ribbon (mitcad#6154, Ribbon::spaceApart): the
      // row's own spacing is part of the gap. In pieces of 1 px: a row with
      // too little room cuts its largest items first, a spacer as well as
      // a button, and one spacer of the whole gap was cut with the buttons.
      if (previous != nullptr && (previous->property(kSpacedApartProperty).toBool() ||
                                  b->property(kSpacedApartProperty).toBool())) {
        for (int px = row->spacing(); px < uiRoomSize(kKeptApartGap); ++px) {
          row->addSpacing(1);
        }
      }
      row->addWidget(b);
      previous = b;
    }
    stack->addLayout(row);
    auto* label = new QLabel(caption);
    label->setFont(captionFont);
    label->setAlignment(Qt::AlignHCenter);
    setRoleStyleSheet(label, ColorRole::TextSecondary); // quiet, not greyed (mitcad#6415)
    stack->addWidget(label);
    toolRow->addWidget(box);
    captions.append(label);
  };
  for (int g = 0; g < kToolGroups; ++g) {
    QList<QWidget*> buttons;
    for (const DrawingToolDef& tool : drawingTools()) {
      if (toolGroup(tool) != g) {
        continue;
      }
      QToolButton* b = button(tool.icon, tool.name, tool.tooltip);
      if (tool.iconOnly) {
        // Their icons, their names in their tooltips.
        b->setToolButtonStyle(Qt::ToolButtonIconOnly);
        b->setToolTip(QStringLiteral("%1: %2").arg(tool.name, tool.tooltip));
      }
      b->setCheckable(true);
      b->setProperty(kSpacedApartProperty, tool.spacedApart);
      const QString id = tool.id;
      connect(b, &QToolButton::clicked, this, [this, id] { startTool(id); });
      m_toolButtons.insert(tool.id, b);
      buttons.append(b);
    }
    group(toolGroupName(g), buttons, m_groupCaptions);
  }
  m_export = button(QStringLiteral("export"), tr("Export…"), tr("The drawing as PDF, SVG, DXF or DWG"));
  m_export->setPopupMode(QToolButton::InstantPopup);
  auto* formats = new QMenu(m_export);
  for (const auto& [format, label] :
       {std::pair{"pdf", QT_TRANSLATE_NOOP("mitcad::drawings::DrawingWorkspace", "PDF…")},
        std::pair{"svg", QT_TRANSLATE_NOOP("mitcad::drawings::DrawingWorkspace", "SVG…")},
        std::pair{"dxf", QT_TRANSLATE_NOOP("mitcad::drawings::DrawingWorkspace", "DXF…")},
        std::pair{"dwg", QT_TRANSLATE_NOOP("mitcad::drawings::DrawingWorkspace", "DWG…")}}) {
    const QString name = QString::fromLatin1(format);
    formats->addAction(tr(label), this, [this, name] { exportDrawing(name); });
  }
  // The 2D drafting as it is drawn and kept (mitcad#4748), to edit on in
  // another program: the model space and each sheet as a layout.
  QAction* draftingDxf = formats->addAction(tr("DXF with Model and Layouts…"), this, [this] { exportDrafting(); });
  draftingDxf->setObjectName(QStringLiteral("drawingExportDraftingDxf"));
  draftingDxf->setToolTip(tr("Writes the model space, and each sheet as a layout with its viewports, to edit on"));
  QAction* draftingDwg = formats->addAction(tr("DWG with Model and Layouts…"), this,
                                            [this] { exportDrafting(DraftingFile::Dwg); });
  draftingDwg->setObjectName(QStringLiteral("drawingExportDraftingDwg"));
  draftingDwg->setToolTip(tr("Writes the model space, and each sheet as a layout with its viewports, to edit on"));
  // Write Block (mitcad#5223): a block, objects or the model space alone.
  QAction* writeBlockAction = formats->addAction(tr("Write Block…"), this, [this] { writeBlock(); });
  writeBlockAction->setObjectName(QStringLiteral("drawingWriteBlock"));
  writeBlockAction->setToolTip(tr("Writes a block, selected objects or the model space as a drawing file of its own"));
  // Include View Warnings (mitcad#3649): the out-of-date views' markers in
  // the files, for review copies; off by default.
  formats->addSeparator();
  m_viewWarningsAction = formats->addAction(tr("Include View Warnings"));
  m_viewWarningsAction->setObjectName(QStringLiteral("drawingExportViewWarnings"));
  m_viewWarningsAction->setCheckable(true);
  m_viewWarningsAction->setToolTip(tr("Writes the out-of-date views' warning markers into the exported files"));
  connect(m_viewWarningsAction, &QAction::toggled, this, [this](bool on) { setIncludeViewWarnings(on); });
  // Fillable Inspection Fields (mitcad#6963): an inspection table's blank
  // cells as fields of the PDF's form; on unless it is taken off.
  QAction* fillable = formats->addAction(tr("Fillable Inspection Fields"));
  fillable->setObjectName(QStringLiteral("drawingExportFillableFields"));
  fillable->setCheckable(true);
  fillable->setChecked(m_fillableFields);
  fillable->setToolTip(tr("Writes the inspection table's blank cells as fields to fill in the PDF file"));
  connect(fillable, &QAction::toggled, this, [this](bool on) { setFillableFields(on); });
  connect(this, &DrawingWorkspace::fillableFieldsChanged, fillable, [fillable](bool on) {
    const QSignalBlocker quiet(fillable);
    fillable->setChecked(on);
  });
  m_export->setMenu(formats);
  group(tr("Export"), {m_export}, m_groupCaptions);
  toolRow->addStretch(1);
  // A cut sheet's row (mitcad#853): Add Parts… and its export as DXF or
  // SVG, with the parts' names on the layer LABEL or not.
  m_addParts = button(QStringLiteral("add"), tr("Add Components…"), addPartsTip());
  connect(m_addParts, &QToolButton::clicked, this, [this] { addParts(); });
  cutRow->addWidget(m_addParts);
  m_cutExport = button(QStringLiteral("export"), tr("Export…"), tr("The components' outlines at 1:1 as DXF or SVG"));
  m_cutExport->setPopupMode(QToolButton::InstantPopup);
  auto* cutFormats = new QMenu(m_cutExport);
  QAction* cutPdf = cutFormats->addAction(tr("PDF…"), this, [this] { exportDrawing(QStringLiteral("pdf")); });
  QAction* cutDxf = cutFormats->addAction(tr("DXF…"), this, [this] { exportDrawing(QStringLiteral("dxf")); });
  cutFormats->addAction(tr("SVG…"), this, [this] { exportDrawing(QStringLiteral("svg")); });
  cutFormats->addSeparator();
  m_cutLabelsAction = cutFormats->addAction(tr("Component Names on the LABEL Layer"));
  m_cutLabelsAction->setCheckable(true);
  connect(m_cutLabelsAction, &QAction::toggled, this, [this](bool on) { setCutLabels(on); });
  // A saw plan's pages are printed, not cut from: no DXF, no layer.
  connect(cutFormats, &QMenu::aboutToShow, this, [this, cutPdf, cutDxf] {
    cutPdf->setVisible(m_sawPlan);
    cutDxf->setVisible(!m_sawPlan);
    m_cutLabelsAction->setVisible(!m_sawPlan);
  });
  m_cutExport->setMenu(cutFormats);
  cutRow->addWidget(m_cutExport);
  cutRow->addStretch(1);
  column->addWidget(m_bar);
  // The bar moves in the workspace (the rows over the view's top grew or
  // shrank, a card beside it): its places logged again.
  new PlaceWatcher(m_bar, [this] { logButtons(); });

  // The sheet and the panel beside it.
  auto* body = new QHBoxLayout;
  body->setContentsMargins(0, 0, 0, 0);
  body->setSpacing(0);
  m_sheetView = new DrawingSheetView;
  body->addWidget(m_sheetView, 1);
  // The model space's drawing area in the sheet's place (mitcad#4737).
  setUpDraftCanvas(body);
  m_panel = new QWidget;
  m_panel->setObjectName(QStringLiteral("drawingPanel"));
  // Its width as it was left (mitcad#1692); its edge toward the sheet
  // drags it wider or narrower, in both layouts. A base view's open Shows
  // list widens it while its names need more (mitcad#5377, fitPanelWidth).
  {
    const QVariant saved = QSettings().value(QLatin1String(kPanelWidthKey));
    m_panelChosenWidth =
        std::clamp(saved.isValid() ? saved.toInt() : kPanelDefaultWidth, kPanelMinWidth, kPanelMaxWidth);
    fitPanelWidth();
    if (saved.isValid()) {
      qDebug().noquote() << QStringLiteral("Drawing panel width %1 (remembered)").arg(m_panelChosenWidth);
    }
  }
  new PanelEdgeGrip(
      m_panel,
      [this](int width) {
        m_panelChosenWidth = width;
        fitPanelWidth();
        capFormLabels();
      },
      [this](int width) {
        m_panelChosenWidth = width;
        fitPanelWidth();
        capFormLabels();
        QSettings().setValue(QLatin1String(kPanelWidthKey), width);
        qDebug().noquote() << QStringLiteral("Drawing panel width %1 remembered").arg(width);
        QTimer::singleShot(0, this, [this] { logButtons(); });
      });
  auto* panel = new QVBoxLayout(m_panel);
  panel->setContentsMargins(8, 8, 8, 8);
  m_panelTitle = new QLabel;
  m_panelTitle->setFont(bold);
  panel->addWidget(m_panelTitle);
  // Its fields under its title, in a scroll area that scrolls them up and
  // down (never sideways) only where the screen has no room for them all
  // (PanelScroll, GitHub mitcad/Mitcad#694), and in a window lower than
  // they need (mitcad#2498, GitHub mitcad/Mitcad#703): no field overlaps
  // another, each stays reachable. See-through: the panel's own background
  // shows.
  auto* scroll = new PanelScroll;
  m_panelScroll = scroll;
  scroll->setObjectName(QStringLiteral("drawingPanelScroll"));
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  auto* fields = new QWidget;
  fields->setObjectName(QStringLiteral("drawingPanelFields"));
  // An explicit minimum width: the scroll area makes the fields as wide as
  // its viewport, not as wide as they ask.
  fields->setMinimumWidth(1);
  auto* fieldColumn = new QVBoxLayout(fields);
  fieldColumn->setContentsMargins(0, 0, 0, 0);
  // Its least width left to the panel: its column gives it the height it
  // needs at the width it gets (PanelForm, mitcad#4758).
  auto* form = new PanelForm;
  // Its rows moved by their wraps and minimums (mitcad#5501), set after a
  // layout pass: their places logged again, as after a scroll.
  form->relaid = [this] { QTimer::singleShot(0, this, [this] { logButtons(); }); };
  m_form = form;
  // Its fields take the panel's width on every platform (macOS's style
  // keeps them at their size otherwise), as a command's panel does: a
  // wider panel widens a base view's Shows (mitcad#1692).
  m_form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  fieldColumn->addLayout(m_form);
  fieldColumn->addStretch(1);
  scroll->setWidget(fields);
  scroll->viewport()->setAutoFillBackground(false);
  fields->setAutoFillBackground(false);
  keepUnscrolledSideways(scroll);
  // The scroll bar's room always kept, as a parameter form keeps it
  // (mitcad#5381, docs/ui-reference/forms.md): the fields keep their width
  // whether or not the bar shows, a gap before it; where the style draws
  // its bars over the content (transient bars) the viewport keeps its
  // width anyway, and the gap alone is kept.
  const auto keepBarRoom = [scroll, fieldColumn](int minimum, int maximum) {
    constexpr int kGap = 6;
    const QScrollBar* bar = scroll->verticalScrollBar();
    const bool transient = scroll->style()->styleHint(QStyle::SH_ScrollBar_Transient, nullptr, bar) != 0;
    const int room = transient || maximum > minimum ? 0 : bar->sizeHint().width();
    fieldColumn->setContentsMargins(0, 0, room + kGap, 0);
  };
  keepBarRoom(0, 0);
  connect(scroll->verticalScrollBar(), &QScrollBar::rangeChanged, fields, keepBarRoom);
  panel->addWidget(scroll, 1);
  // A click on a field of it gives the field the keys (mitcad#1841).
  new PanelFieldFocus(fields);
  // The fields scrolled, or their view higher or lower (the window
  // resized, mitcad#2498): their places logged again.
  connect(scroll->verticalScrollBar(), &QScrollBar::valueChanged, this,
          [this] { QTimer::singleShot(0, this, [this] { logButtons(); }); });
  new PlaceWatcher(scroll->viewport(), [this] { logButtons(); });
  body->addWidget(m_panel);
  // The Sketch Palette's column (mitcad#5845): shown, beside the panel,
  // while the Design sketch editor edits a drawing sketch on the sheet; the
  // window puts the palette into it (MainWindow::openSheetSketch).
  m_sketchPaletteColumn = new QWidget;
  m_sketchPaletteColumn->setObjectName(QStringLiteral("drawingSketchPalette"));
  {
    auto* paletteColumn = new QVBoxLayout(m_sketchPaletteColumn);
    paletteColumn->setContentsMargins(0, 0, 0, 0);
    paletteColumn->setSpacing(0);
  }
  m_sketchPaletteColumn->hide();
  body->addWidget(m_sketchPaletteColumn);
  column->addLayout(body, 1);
  // The 2D drafting command line under the sheet (mitcad#4735).
  setUpDraftCommandLine(column);

  connect(m_sheetView, &DrawingSheetView::viewSelected, this, [this] { selectionFollowed(); });
  // Ctrl+click on a view's edge picks it for Edit Line (mitcad#5933); a
  // click that selects something else than their view (the right click
  // that opens their menu selects it) lets the picked edges go.
  m_sheetView->setEdgeToggle([this](int view, QPointF at) { return toggleLineEdge(view, at); });
  // Looked at once the click's whole change of the selection is made.
  const auto selectionMoved = [this] {
    QTimer::singleShot(0, this, [this] {
      if (m_lineEdgesView != 0 && (m_sheetView->selectedAnnotation() != 0 ||
                                   !m_sheetView->selectedViews().contains(m_lineEdgesView))) {
        clearLineEdges();
      }
    });
  };
  connect(m_sheetView, &DrawingSheetView::viewSelected, this, selectionMoved);
  connect(m_sheetView, &DrawingSheetView::annotationSelected, this, selectionMoved);
  // Shaded areas left out that the sheet does not hold (mitcad#4558): asked
  // again, with them.
  connect(m_sheetView, &DrawingSheetView::shadingMissing, this, [this] { refresh(); });
  // A view's out-of-date marker (mitcad#3649): the view selected, its panel
  // scrolled to Update from Model, which takes the keys.
  connect(m_sheetView, &DrawingSheetView::staleMarkerClicked, this, [this](int id) {
    selectNow(id, 0);
    afterEvent([this, id] {
      if (!isOpen() || m_sheetView->selectedView() != id) {
        return;
      }
      auto* update = m_panel->findChild<QPushButton*>(QStringLiteral("drawingViewUpdate"));
      if (update == nullptr) {
        return;
      }
      m_panelScroll->ensureWidgetVisible(update);
      update->setFocus(Qt::OtherFocusReason);
      qDebug().noquote() << QStringLiteral("Drawing view %1 Update from Model shown").arg(id);
    });
  });
  connect(m_sheetView, &DrawingSheetView::viewMoved, this, &DrawingWorkspace::viewMoved);
  connect(m_sheetView, &DrawingSheetView::picked, this, &DrawingWorkspace::picked);
  connect(m_sheetView, &DrawingSheetView::deleteRequested, this, &DrawingWorkspace::deleteView);
  connect(m_sheetView, &DrawingSheetView::pickRequested, this, &DrawingWorkspace::pickRequested);
  connect(m_sheetView, &DrawingSheetView::annotationSelected, this, [this] { selectionFollowed(); });
  connect(m_sheetView, &DrawingSheetView::annotationMoved, this, &DrawingWorkspace::annotationMoved);
  connect(m_sheetView, &DrawingSheetView::annotationTipMoved, this, &DrawingWorkspace::annotationTipMoved);
  connect(m_sheetView, &DrawingSheetView::tableColumnResized, this, &DrawingWorkspace::tableColumnResized);
  connect(m_sheetView, &DrawingSheetView::noteWidthDragged, this, &DrawingWorkspace::noteWidthDragged);
  connect(m_sheetView, &DrawingSheetView::pageFrameDragged, this, &DrawingWorkspace::pageFrameDragged);
  // A custom table's cells and rows on the sheet (mitcad#5430).
  connect(m_sheetView, &DrawingSheetView::tableRowResized, this, &DrawingWorkspace::customTableRowResized);
  connect(m_sheetView, &DrawingSheetView::tableCellChosen, this, &DrawingWorkspace::customTableCellChosen);
  connect(m_sheetView, &DrawingSheetView::tableCellTyped, this, &DrawingWorkspace::customTableCellTyped);
  // An inspection table's (mitcad#6963).
  connect(m_sheetView, &DrawingSheetView::inspectionCellTyped, this, &DrawingWorkspace::inspectionCellTyped);
  connect(m_sheetView, &DrawingSheetView::annotationDeleteRequested, this, &DrawingWorkspace::deleteAnnotation);
  connect(m_sheetView, &DrawingSheetView::detailCircleMoved, this, [this](int view, QPointF center) {
    run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
         {QStringLiteral("drawing"), m_drawing},
         {QStringLiteral("view"), view},
         {QStringLiteral("center"), QJsonArray{center.x(), center.y()}}});
  });
  // A view's label dragged (mitcad#1909): kept as its offset from its place.
  // Its anchor on the sheet's grid while Snap to Grid is on (mitcad#4635);
  // with Shift or Alt where it is dropped.
  connect(m_sheetView, &DrawingSheetView::viewLabelMoved, this, [this](int view, QPointF delta) {
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    if (const std::optional<QPointF> snapped = labelSnap(view, -1, delta, freely)) {
      delta = *snapped;
      const QPointF to = labelAnchor(view, -1).value_or(QPointF()) + delta;
      qDebug().noquote() << QStringLiteral("Drawing view %1 label moved to %2,%3: on the %4 mm grid")
                                .arg(view)
                                .arg(millimetres(to.x()), millimetres(to.y()), millimetres(m_gridStep));
    }
    run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
         {QStringLiteral("drawing"), m_drawing},
         {QStringLiteral("view"), view},
         {QStringLiteral("label_move"), QJsonArray{delta.x(), delta.y()}}});
  });
  // A label's or a letter's anchor while it is dragged (mitcad#4635).
  connect(m_sheetView, &DrawingSheetView::labelDragged, this,
          [this](int view, int letter, QPointF delta, bool freely) {
            const std::optional<QPointF> snapped = labelSnap(view, letter, delta, freely);
            m_sheetView->setLabelDragSnap(snapped.has_value(), snapped.value_or(delta));
          });
  // A section's letter dragged on its parent's cutting line (mitcad#3466):
  // kept as its offset from behind its own arrow, the other letter staying.
  // A detail's letter beside its circle likewise (mitcad#4635); each on the
  // sheet's grid while Snap to Grid is on.
  connect(m_sheetView, &DrawingSheetView::sectionLetterMoved, this, [this](int view, int end, QPointF delta) {
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    if (const std::optional<QPointF> snapped = labelSnap(view, end, delta, freely)) {
      delta = *snapped;
      const QPointF to = labelAnchor(view, end).value_or(QPointF()) + delta;
      qDebug().noquote() << QStringLiteral("Drawing view %1 letter %2 moved to %3,%4: on the %5 mm grid")
                                .arg(view)
                                .arg(end)
                                .arg(millimetres(to.x()), millimetres(to.y()), millimetres(m_gridStep));
    }
    run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
         {QStringLiteral("drawing"), m_drawing},
         {QStringLiteral("view"), view},
         {QStringLiteral("letter_move"),
          QJsonObject{{QStringLiteral("end"), end}, {QStringLiteral("by"), QJsonArray{delta.x(), delta.y()}}}}});
  });
  // A selected section's line dragged on its parent (mitcad#3954): the same
  // view's line drawn again, a straight one by its two ends, one of more
  // legs by its corners.
  connect(m_sheetView, &DrawingSheetView::sectionLineEdited, this, [this](int view, QVector<QPointF> corners) {
    QString kind;
    for (const SheetView& v : m_sheetView->views()) {
      if (v.id == view) {
        kind = v.cutKind;
      }
    }
    QJsonArray points;
    for (const QPointF& p : corners) {
      points.append(QJsonArray{p.x(), p.y()});
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("view"), view}};
    if (kind == QStringLiteral("straight") && corners.size() == 2) {
      command.insert(QStringLiteral("line"), points);
    } else {
      command.insert(QStringLiteral("path"), points);
    }
    run(command);
  });
  // A selected section's depth line dragged on its parent (mitcad#6983): the
  // depth to where it was dropped, which the model measures behind the leg.
  connect(m_sheetView, &DrawingSheetView::sectionDepthDragged, this, [this](int view, int leg, QPointF to) {
    run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
         {QStringLiteral("drawing"), m_drawing},
         {QStringLiteral("view"), view},
         {QStringLiteral("depth"),
          QJsonObject{{QStringLiteral("leg"), leg}, {QStringLiteral("to"), QJsonArray{to.x(), to.y()}}}}});
  });
  // A selected section's arrow dragged along its end leg (mitcad#3954), its
  // letter following, the cut staying.
  // In whole steps of the grid while Snap to Grid is on (mitcad#5970).
  connect(m_sheetView, &DrawingSheetView::sectionArrowMoved, this, [this](int view, int end, double by) {
    if (m_sheetView->arrowSnapped()) {
      qDebug().noquote() << QStringLiteral("Drawing view %1 arrow %2 moved by %3 mm: on the %4 mm grid")
                                .arg(view)
                                .arg(end)
                                .arg(millimetres(by), millimetres(m_gridStep));
    }
    run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
         {QStringLiteral("drawing"), m_drawing},
         {QStringLiteral("view"), view},
         {QStringLiteral("arrow_move"), QJsonObject{{QStringLiteral("end"), end}, {QStringLiteral("by"), by}}}});
  });
  // A selected drawn line's or arc's end handle dragged (mitcad#5003).
  connect(m_sheetView, &DrawingSheetView::sketchEndDragged, this, &DrawingWorkspace::sketchEndDragged);
  // A selected drawn rectangle's corner handle dragged (mitcad#5357).
  connect(m_sheetView, &DrawingSheetView::rectangleCornerDragged, this, &DrawingWorkspace::rectangleCornerDragged);
  connect(m_sheetView, &DrawingSheetView::toolCancelled, this, [this] { escape(); });
  connect(m_sheetView, &DrawingSheetView::placing, this, [this] {
    if (m_tool != nullptr) {
      // One pick of the Dimension tool's Auto (mitcad#1272): a second
      // pick still comes.
      m_sheetView->setHint(picksWhilePlacing()
                               ? tr("Click where the dimension goes, or a second edge, circle or corner "
                                    "(Shift: no snap)")
                               : m_tool->placeHint);
    }
  });
  // The clicks of a line or an arc drawn outside the model snap to the
  // view's points (mitcad#1272).
  m_sheetView->setPointSnap([this](int view, const QPointF& at) { return snapPoint(view, at); });
  // Auxiliary View's first click (mitcad#5184): the straight edge there, or
  // the status bar says what to click.
  m_sheetView->setEdgeLine([this](int view, const QPointF& at) -> std::optional<QLineF> {
    const std::optional<QLineF> line = straightEdgeAt(view, at);
    if (!line) {
      setStatus(tr("Click a straight edge"), true);
    }
    return line;
  });
  // The straight edge under Section View's first click, and under a dragged
  // end of a section's line, lends its direction to the angle snap
  // (mitcad#6983).
  m_sheetView->setEdgeDirectionAt([this](int view, const QPointF& at) {
    if (view > 0 && isOpen() && !m_host.modelBusy()) {
      hoverEdgeDirection(view, at);
    }
  });
  // And to the drawing's grid while Snap to Grid is on (mitcad#4635), as a
  // break's sides and a detail's circle; a break's two sides at one place
  // and a detail's edge on its middle are clicked again.
  m_sheetView->setGridSnap([this](int view, const QPointF& at) { return gridClick(view, at); });
  // A section's line's clicks and its dragged corners and legs, near no
  // point of the parent (mitcad#6124).
  m_sheetView->setSectionGrid([this](const QPointF& at, const std::optional<QPointF>& slide) {
    return sectionGrid(at, slide);
  });
  // A viewing arrow's drag in whole steps of the grid (mitcad#5970).
  m_sheetView->setArrowSnap([this](int view, int end, double by) { return arrowSnap(view, end, by); });
  m_sheetView->setPickRefused(
      [this](const ToolPicks& picks, const QPointF& next) { return pickRefused(picks, next); });
  m_sheetView->setParentRefused([this](int view) { return parentRefused(view); });
  // A press held still lists the references under it (mitcad#3190).
  m_sheetView->setPickHold(
      [this](int view, const QPointF& at, const QPoint& pointer) { return openPickList(view, at, pointer); });
  // The Dimension tool's right-click menu over a circle or an arc
  // (mitcad#4285), and its direction menu while both measured picks are
  // placed (mitcad#5674); Re-attach's of a dimension while it asks one of
  // them (mitcad#6962); elsewhere the right click is the tool's Esc.
  m_sheetView->setToolMenu([this](int view, const QPointF& at, const QPoint& global) {
    return openTangentMenu(view, at, global) || openDirectionMenu(view, at, global);
  });
  // A middle click finishes Re-attach's Auto on its first pick alone
  // (mitcad#5674); elsewhere the middle button pans.
  m_sheetView->setMiddleClick([this] { return finishReattachAlone(); });
  // mitcad#725: hover, several selected, the sheet's menu, a note's text.
  connect(m_sheetView, &DrawingSheetView::hoverRequested, this, &DrawingWorkspace::hoverRequested);
  connect(m_sheetView, &DrawingSheetView::selectionChanged, this, [this] { selectionFollowed(); });
  connect(m_sheetView, &DrawingSheetView::selectionMoved, this, &DrawingWorkspace::selectionMoved);
  connect(m_sheetView, &DrawingSheetView::deleteSelectionRequested, this, &DrawingWorkspace::deleteSelection);
  connect(m_sheetView, &DrawingSheetView::contextMenuRequested, this, &DrawingWorkspace::contextMenu);
  // Copy and Paste of drawing items (mitcad#3651).
  connect(m_sheetView, &DrawingSheetView::copyRequested, this, &DrawingWorkspace::copySelection);
  connect(m_sheetView, &DrawingSheetView::pasteRequested, this, [this](QPointF at, bool atPointer) {
    pasteItems(atPointer ? std::optional<QPointF>(at) : std::nullopt);
  });
  // The title block editor's clicks (mitcad#1625): its panel follows its
  // tool and selection.
  connect(m_sheetView, &DrawingSheetView::titleBlockEdited, this, [this] {
    showHint();
    fillPanel();
  });
  connect(m_sheetView, &DrawingSheetView::annotationDoubleClicked, this, [this](int id) {
    // After the click's events: the dialog has an event loop of its own.
    afterEvent([this, id] {
      editNoteText(id);
      openShownPage(id); // a page of the Notebook (mitcad#8137)
    });
  });
  // A sheet drawn in a job (mitcad#1997): its note after 400 ms, as the
  // progress dialog comes for a command's job.
  m_drawNoteTimer = new QTimer(this);
  m_drawNoteTimer->setSingleShot(true);
  m_drawNoteTimer->setInterval(400);
  connect(m_drawNoteTimer, &QTimer::timeout, this, [this] { m_sheetView->setBusyNote(tr("Drawing the views…")); });
  m_hoverTimer = new QTimer(this);
  m_hoverTimer->setSingleShot(true);
  m_hoverTimer->setInterval(60);
  connect(m_hoverTimer, &QTimer::timeout, this, &DrawingWorkspace::hoverPick);
  // Always show corners turned on or off, or its dots' size changed
  // (mitcad#1338): the open sheet's dots come, go or change at once.
  connect(&CornerDotsNotifier::instance(), &CornerDotsNotifier::changed, this, [this] {
    if (isOpen()) {
      showCornerDots();
    }
  });
  // A new view's preview while it is placed (mitcad#5931,
  // DrawingWorkspaceViewPreview.cpp): the pointer's moves, the job asked
  // once it rests, Preview drawing views while placing turned off (the
  // preview shown goes at once) or on (it comes with the next move).
  m_viewPreviewsOn = viewPreviewsWhilePlacing();
  m_viewPreviewTimer = new QTimer(this);
  m_viewPreviewTimer->setSingleShot(true);
  connect(m_viewPreviewTimer, &QTimer::timeout, this, [this] { startViewPreviewJob(m_viewPreviewGeneration); });
  connect(m_sheetView, &DrawingSheetView::viewPlacingMoved, this, &DrawingWorkspace::viewPreviewMoved);
  connect(&ViewPreviewsNotifier::instance(), &ViewPreviewsNotifier::changed, this, [this] {
    m_viewPreviewsOn = viewPreviewsWhilePlacing();
    dropViewPreviews();
    qDebug().noquote() << QStringLiteral("Drawing view previews %1")
                              .arg(m_viewPreviewsOn ? QStringLiteral("on") : QStringLiteral("off"));
  });
  // Dimension spacing (mitcad#1173).
  m_snapTimer = new QTimer(this);
  m_snapTimer->setSingleShot(true);
  m_snapTimer->setInterval(30);
  connect(m_snapTimer, &QTimer::timeout, this, [this] {
    if (m_snapPending) {
      m_snapPending = false;
      snapNow();
      m_snapTimer->start();
    }
  });
  connect(m_sheetView, &DrawingSheetView::placingMoved, this,
          [this](QPointF at, bool freely) { snapRequested(0, at, freely); });
  connect(m_sheetView, &DrawingSheetView::annotationDragged, this, &DrawingWorkspace::snapRequested);
  // A drag Esc ended (mitcad#4659): its snaps are not asked any more.
  connect(m_sheetView, &DrawingSheetView::dragCancelled, this, [this] {
    m_snapTimer->stop();
    m_snapPending = false;
    m_loggedSnap.clear();
    m_snapAnnotation = 0;
    m_snapView = 0;
    m_snapSelection = false;
  });
  // A view dragged alone while Snap to Grid is on (mitcad#4137).
  connect(m_sheetView, &DrawingSheetView::viewDragged, this, &DrawingWorkspace::viewSnapRequested);
  connect(m_sheetView, &DrawingSheetView::selectionDragged, this, &DrawingWorkspace::selectionSnapRequested);

  hide();
  viewer->installEventFilter(this);
  // The cards over the view may move: the workspace follows.
  connect(viewer, &OcctViewer::viewChanged, this, [this] {
    if (isVisible()) {
      place();
    }
  });
  // The cards at its sides move or change size (the browser opened or
  // folded): the drawing keeps beside them, its places logged again.
  connect(viewer, &OcctViewer::coveredChanged, this, [this] {
    if (isVisible()) {
      place();
    }
  });
}

bool DrawingWorkspace::open(const QString& uid) {
  // Another drawing: the title block editor of this one ends, its changes
  // asked about before (mayDropTitleBlock, mitcad#6418).
  if (m_blockEditor && uid != m_drawing) {
    finishTitleBlock(false);
  }
  if (uid != m_drawing) {
    leaveOpenSketch(QStringLiteral("another drawing"));
  }
  const QString previous = m_drawing;
  // Another drawing: Shows as it was before the selection's (mitcad#2399).
  if (!m_selectionDrawing.isEmpty() && uid != m_selectionDrawing) {
    dropSelectionSubject();
  }
  m_drawing = uid;
  // The alias file read again when the command line next takes the keys:
  // the design may be another (mitcad#4735).
  m_draftAliasesRead = false;
  if (uid != previous) {
    // The sheet shown again, its drafting tiles another drawing's
    // (mitcad#4737).
    showModelSpace(false);
    m_paperTiles.clear();
    m_viewportTiles.clear();
    m_shownSheet = QJsonObject();
    m_shownSheetKey.clear();
    dropSheetSelection();
    m_draftSnapChanges = QJsonObject(); // the other drawing's (mitcad#7755)
    m_sheet = 0;
    m_tool = nullptr;
    m_problems.clear();
    m_pendingView = 0;
    m_pendingAnnotation = 0;
    m_pastedViews.clear();
    m_pastedAnnotations.clear();
  }
  place();
  show();
  raise();
  // The view's own controls (the home button, the cube's arrows) raise
  // themselves when the view's size or insets change: the drawing goes back
  // above them at once (eventFilter; mitcad#1008: the home button showed
  // over Sheet…). Not the version watermark (mitcad#1209), which stays over
  // the sheet's lower right, nor the Start page, which goes above the
  // drawing while both show (one opened from the page): each would raise
  // itself over the other without end (mitcad#6380).
  for (QWidget* overlay : m_viewer->findChildren<QWidget*>(Qt::FindDirectChildrenOnly)) {
    if (overlay != this && qobject_cast<VersionWatermark*>(overlay) == nullptr &&
        qobject_cast<StartPage*>(overlay) == nullptr) {
      overlay->installEventFilter(this);
    }
  }
  refresh();
  if (!isOpen()) {
    return false;
  }
  // Another drawing, or one opened again, shows its whole sheet; the model's
  // later answers keep a zoom or a pan (mitcad#751).
  if (uid != previous) {
    m_sheetView->fit();
  }
  // The images of its tiles found against the design's folder (mitcad#5219).
  setDraftingImageFolder(m_host.documentFolder());
  // Opened with nothing selected and no tool.
  m_sheetView->clearSelection();
  setTool(nullptr);
  m_sheetView->setFocus(Qt::OtherFocusReason);
  const int sheets = static_cast<int>(m_answer.value(QStringLiteral("sheets")).toArray().size());
  qDebug().noquote() << QStringLiteral("Drawing opened: %1 %2, sheet %3 of %4")
                            .arg(m_drawing, m_name)
                            .arg(m_sheet + 1)
                            .arg(sheets);
  QTimer::singleShot(0, this, [this] { logButtons(); });
  // Its shape font substitutions reported once (mitcad#4903).
  afterEvent([this] { reportDraftFonts(); });
  return true;
}

bool DrawingWorkspace::leaveDrawing() {
  if (!mayDropTitleBlock(TitleBlockLoss::Drawing)) {
    return false;
  }
  closeDrawing();
  return true;
}

void DrawingWorkspace::closeDrawing() {
  if (!isOpen()) {
    hide();
    return;
  }
  if (m_blockEditor) {
    finishTitleBlock(false);
  }
  m_pendingBlock.clear();
  // Plot to Sheet or Model Space View ends as Esc ends it, a model space
  // view's inside is left (mitcad#5584).
  if (m_plot.active) {
    m_draftLine->cancel();
  }
  m_insideViewport = 0;
  m_frameDragView = 0;
  dropViewPreviews();
  // An open drawing sketch is finished, its steps one (mitcad#5811).
  finishDrawingSketch();
  endConvertPick();
  // The Object snap menu's choices last while the drawing is open
  // (mitcad#7755).
  m_draftSnapChanges = QJsonObject();
  m_drawing.clear();
  m_drawnSheet.clear();
  dropSelectionSubject();
  // A sheet drawn in a job is no longer wanted (mitcad#1997), nor what its
  // picks need: their projections stop too (mitcad#8169).
  ++m_drawGeneration;
  makeWay(true);
  m_drawNoteTimer->stop();
  m_sheetView->setBusyNote(QString());
  m_tool = nullptr;
  m_sheetView->setHint(QString());
  hide();
  qDebug().noquote() << QStringLiteral("Drawing closed");
  emit toolChanged(QString());
  emit closed();
}

void DrawingWorkspace::makeWay(bool leaving) {
  stopViewPreviewJob();
  m_host.stopQueryInJob(picksJob(), this);
  if (leaving) {
    m_host.stopQueryInJob(sheetJob(), this);
  }
}

void DrawingWorkspace::refresh() {
  if (!isOpen()) {
    return;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet}};
  const QString title = m_title ? m_title() : QString();
  if (!title.isEmpty()) {
    query.insert(QStringLiteral("title"), title);
  }
  // A cut sheet's cutting paths over its parts (mitcad#2553).
  if (m_cuttingPaths) {
    query.insert(QStringLiteral("cutting_paths"), true);
  }
  // The model space viewports drawn from their drafting tiles, not the
  // sheet's items (mitcad#4737, showSheetDrafting).
  query.insert(QStringLiteral("drafting_drawn"), true);
  // The shaded views the sheet holds (mitcad#4558): their areas are not
  // sent again while they are unchanged, so that an annotation's edit on a
  // shaded assembly sheet reads, shows and paints its lines only.
  m_sheetView->setShadeScope(sheetKey());
  query.insert(QStringLiteral("known_shading"), m_sheetView->knownShading());
  // From the projection cache when it holds every view (mitcad#1997): a
  // sheet whose views the kernel has to project is drawn in a job, as is
  // one with more new shaded areas than kSyncShadedAreas (mitcad#4558: read
  // off the window's thread).
  QJsonObject cached = query;
  cached.insert(QStringLiteral("cached"), true);
  cached.insert(QStringLiteral("shade_limit"), kSyncShadedAreas);
  QJsonObject answer;
  try {
    answer = readModel().queryObject(cached);
  } catch (const std::exception& e) {
    sheetGone(QString::fromUtf8(e.what()));
    return;
  }
  // A sheet drawn in a job for an earlier refresh is not wanted now.
  ++m_drawGeneration;
  if (answer.value(QStringLiteral("uncached")).toBool()) {
    if (answer.contains(QStringLiteral("shaded_areas"))) {
      qDebug().noquote() << QStringLiteral("Drawing sheet's shading read in a job: %1 shaded areas")
                                .arg(answer.value(QStringLiteral("shaded_areas")).toInteger());
    }
    // Another sheet than the one drawn: its paper and title meanwhile.
    if (m_drawnSheet != QStringLiteral("%1/%2").arg(m_drawing).arg(m_sheet)) {
      showSheet(answer);
    }
    drawInJob(query);
    return;
  }
  m_drawNoteTimer->stop();
  m_sheetView->setBusyNote(QString());
  logProjections(answer);
  showSheet(answer);
}

void DrawingWorkspace::sheetGone(const QString& why) {
  // The title block edited on it ends with it: its Done would write to a
  // sheet that is not there. Undo, Redo and Delete kept its changes or asked
  // about them before (mitcad#6420); by any other way they are lost here,
  // which is said once the drawing shows what is left.
  const bool lost = titleBlockChanged();
  if (m_blockEditor) {
    finishTitleBlock(false);
  }
  // A sheet that is gone (an undo): the first one; a drawing that is
  // gone: back to the model.
  if (m_sheet > 0) {
    m_sheet = 0;
    dropPicks();
    refresh();
  } else {
    qDebug().noquote() << QStringLiteral("Drawing %1 is gone: %2").arg(m_drawing, logname::text(why));
    closeDrawing();
  }
  if (lost) {
    qDebug().noquote() << QStringLiteral("Title block changes: lost with their sheet");
    setStatus(tr("The sheet whose title block you were editing is gone, and the changes with it."), true);
  }
}

void DrawingWorkspace::drawInJob(const QJsonObject& query) {
  m_drawQuery = query;
  const int generation = m_drawGeneration;
  // Once the window's own refresh is done: its reads would make the job
  // give way at once.
  afterEvent([this, generation] { startDrawJob(generation); });
}

void DrawingWorkspace::startDrawJob(int generation) {
  if (generation != m_drawGeneration || !isOpen()) {
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this, generation] { startDrawJob(generation); });
    return;
  }
  const bool started = m_host.queryInJob(
      sheetJob(), m_drawQuery, this,
      [this, generation](const QJsonObject& answer, bool cancelled, const QString& error) {
        drawJobDone(generation, answer, cancelled, error);
      });
  if (!started) {
    // A host without jobs: drawn here, as before.
    QJsonObject answer;
    try {
      answer = readModel().queryObject(m_drawQuery);
    } catch (const std::exception& e) {
      sheetGone(QString::fromUtf8(e.what()));
      return;
    }
    logProjections(answer);
    showSheet(answer);
    return;
  }
  m_drawClock.start();
  if (!m_drawNoteTimer->isActive() && m_sheetView->busyNote().isEmpty()) {
    m_drawNoteTimer->start();
  }
  qDebug().noquote() << QStringLiteral("Drawing sheet drawn in a job: %1 sheet %2").arg(m_drawing).arg(m_sheet + 1);
}

void DrawingWorkspace::drawJobDone(int generation, const QJsonObject& answer, bool cancelled, const QString& error) {
  if (generation != m_drawGeneration || !isOpen()) {
    return; // a newer refresh asked again
  }
  if (cancelled) {
    // It gave way to the window's work: drawn when the model is free, the
    // views projected so far kept in the cache.
    qDebug().noquote() << QStringLiteral("Drawing sheet's job gave way after %1 ms").arg(m_drawClock.elapsed());
    m_host.whenIdle(this, [this, generation] {
      if (generation == m_drawGeneration && isOpen()) {
        refresh();
      }
    });
    return;
  }
  m_drawNoteTimer->stop();
  m_sheetView->setBusyNote(QString());
  if (!error.isEmpty()) {
    sheetGone(error);
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing sheet drawn in %1 ms in a job").arg(m_drawClock.elapsed());
  logProjections(answer);
  showSheet(answer);
}

void DrawingWorkspace::showSheet(const QJsonObject& answer) {
  m_answer = answer;
  // The model changed (a view placed, an undo): a view's preview is asked
  // again (mitcad#5931).
  dropViewPreviews();
  // An open drawing sketch's overlays as the model has it now (mitcad#5832).
  refreshSketchOverlay();
  // Show Dimension Drag Box, the drawing's setting (mitcad#3466).
  m_sheetView->setDragBox(answer.value(QStringLiteral("drag_box")).toBool());
  // Snap to Grid and its step, the drawing's settings (mitcad#4137); not on
  // a cut sheet.
  {
    const bool snaps = answer.value(QStringLiteral("snap_grid")).toBool() &&
                       answer.value(QStringLiteral("kind")).toString() != QStringLiteral("cut_sheet");
    m_gridStep = answer.value(QStringLiteral("grid")).toDouble(5.0);
    m_sheetView->setGrid(snaps, m_gridStep);
    if (snaps != m_snapGrid) {
      qDebug().noquote() << QStringLiteral("Drawing Snap to Grid is %1").arg(snaps ? QStringLiteral("on") : QStringLiteral("off"));
    }
    m_snapGrid = snaps;
    m_centersText = snaps && answer.value(QStringLiteral("center_dimension_text")).toBool();
    // Every sheet shown: the ribbon's entry follows the drawing opened too.
    emit snapGridChanged(snaps);
  }
  // The drafting snap toggles (owner's decisions of 14.12.2026).
  showDraftSnapSettings(answer.value(QStringLiteral("drafting_snaps")).toObject());
  // A cut sheet (mitcad#853): its row instead of the tools, one sheet.
  // A saw plan, one page per sheet layout, keeps the sheets' tabs.
  const bool cut = answer.value(QStringLiteral("kind")).toString() == QStringLiteral("cut_sheet");
  const bool saw = cut && answer.value(QStringLiteral("saw_plan")).toBool();
  if (cut != m_cutSheet || saw != m_sawPlan) {
    m_cutSheet = cut;
    m_sawPlan = saw;
    m_addParts->setVisible(!saw);
    m_cutExport->setToolTip(saw ? tr("The saw plan's pages as PDF or SVG")
                                : tr("The components' outlines at 1:1 as DXF or SVG"));
    // The ribbon's tab shows them instead (setRibbonTools).
    m_toolRow->setVisible(!cut && !m_ribbonPlace);
    m_cutRow->setVisible(cut && !m_ribbonPlace);
    m_addSheet->setVisible(!cut);
    // Sheet… and Add Revision… on the ribbon's DRAWING tab (mitcad#1990);
    // a cut sheet's Material… stays here.
    m_addRevision->setVisible(!cut && !m_ribbonPlace);
    m_snapGridButton->setVisible(!cut && !m_ribbonPlace);
    m_sheetButton->setVisible(cut || !m_ribbonPlace);
    m_tabs->setVisible(!cut || saw);
    m_tabs->setTabVisible(kModelTab, !cut);
    // A cut sheet has no drafting snaps.
    if (m_snapToggles != nullptr) {
      m_snapToggles->setVisible(!cut);
    }
    m_sheetButton->setText(saw ? tr("Edit Saw Plan…") : cut ? tr("Material…") : tr("Sheet…"));
    m_sheetButton->setToolTip(saw   ? tr("The parts, the sheets they are cut from and the saw")
                              : cut ? tr("The cut sheet's material: its width and height")
                                    : tr("The sheet's size, scale, projection, units, template and title block"));
    // Said once for the cut sheet opened, "none" too.
    m_cutWarnings = QStringLiteral("\n");
    m_toolsWidth = -1;
    if (m_tool == nullptr) {
      showHint();
    }
    QTimer::singleShot(0, this, [this] { logButtons(); });
  }
  m_name = answer.value(QStringLiteral("name")).toString();
  const QString component = answer.value(QStringLiteral("component_name")).toString();
  m_titleLabel->setText(answer.value(QStringLiteral("component")).toString() == QStringLiteral("C0")
                            ? m_name
                            : QStringLiteral("%1 › %2").arg(component, m_name));
  const QJsonArray sheets = answer.value(QStringLiteral("sheets")).toArray();
  // Tabs a drag has moved stay as the user put them until the button goes
  // up (mitcad#3187): the sheets' order then comes from the model.
  if (!m_tabsMoved) {
    m_updatingTabs = true;
    // The Model tab first (mitcad#4737), where a sheet's tab dragged before
    // it left it too.
    for (int i = 0; i < m_tabs->count(); ++i) {
      if (m_tabs->tabData(i).toInt() == kModelTabData) {
        if (i != kModelTab) {
          m_tabs->moveTab(i, kModelTab);
        }
        break;
      }
    }
    while (m_tabs->count() > sheets.size() + kFirstSheetTab) {
      m_tabs->removeTab(m_tabs->count() - 1);
    }
    for (int i = 0; i < sheets.size(); ++i) {
      const QString name = sheets.at(i).toObject().value(QStringLiteral("name")).toString();
      const int tab = i + kFirstSheetTab;
      if (tab < m_tabs->count()) {
        m_tabs->setTabText(tab, name);
      } else {
        m_tabs->addTab(name);
      }
      // Its sheet's place in the model, which a drag does not change.
      m_tabs->setTabData(tab, i);
    }
    m_tabs->setCurrentIndex(m_modelShown ? kModelTab : m_sheet + kFirstSheetTab);
    m_updatingTabs = false;
  }
  // The sheets with views out of date (mitcad#3649), the ones not shown
  // too: the warning's triangle on their tabs, how many in their tooltips
  // and accessible names.
  {
    QStringList marked;
    for (int i = 0; i < m_tabs->count(); ++i) {
      const int index = m_tabs->tabData(i).toInt();
      if (index < 0 || index >= sheets.size()) {
        continue;
      }
      const QJsonObject tabSheet = sheets.at(index).toObject();
      const QString name = tabSheet.value(QStringLiteral("name")).toString();
      const int stale = static_cast<int>(tabSheet.value(QStringLiteral("out_of_date_views")).toArray().size());
      const QString tip = stale > 0 ? tr("%n view(s) out of date", nullptr, stale) : QString();
      m_tabs->setTabIcon(i, stale > 0 ? noticeIcon(NoticeLevel::Warning) : QIcon());
      m_tabs->setTabToolTip(i, tip);
#if QT_CONFIG(accessibility)
      m_tabs->setAccessibleTabName(i, stale > 0 ? tr("%1, %2").arg(name, tip) : name);
#endif
      if (stale > 0) {
        marked << QStringLiteral("%1 (%2)").arg(name).arg(stale);
      }
    }
    const QString logged = QStringLiteral("Drawing sheet tabs out of date: %1")
                               .arg(marked.isEmpty() ? QStringLiteral("none") : marked.join(QStringLiteral(", ")));
    if (logged != m_loggedStaleTabs) {
      m_loggedStaleTabs = logged;
      qDebug().noquote() << logged;
    }
  }
  // Its minimum: the Model tab and the first three sheets' tabs whole (all
  // of them when fewer), so that a few sheets never hide under the scroll
  // buttons; many sheets scroll instead of pushing the bar past the view
  // (mitcad#725).
  int fewTabs = 0;
  for (int i = 0; i < std::min(kFirstSheetTab + 3, static_cast<int>(m_tabs->count())); ++i) {
    fewTabs += m_tabs->tabRect(i).width();
  }
  m_tabs->setMinimumWidth(std::min(fewTabs, m_tabs->sizeHint().width()));
  fitBarRow();
  const QJsonObject sheet = sheets.at(m_sheet).toObject();
  // Another drawing or sheet: the pick list's references are not on it
  // (mitcad#3190); the same sheet drawn again keeps them.
  if (pickListOpen() && m_pickChoiceSheet != sheetKey()) {
    closePickList(QStringLiteral("sheet changed"));
  }
  // Set again only when it changed; its drafting tiles asked for
  // (mitcad#4737).
  showSheetDrafting(sheet);
  // The sheets' tabs, the current one (its sheet's number; the Model tab
  // 0) and the sheet on the canvas with its views' ids, when they change:
  // they agree after a sheet is moved (mitcad#3187).
  {
    QStringList tabs;
    for (int i = kFirstSheetTab; i < m_tabs->count(); ++i) {
      tabs << m_tabs->tabText(i);
    }
    QStringList views;
    for (const QJsonValue& view : sheet.value(QStringLiteral("views")).toArray()) {
      views << QString::number(view.toObject().value(QStringLiteral("id")).toInteger());
    }
    const int current = m_tabs->currentIndex();
    const QString logged = QStringLiteral("Drawing sheet tabs: %1; current %2 %3; canvas %4, views %5")
                               .arg(tabs.join(QStringLiteral(" | ")))
                               .arg(current - kFirstSheetTab + 1)
                               .arg(m_tabs->tabText(current), sheet.value(QStringLiteral("name")).toString(),
                                    views.isEmpty() ? QStringLiteral("none") : views.join(QStringLiteral(", ")));
    if (logged != m_loggedTabs) {
      m_loggedTabs = logged;
      qDebug().noquote() << logged;
    }
  }
  refreshReattach();
  // A sheet not drawn yet (mitcad#1997, refresh) has no corners to show.
  const bool drawn = !answer.value(QStringLiteral("uncached")).toBool();
  m_drawnSheet = drawn ? QStringLiteral("%1/%2").arg(m_drawing).arg(m_sheet) : QString();
  if (drawn) {
    showCornerDots();
    // A balloon just re-attached says its number (mitcad#4574).
    sayReattachedBalloon();
  } else {
    m_sheetView->setCornerDots(QVector<QPointF>(), 0.0);
  }
  // A row of the Drawings card chosen on another sheet (mitcad#2620): its
  // item selected once the sheet lists it; one the drawn sheet lacks goes.
  if (m_pendingView != 0 || m_pendingAnnotation != 0) {
    const int view = m_pendingView;
    const int annotation = m_pendingAnnotation;
    if (!selectNow(view, annotation) && drawn) {
      m_pendingView = 0;
      m_pendingAnnotation = 0;
    }
  }
  // Edit Title Block asked for before the sheet was drawn (mitcad#6418).
  if (m_pendingBlock != sheetKey()) {
    m_pendingBlock.clear();
  } else if (drawn) {
    afterEvent([this] {
      const QString wanted = std::exchange(m_pendingBlock, QString());
      if (isOpen() && !wanted.isEmpty() && wanted == sheetKey()) {
        editTitleBlock(m_sheet);
      }
    });
  }
  // Items just pasted (mitcad#3651): selected once the sheet lists them.
  if (!m_pastedViews.isEmpty() || !m_pastedAnnotations.isEmpty()) {
    m_sheetView->selectItems(m_pastedViews, m_pastedAnnotations, false);
    if (m_sheetView->selectionSize() > 0 || drawn) {
      m_pastedViews.clear();
      m_pastedAnnotations.clear();
    }
  }
  // What was selected and is not on the sheet any more (deleted, another
  // sheet): the Drawings card's rows let it go too, so that its Delete is
  // for what the sheet shows selected (mitcad#7451).
  if (drawn && (m_sheetView->selectedViews() != m_toldViews ||
                m_sheetView->selectedAnnotations() != m_toldAnnotations)) {
    tellSelection();
  }
  logTitleBlock(sheet);
  logLines(sheet);
  // The views the model could not draw, in the status bar when that
  // changes (their boxes show on the sheet).
  QStringList problems;
  QStringList gone;
  // A cut sheet's warnings (overlaps, parts off the sheet, missing
  // bodies) say it all.
  if (m_cutSheet) {
    QStringList warnings;
    // A saw plan's are the whole plan's, and first that it is out of date.
    const QJsonObject& warned = m_sawPlan ? answer : sheet;
    if (m_sawPlan && !answer.value(QStringLiteral("out_of_date")).toArray().isEmpty()) {
      warnings << tr("The saw plan is out of date: compute it again");
    }
    for (const QJsonValue& warning : warned.value(QStringLiteral("warnings")).toArray()) {
      // In plain words (mitcad#1612), in the interface language (mitcad#1284).
      warnings << mitcad::modelMessage(userText(warning.toString()));
    }
    const QString told = warnings.join(QStringLiteral("; "));
    if (told != m_cutWarnings) {
      m_cutWarnings = told;
      qDebug().noquote() << QStringLiteral("Cut sheet warnings: %1")
                                .arg(told.isEmpty() ? QStringLiteral("none") : logname::text(told));
      if (m_sawPlan && !told.isEmpty()) {
        // Nothing failed: what to look at before sawing.
        m_host.showStatus(told, NoticeLevel::Warning);
      } else {
        setStatus(told, true);
      }
    }
    // Its cutting paths' state (mitcad#2553).
    if (!m_sawPlan) {
      showCutting(answer);
    }
  }
  for (const QJsonValue& value : sheet.value(QStringLiteral("views")).toArray()) {
    if (m_cutSheet) {
      break;
    }
    const QJsonObject view = value.toObject();
    const int id = view.value(QStringLiteral("id")).toInt();
    if (view.contains(QStringLiteral("error"))) {
      problems << viewProblemText(
          view, id, mitcad::modelMessage(mitcad::userText(view.value(QStringLiteral("error")).toString())));
    }
    // What of the bodies it keeps is gone from the design (mitcad#1293): a
    // warning, the rest drawn; each once, with how many times it came
    // (GitHub mitcad/Mitcad#694: one for each of 141 bodies gone).
    QStringList warnings;
    for (const QJsonValue& warning : view.value(QStringLiteral("warnings")).toArray()) {
      warnings << userText(warning.toString());
    }
    for (const RepeatedText& warning : repeatedTexts(warnings)) {
      gone << viewProblemText(view, id, timesText(warning));
    }
    // Out of date (mitcad#3649), unless its warning is off.
    if (staleMarked(view)) {
      gone << viewOutOfDateText(view, id);
    }
  }
  const QString said = (problems + gone).join(QStringLiteral("; "));
  if (said != m_problems) {
    m_problems = said;
    if (!problems.isEmpty()) {
      setStatus(said, true);
    } else if (!gone.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drawing view warnings: %1").arg(logname::text(said));
      m_host.showStatus(said, NoticeLevel::Warning);
    }
  }
  // After the event that changed the model: a field of the panel may have
  // changed it, and its row goes with the rebuild.
  afterEvent([this] {
    if (isOpen()) {
      fillPanel();
    }
  });
}

void DrawingWorkspace::showCornerDots() {
  const CornerDots dots = savedCornerDots();
  QVector<QPointF> points;
  if (dots.always && isOpen() && !m_cutSheet) {
    if (m_host.modelBusy()) {
      // A job computes the model: asked once it is done (mitcad#753), the
      // dots kept meanwhile.
      if (!m_cornersWait) {
        m_cornersWait = true;
        m_host.whenIdle(this, [this] {
          m_cornersWait = false;
          if (isOpen()) {
            showCornerDots();
          }
        });
      }
      return;
    }
    const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_corners")},
                            {QStringLiteral("drawing"), m_drawing},
                            {QStringLiteral("sheet"), m_sheet}};
    try {
      const QJsonObject answer = readModel().queryObject(query);
      for (const QJsonValue& view : answer.value(QStringLiteral("views")).toArray()) {
        for (const QJsonValue& point : view.toObject().value(QStringLiteral("points")).toArray()) {
          const QJsonArray xy = point.toArray();
          points.append(QPointF(xy.at(0).toDouble(), xy.at(1).toDouble()));
        }
      }
    } catch (const std::exception& e) {
      // No dots, said in the log: the sheet itself is drawn.
      qDebug().noquote() << QStringLiteral("Drawing corners not shown: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  m_sheetView->setCornerDots(points, cornerDotRadius(dots.size));
}

QString DrawingWorkspace::addPartsTip() {
  return tr("Adds bodies as flat components, along their largest planar faces, and coped ends' templates");
}

void DrawingWorkspace::startTool(const QString& id) {
  const DrawingToolDef* tool = drawingTool(id);
  if (tool == nullptr || !isOpen()) {
    return;
  }
  if (m_sawPlan) {
    setStatus(tr("A saw plan has no drawing tools: Edit Saw Plan… changes it."), true);
    return;
  }
  if (m_cutSheet) {
    setStatus(tr("A cut sheet holds components: Add Components… adds them."), true);
    return;
  }
  if (m_blockEditor) {
    setStatus(tr("The title block is being edited: Done or Cancel first."), true);
    return;
  }
  // The Model tab shows the model space, not a sheet (mitcad#5346): the
  // sheet's tool would take clicks on the hidden sheet only. A tool that
  // draws runs its drafting command there instead; one that works on a
  // sheet only is refused (its command is disabled meanwhile).
  if (m_modelShown) {
    const QStringList inputs = modelSpaceInputs(id);
    if (inputs.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drawing tool %1 refused on the Model tab").arg(tool->name);
      setStatus(tr("%1 works on a sheet: choose a sheet's tab first.").arg(tool->name), true);
      return;
    }
    startModelSpaceCommand(inputs, tool->name);
    return;
  }
  // Flat Pattern View (mitcad#2446) needs a sheet-metal body in the
  // drawing's component (its command is disabled without one; the bar's
  // own button says so here).
  if (id == QStringLiteral("drawing.flat_pattern_view") && m_tool != tool && flatSubjects().isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing tool Flat Pattern View refused: no sheet-metal body");
    setStatus(component() == QStringLiteral("C0")
                  ? tr("Flat Pattern View: the design has no sheet-metal body.")
                  : tr("Flat Pattern View: the drawing's component has no sheet-metal body."),
              true);
    return;
  }
  // Drawing sketches (mitcad#5811): Finish Sketch and Cancel Sketch close
  // the open one; the other sketch tools need one open (their commands are
  // disabled without one; the bar's own buttons say so here). While one is
  // on, the Design sketch editor leaves it the sheet's clicks (mitcad#6816,
  // toolChanged).
  if (id == QStringLiteral("drawing.sketch_finish") || id == QStringLiteral("drawing.sketch_cancel") ||
      (isSketchTool(id) && activeSketch().view <= 0)) {
    if (activeSketch().view <= 0) {
      setStatus(tr("%1: open a sketch first with Drawing Sketch, or double-click one in the Drawings card.")
                    .arg(tool->name),
                true);
    } else {
      // Once the model is idle: its steps are counted from the undo depth.
      const bool finish = id == QStringLiteral("drawing.sketch_finish");
      onceReadable(m_host, this, [this, finish] {
        if (finish) {
          finishDrawingSketch();
        } else {
          cancelDrawingSketch();
        }
      })();
    }
    return;
  }
  // A tool that is not the sketch's finishes the open sketch first
  // (mitcad#6819).
  const auto start = [this, tool] {
    // A drafting command running (the DRAFTING tab's or typed) ends, as Esc
    // ends it: it would take the tool's clicks (mitcad#6208).
    if (m_tool != tool && !m_draftLine->runningCommand().isEmpty()) {
      m_draftLine->cancel();
    }
    const bool starting = m_tool != tool;
    setTool(starting ? tool : nullptr);
    if (starting) {
      inspectionToolStarted(tool->id); // mitcad#6963
    }
  };
  if (isSketchTool(id)) {
    start();
  } else {
    afterOpenSketch(tool->name, start);
  }
}

QString DrawingWorkspace::component() const {
  const QString component = m_answer.value(QStringLiteral("component")).toString();
  return component.isEmpty() ? QStringLiteral("C0") : component;
}

bool DrawingWorkspace::placeFlatPattern(const QString& body) {
  if (!isOpen() || m_cutSheet || body.isEmpty()) {
    return false;
  }
  // At the sheet's scale beside another base view (mitcad#6965).
  const QString scale = sheetScaleView(m_sheet).isEmpty() ? QStringLiteral("fit") : QStringLiteral("sheet");
  const QJsonObject command =
      flatPatternView(m_drawing, m_sheet, QStringLiteral("flat:") + body, scale, true, nullptr);
  QJsonObject result;
  if (!run(command, &result)) {
    return false;
  }
  const int added = result.value(QStringLiteral("view")).toInt();
  qDebug().noquote() << QStringLiteral("Drawing Flat Pattern placed: view %1 of %2").arg(added).arg(body);
  if (added != 0) {
    m_sheetView->selectView(added);
  }
  return true;
}

void DrawingWorkspace::setSelectionSubject(const QString& choice, const QString& label) {
  if (!isOpen() || choice.isEmpty()) {
    return;
  }
  QHash<QString, QString>& options = m_options[QStringLiteral("drawing.base_view")];
  // The choice before the first selection's, kept to come back.
  if (m_selectionDrawing.isEmpty()) {
    const auto before = options.constFind(QStringLiteral("subject"));
    m_subjectBefore = before != options.constEnd() ? std::optional<QString>(before.value()) : std::nullopt;
  }
  m_selectionDrawing = m_drawing;
  m_selectionChoice = {choice, label};
  options.insert(QStringLiteral("subject"), choice);
  qDebug().noquote() << QStringLiteral("Drawing Base View shows the selection: %1 (%2)").arg(choice, label);
  if (m_tool != nullptr && m_tool->id == QStringLiteral("drawing.base_view")) {
    fillPanel();
  }
}

void DrawingWorkspace::dropSelectionSubject() {
  if (m_selectionDrawing.isEmpty()) {
    return;
  }
  QHash<QString, QString>& options = m_options[QStringLiteral("drawing.base_view")];
  // Changed meanwhile: that choice stays.
  if (options.value(QStringLiteral("subject")) == m_selectionChoice.first) {
    if (m_subjectBefore) {
      options.insert(QStringLiteral("subject"), *m_subjectBefore);
    } else {
      options.remove(QStringLiteral("subject"));
    }
  }
  m_selectionDrawing.clear();
  m_selectionChoice = {};
  m_subjectBefore.reset();
}

void DrawingWorkspace::setTool(const DrawingToolDef* tool) {
  if (tool != nullptr) {
    m_pendingBlock.clear(); // the title block editor would end the tool
  }
  // A sheet tool chosen ends Plot to Sheet or Model Space View
  // (mitcad#5584) as Esc does, and leaves a model space view's inside.
  if (tool != nullptr && m_plot.active) {
    m_draftLine->cancel();
  }
  if (tool != nullptr && m_insideViewport != 0) {
    endInsideViewport(QStringLiteral("tool"));
  }
  closePickList(QStringLiteral("tool changed"));
  // A new view's preview is the tool's (mitcad#5931).
  dropViewPreviews();
  // A tool takes the sheet's pick marks: the edges picked for Edit Line
  // go (mitcad#5933).
  clearLineEdges();
  // A tool chosen ends Re-attach's wait (mitcad#3643).
  m_reattach = 0;
  m_reattachIndex = -1;
  m_reattachView = 0;
  m_reattachType.clear();
  m_reattachPicks = QJsonArray();
  m_reattachChanged = false;
  m_reattachChoice.clear();
  m_reattachHome = 0;
  m_reattachAlong.clear();
  m_reattachOwn = QJsonArray();
  m_reattachAlone = false;
  m_reattachMade.clear();
  m_reattachPending.clear();
  m_convertView = 0; // and Convert to Projected View's (mitcad#6966)
  // And a local section's depth or boundary still to be clicked
  // (mitcad#3854).
  m_localBoundary = ToolPicks();
  m_localDepthPending = false;
  m_localView = 0;
  m_localIndex = -1;
  m_localDepthOnly = false;
  clearToolPicks();
  m_hoverTimer->stop();
  m_hoverView = -1;
  m_loggedHover.clear();
  m_tool = tool;
  m_scaleSettled = false; // its Scale as it starts (mitcad#6965)
  // A new section starts as the drawing's settings say (mitcad#3466: New
  // Sections Only Along the Line), every time the tool starts.
  if (tool != nullptr && tool->id == QStringLiteral("drawing.section_view")) {
    m_options[tool->id].insert(QStringLiteral("bounded"), m_answer.value(QStringLiteral("sections_along_line")).toBool()
                                                              ? QStringLiteral("true")
                                                              : QStringLiteral("false"));
  }
  for (auto it = m_toolButtons.begin(); it != m_toolButtons.end(); ++it) {
    it.value()->setChecked(tool != nullptr && it.key() == tool->id);
  }
  emit toolChanged(tool != nullptr ? tool->id : QString());
  // Section View's Local Section (mitcad#3519): the corners of a boundary
  // on a view, nothing placed after them.
  // A sketched boundary (mitcad#3589): one click on a line or arc drawn
  // in the view.
  const bool local = tool != nullptr && tool->id == QStringLiteral("drawing.section_view") &&
                     localSectionOn(m_options.value(tool->id));
  m_sheetView->setPick(local                ? localSectionPick(m_options.value(tool->id))
                       : tool != nullptr ? tool->pick
                                         : SheetPick::None,
                       !local && tool != nullptr && tool->place &&
                           !(tool->id == QStringLiteral("drawing.section_view") && revolvedSection(m_options.value(tool->id))));
  m_sheetView->setSegmentAngles(tool != nullptr && lineTurnsEnd(tool, m_options.value(tool->id)));
  // Text's and a table's place click snaps to what is drawn on the sheet
  // (mitcad#5682): the pointer shows the point it would take.
  m_sheetView->setPlaceSnaps(tool != nullptr && placeSnapsToDrawn(tool->id, true));
  // An offset or an angled section's corners (mitcad#3954).
  if (tool != nullptr && tool->id == QStringLiteral("drawing.section_view") && !local) {
    takeSectionCorners(m_sheetView, m_options.value(tool->id));
  }
  // A projected view comes from the view selected before, when there is one
  // it can come from (none of the drafting, mitcad#6960).
  if (tool != nullptr && tool->pick == SheetPick::OutOfView && m_sheetView->selectedView() != 0 &&
      !parentRefused(m_sheetView->selectedView())) {
    m_sheetView->setParentView(m_sheetView->selectedView());
  }
  qDebug().noquote() << QStringLiteral("Drawing tool: %1").arg(tool != nullptr ? tool->name : QStringLiteral("selection"));
  showHint();
  fillPanel();
  // What an annotation tool's hover and clicks pick on the views, worked
  // out ahead in a job (mitcad#4888): a large assembly's view took seconds
  // on its first pick. The same for a tool that snaps to the views' points
  // (Line, Arc, Section View, mitcad#5041): a snap while the job runs makes
  // it give way and goes on from what it worked out.
  const int generation = ++m_prepareGeneration;
  m_waitingClick.reset();
  // Auxiliary View's edge click too (mitcad#5184).
  if (tool != nullptr &&
      (tool->pick == SheetPick::Picks || tool->pick == SheetPick::EdgeThenPlace || snapsToPoints(tool))) {
    afterEvent([this, generation] { preparePicks(generation); });
  }
}

void DrawingWorkspace::preparePicks(int generation) {
  // With no tool: a drafting command's point on the sheet (mitcad#7453).
  if (generation != m_prepareGeneration || !isOpen() || m_cutSheet ||
      (m_tool == nullptr && !draftSnapsOnViews())) {
    return; // another tool, or none
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this, generation] { preparePicks(generation); });
    return;
  }
  const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                          {QStringLiteral("drawing"), m_drawing},
                          {QStringLiteral("sheet"), m_sheet},
                          {QStringLiteral("prepare"), true}};
  auto clock = std::make_shared<QElapsedTimer>();
  clock->start();
  // A host without jobs prepares nothing: the first pick works it out.
  m_preparing = m_host.queryInJob(picksJob(), query, this,
                    [this, clock](const QJsonObject& answer, bool cancelled, const QString& error) {
                      m_preparing = false;
                      if (cancelled || !error.isEmpty()) {
                        // It gave way to a click, which works out what it
                        // needs itself, or the sheet is gone.
                        qDebug().noquote() << QStringLiteral("Drawing picks not prepared after %1 ms%2")
                                                  .arg(clock->elapsed())
                                                  .arg(error.isEmpty() ? QString() : QStringLiteral(": ") + logname::text(error));
                        return;
                      }
                      qDebug().noquote() << QStringLiteral("Drawing picks prepared: %1 views in %2 ms")
                                                .arg(answer.value(QStringLiteral("prepared")).toInt())
                                                .arg(clock->elapsed());
                    });
}

bool DrawingWorkspace::waitForPrepared(int view, QPointF at) {
  if (!m_preparing || !m_host.modelBusy()) {
    return false;
  }
  // The first click is the one taken; more while it waits are dropped, as
  // a click is while a job computes the model.
  if (m_waitingClick) {
    return true;
  }
  m_waitingClick = std::make_pair(view, at);
  m_hoverTimer->stop();
  m_hoverView = -1;
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  qDebug().noquote() << QStringLiteral("Drawing click waits for the picks to be prepared");
  m_host.showStatus(tr("Finding what can be picked on the views…"), NoticeLevel::Progress);
  const int generation = m_prepareGeneration;
  m_host.whenIdle(this, [this, generation] {
    const std::optional<std::pair<int, QPointF>> click = m_waitingClick;
    m_waitingClick.reset();
    // Another tool, or none, since the click: it is not this tool's.
    if (!click || generation != m_prepareGeneration || !isOpen() || m_tool == nullptr) {
      return;
    }
    pickRequested(click->first, click->second);
  });
  return true;
}

void DrawingWorkspace::showHint() {
  // The title block editor's tool (mitcad#1625).
  if (m_blockEditor) {
    switch (m_blockEditor->tool()) {
    case TitleBlockEditor::Tool::Line:
      m_sheetView->setHint(tr("Click the line's two ends"));
      return;
    case TitleBlockEditor::Tool::Field:
      m_sheetView->setHint(tr("Click two opposite corners of the field's cell"));
      return;
    case TitleBlockEditor::Tool::Image:
      m_sheetView->setHint(tr("Click two opposite corners of the image's box"));
      return;
    case TitleBlockEditor::Tool::Select:
      break;
    }
    m_sheetView->setHint(tr("Click a line, field or image to select it, drag it to move it"));
    return;
  }
  if (m_tool == nullptr && m_sawPlan) {
    m_sheetView->setHint(tr("One page for each sheet layout; Edit Saw Plan… changes the parts, sheets and saw"));
    return;
  }
  if (m_tool == nullptr && m_cutSheet) {
    m_sheetView->setHint(tr("Add Components… adds bodies; drag a component to move it, its menu turns it"));
    return;
  }
  // Convert to Projected View (mitcad#6966): its parent.
  if (m_convertView != 0) {
    m_sheetView->setHint(tr("Click the view it is to be projected from (Esc: cancel)"));
    return;
  }
  // Local Section (mitcad#3519): the corners of its boundary on a view.
  if (m_tool != nullptr && m_tool->id == QStringLiteral("drawing.section_view") &&
      localSectionOn(toolOptions())) {
    // Its depth clicked on a view across it, or its boundary drawn again
    // from the view's panel (mitcad#3854).
    if (m_localDepthPending || (m_localIndex >= 0 && m_localDepthOnly)) {
      m_sheetView->setHint(tr("Local section depth: click an edge, axis or hole center on a view across it"));
      return;
    }
    if (m_localIndex >= 0) {
      m_sheetView->setHint(sketchedBoundary(toolOptions())
                               ? tr("Local section: click a line or arc drawn in its view that closes its new boundary")
                               : tr("Local section: click the corners of its new boundary on its view, then the "
                                    "first corner again"));
      return;
    }
    // Or a loop of lines and arcs drawn in the view (mitcad#3589).
    if (sketchedBoundary(toolOptions())) {
      m_sheetView->setHint(tr("Local section: click a line or arc drawn in a view that closes a boundary"));
    } else {
      m_sheetView->setHint(
          tr("Local section: click the corners of its boundary on a view, then the first corner again"));
    }
    return;
  }
  // Offset Section and Angled Section (mitcad#3954): their corners.
  if (m_tool != nullptr && m_tool->id == QStringLiteral("drawing.section_view")) {
    const QString cut = toolOptions().value(QStringLiteral("cut"));
    if (cut == QStringLiteral("offset")) {
      m_sheetView->setHint(tr("Offset section: click the corners of its line on a view, then the last corner "
                              "again (Shift: no snap)"));
      return;
    }
    if (cut == QStringLiteral("angled")) {
      m_sheetView->setHint(
          tr("Angled section: click the start of its line on a view, its bends and its end, then the end "
             "again (Shift: no snap)"));
      return;
    }
  }
  // Half Section (mitcad#3466): its line from an outside edge to the
  // symmetry axis.
  if (m_tool != nullptr && m_tool->id == QStringLiteral("drawing.section_view") &&
      toolOptions().value(QStringLiteral("half")) == QStringLiteral("true")) {
    m_sheetView->setHint(tr("Half section: click an outside edge of a view, then its symmetry axis (Shift: no snap)"));
    return;
  }
  // Fiducial with its item known (mitcad#6963): where the mark goes.
  if (const int item = fiducialItem(); item > 0) {
    m_sheetView->setHint(tr("Click where the mark of item %1 goes, on any sheet (Esc: another item)").arg(item));
    return;
  }
  // Ordinate with its origin (mitcad#3566): each point after it is one
  // more value of the series, until Esc drops the origin.
  if (keepsOrigin() && m_toolPicks.size() == 1 && !m_sheetView->isPlacing()) {
    m_sheetView->setHint(tr("Click a point to dimension from the origin (Esc: pick another origin)"));
    return;
  }
  // Dimension with the Type Parallel to Edge or Perpendicular to Edge
  // (mitcad#5429): its two picks, then the edge that sets its direction.
  if (m_tool != nullptr && dimensionTakesReference(m_tool, toolOptions()) &&
      !m_sheetView->isPlacing()) {
    m_sheetView->setHint(m_toolPicks.size() == 2
                             ? tr("Click the edge that sets the direction (Esc: start again)")
                             : tr("Click the two edges, circles or corners to dimension, then the edge that "
                                  "sets the direction"));
    return;
  }
  // Dimension with the Type Radius or Diameter (mitcad#4324): what its
  // click takes.
  if (m_tool != nullptr && dimensionWantsRound(m_tool, toolOptions())) {
    m_sheetView->setHint(tr("Click a circle, an arc or a rounded face"));
    return;
  }
  // Dimension with the Type Tangent Near or Tangent Far (mitcad#5674): a
  // straight edge or a corner and a round, either first.
  if (m_tool != nullptr && m_tool->id == QStringLiteral("drawing.dimension") && !m_sheetView->isPlacing()) {
    const QString side = dimensionTangentSide(optionValue(*m_tool, toolOptions(), QStringLiteral("type")));
    if (!side.isEmpty()) {
      m_sheetView->setHint(side == QStringLiteral("near")
                               ? tr("Click a straight edge or a corner and a circle, an arc or a rounded face: to "
                                    "its near side")
                               : tr("Click a straight edge or a corner and a circle, an arc or a rounded face: to "
                                    "its far side"));
      return;
    }
  }
  m_sheetView->setHint(m_tool != nullptr ? m_tool->hint : QString());
}

void DrawingWorkspace::escape() {
  // A new view's preview goes with what Esc ends (mitcad#5931); the next
  // move asks again for what is still placed.
  dropViewPreviews();
  if (endSymbolBase()) {
    return; // Export as Symbol's card closes (mitcad#6225)
  }
  // Inside a model space view, a frame's handle dragged, or Plot to Sheet
  // and Model Space View running (mitcad#5584): ended, nothing changed.
  if (m_insideViewport != 0) {
    endInsideViewport(QStringLiteral("Esc"));
    return;
  }
  if (m_frameDragView != 0) {
    qDebug().noquote() << QStringLiteral("Drawing model space view %1 resize cancelled").arg(m_frameDragView);
    m_frameDragView = 0;
    m_frameDragHandle = FrameHandle::None;
    m_sheetView->update();
    return;
  }
  if (m_plot.active) {
    m_draftLine->cancel();
    return;
  }
  // A drafting command running on the sheet (mitcad#7453): ended, keeping
  // what it has done, before the sheet's tool and selection.
  if (!m_modelShown && !m_draftLine->runningCommand().isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing Esc: ends %1").arg(m_draftLine->runningCommand());
    m_draftLine->cancel();
    return;
  }
  // The title block editor's move under way (mitcad#4402), first click,
  // tool or selection; it stays on until Done or Cancel (mitcad#1625).
  if (m_blockEditor) {
    const bool moving = m_blockEditor->moving();
    if (m_blockEditor->escape()) {
      if (moving) {
        qDebug().noquote() << QStringLiteral("Title block Esc: move cancelled");
      }
      qDebug().noquote() << QStringLiteral("Title block Esc: tool %1")
                                .arg(titleBlockToolName(m_blockEditor->tool()));
      m_sheetView->titleBlockChanged();
      showHint();
      fillPanel();
    } else {
      qDebug().noquote() << QStringLiteral("Title block Esc: nothing to end");
    }
    return;
  }
  // Re-attach waiting for its click (mitcad#3643): cancelled, nothing
  // changed.
  if (m_reattach != 0) {
    endReattach();
    return;
  }
  // Fiducial's item dropped, the tool on for another (mitcad#6963).
  if (fiducialItem() > 0) {
    chooseFiducialItem(0);
    return;
  }
  // Convert to Projected View waiting for its parent (mitcad#6966).
  if (m_convertView != 0) {
    endConvertPick();
    return;
  }
  // Both: an annotation tool's picks are the workspace's, its placing
  // click the sheet's.
  const bool sheetPicks = m_sheetView->cancelPicks();
  const bool toolPicks = clearToolPicks();
  if (sheetPicks || toolPicks) {
    qDebug().noquote() << QStringLiteral("Drawing picks dropped: %1")
                              .arg(m_tool != nullptr ? m_tool->name : QStringLiteral("no tool"));
    showHint(); // the tool's own hint again, not the placing one
  } else if (m_tool != nullptr) {
    setTool(nullptr);
  } else if (m_sheetView->selectionSize() > 0) {
    m_sheetView->clearSelection();
    qDebug().noquote() << QStringLiteral("Drawing selection cleared");
  } else if (sheetSelectionShown()) {
    // The paper space's drafting selection (mitcad#7453).
    clearSheetSelection();
  } else {
    // Only Close Drawing closes it (the owner, mitcad#725): a stray Esc
    // never leaves the sheet.
    qDebug().noquote() << QStringLiteral("Drawing Esc: nothing to end");
  }
}

void DrawingWorkspace::fillPanel() {
  // The panel is built again: a field of it with the keyboard goes, so the
  // field of the same name gets it back, else the sheet, and Esc and
  // Delete still reach the drawing.
  QWidget* focus = QApplication::focusWidget();
  const bool inPanel = focus != nullptr && m_panel->isAncestorOf(focus);
  const QString focused = inPanel ? focus->objectName() : QString();
  if (inPanel) {
    // Without its signals: a text field that loses the keyboard would
    // send what was typed (editingFinished), and Esc would keep it.
    const QSignalBlocker block(focus);
    m_sheetView->setFocus(Qt::OtherFocusReason);
  }
  // A base view's Shows tree goes with its row: its place is kept for the
  // one built next (mitcad#2434).
  keepShowsPlace(focused == QLatin1String("drawingViewShows"));
  // The page at its top for something else (mitcad#2498); the same thing
  // built again keeps where its page was scrolled.
  const QString subject = QStringLiteral("%1/%2/%3/%4/%5/%6/%7/%8/%9")
                              .arg(m_drawing)
                              .arg(m_sheet)
                              .arg(m_sheetView->selectedView())
                              .arg(m_sheetView->selectedAnnotation())
                              .arg(m_sheetView->selectionSize())
                              .arg(m_tool != nullptr ? m_tool->id : QString())
                              .arg(m_blockEditor ? 1 : 0)
                              .arg(m_cutSheet ? 1 : 0)
                              .arg(sheetSelectionShown() ? m_sheetSelection.handles.join(QLatin1Char(','))
                                                         : QString());
  if (subject != m_panelSubject) {
    m_panelSubject = subject;
    m_panelScroll->verticalScrollBar()->setValue(0);
  }
  while (m_form->rowCount() > 0) {
    m_form->removeRow(0);
  }
  // The panel back at its chosen width once it is built without an open
  // Shows list (mitcad#5377): checked after it is built, so that a list
  // built again keeps the panel as wide as its names need meanwhile.
  afterEvent([this] {
    const auto* shows = m_panel->findChild<QTreeWidget*>(QStringLiteral("drawingViewShows"));
    if (m_panelNamesWidth > 0 && (shows == nullptr || shows->isHidden())) {
      m_panelNamesWidth = 0;
      fitPanelWidth();
      qDebug().noquote() << QStringLiteral("Drawing panel at its chosen width %1").arg(m_panel->width());
    }
  });
  const auto refocus = [this, inPanel, focused] {
    if (!inPanel) {
      return;
    }
    QWidget* again = focused.isEmpty() ? nullptr : m_panel->findChild<QWidget*>(focused);
    if (again != nullptr) {
      again->setFocus(Qt::OtherFocusReason);
    } else {
      m_sheetView->setFocus(Qt::OtherFocusReason);
    }
  };
  if (m_cutSheet) {
    if (m_sawPlan) {
      fillSawPlanPanel();
    } else if (m_sheetView->selectionSize() <= 1 && m_sheetView->selectedView() != 0) {
      fillPartPanel(m_sheetView->selectedView());
    } else {
      fillCutSheetPanel();
    }
    capFormLabels();
    refocus();
    QTimer::singleShot(0, this, [this] { logButtons(); });
    return;
  }
  if (m_blockEditor) {
    fillTitleBlockPanel();
  } else if (m_reattach != 0 && !m_reattachChoice.isEmpty()) {
    // A dimension re-attached: its Type (mitcad#5246).
    fillReattachPanel();
  } else if (m_plot.active) {
    // Plot to Sheet's or Model Space View's sheet and scale (mitcad#5584).
    fillPlotPanel();
  } else if (m_tool != nullptr) {
    fillToolPanel(*m_tool);
  } else if (m_modelShown && addModelPropertiesSection()) {
    // The Properties of the Model tab's selection (mitcad#5217).
  } else if (m_modelShown) {
    // The Model tab with nothing selected: the model space's own sections,
    // its layers and the drawing's named views, not a sheet's paper and
    // plot settings (mitcad#5347); first what new entities take, each
    // row editable (mitcad#5543).
    m_panelTitle->setText(tr("Model"));
    addDraftDefaultsSection();
    addDraftLayersSection(0);
    addDraftViewsSection();
  } else if (m_sheetView->selectionSize() > 1) {
    fillSelectionPanel();
    // The Properties of its 2D drafting entities (mitcad#4743).
    addDraftPropertiesSection(m_sheetView->selectedAnnotations());
  } else if (m_sheetView->selectedAnnotation() != 0) {
    fillAnnotationPanel(m_sheetView->selectedAnnotation());
    addDraftPropertiesSection({m_sheetView->selectedAnnotation()});
  } else if (m_sheetView->selectedView() != 0) {
    fillViewPanel(m_sheetView->selectedView());
  } else if (addSheetPropertiesSection()) {
    // The Properties of the paper space's selected entities, a placed
    // symbol's (mitcad#7453).
  } else {
    m_panelTitle->setText(tr("Sheet %1").arg(m_sheet + 1));
    const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(m_sheet).toObject();
    // A size of its own as its width and height (mitcad#1625).
    const QString size = sheet.value(QStringLiteral("size")).toString();
    addFittedRow(tr("Size"), new QLabel(size == QStringLiteral("custom")
                                              ? tr("%1 × %2 mm")
                                                    .arg(QString::number(sheet.value(QStringLiteral("width")).toDouble(), 'g', 6),
                                                         QString::number(sheet.value(QStringLiteral("height")).toDouble(), 'g', 6))
                                              : QString(size).replace(QLatin1Char('_'), QLatin1Char(' '))));
    addFittedRow(tr("Scale"), new QLabel(sheet.value(QStringLiteral("scale")).toString()));
    const QString sheetUnits = sheet.value(QStringLiteral("units")).toString();
    addFittedRow(tr("Units"), new QLabel(sheetUnits.isEmpty() ? tr("The Design's") : sheetUnits));
    addFittedRow(tr("Views"),
                   new QLabel(QString::number(sheet.value(QStringLiteral("views")).toArray().size())));
    const QJsonObject sheetTemplate = sheet.value(QStringLiteral("template")).toObject();
    addFittedRow(tr("Template"), new QLabel(sheetTemplate.isEmpty()
                                                  ? tr("Simple Title Block")
                                                  : sheetTemplate.value(QStringLiteral("name")).toString()));
    // What changes the rows above (mitcad#8198), as Add Revision… stands
    // under the revisions.
    auto* setup = new QPushButton(tr("Sheet…"));
    setup->setObjectName(QStringLiteral("drawingPanelSheet"));
    setup->setToolTip(tr("The sheet's size, scale, projection, units, template and title block"));
    // After the click: OK builds the panel, and this button, again.
    connect(setup, &QPushButton::clicked, this, [this] { afterEvent([this] { editSheet(); }); });
    m_form->addRow(QString(), setup);
    // Its plot settings (mitcad#5225): page setup, plot style table and
    // the plot's switches, DrawingWorkspacePlot.cpp.
    addPlotSettingsRows();
    // The 2D drafting layers, line types and line display (mitcad#4743).
    addDraftLayersSection(0);
    // The drawing's named views, a click restoring one (mitcad#5226).
    addDraftViewsSection();
    // Drawing settings (mitcad#3466): what every sheet of the drawing takes
    // where its items have none of their own, under a heading that folds.
    const int settingsFrom = m_form->rowCount() + 1;
    auto* settingsHeading = new QToolButton;
    settingsHeading->setObjectName(QStringLiteral("drawingSettingsToggle"));
    settingsHeading->setText(tr("Drawing settings"));
    settingsHeading->setToolTip(tr("Shows or hides what every sheet of the drawing takes by default"));
    settingsHeading->setCheckable(true);
    settingsHeading->setChecked(m_drawingSettingsOpen);
    settingsHeading->setAutoRaise(true);
    settingsHeading->setArrowType(m_drawingSettingsOpen ? Qt::DownArrow : Qt::RightArrow);
    settingsHeading->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    settingsHeading->setIconSize(QSize(9, 9));
    settingsHeading->setFocusPolicy(Qt::TabFocus);
    {
      // A section heading (UI conventions, Typography): 0.85, DemiBold, dim.
      QFont font = settingsHeading->font();
      if (font.pointSizeF() > 0) {
        font.setPointSizeF(font.pointSizeF() * 0.85);
      }
      font.setWeight(QFont::DemiBold);
      settingsHeading->setFont(font);
    }
    setRoleStyleSheet(settingsHeading, ColorRole::TextSecondary,
                      QStringLiteral("QToolButton { color: %1; border: none; background: transparent; padding: 2px 0px; }"));
    m_form->addRow(settingsHeading);
    // Paper Units (mitcad#4580): the unit the paper lengths below are shown
    // and typed in on every sheet of the drawing; The Sheet's follows this
    // sheet's Units (the design's when it has none). Kept in paper mm.
    const QString ownPaper = m_answer.value(QStringLiteral("paper_units")).toString();
    const QString inheritedPaper = paperUnit(QString(), sheetUnits, m_host.model().lengthUnit());
    QComboBox* paperUnits = comboOf(lengthUnitChoices(tr("The Sheet's (%1)").arg(inheritedPaper)), ownPaper);
    paperUnits->setObjectName(QStringLiteral("drawingDefaultPaperUnits"));
    paperUnits->setToolTip(tr("The unit of the lengths below on every sheet; The Sheet's follows the sheet's Units"));
    connect(paperUnits, &QComboBox::currentIndexChanged, this, [this, paperUnits, ownPaper] {
      const QString chosen = paperUnits->currentData().toString();
      if (chosen == ownPaper) {
        return;
      }
      const QJsonObject command = drawingDefaultsEdit(m_drawing, QStringLiteral("paper_units"), chosen);
      if (!command.isEmpty()) {
        afterEvent([this, command] { run(command); });
      }
    });
    addFittedRow(tr("Paper Units"), paperUnits);
    // The drawing's decimals and letters' height (mitcad#729): every
    // dimension's and annotation's of its sheets without their own.
    const QJsonValue ownDecimals = m_answer.value(QStringLiteral("decimals"));
    QList<QPair<QString, QString>> decimalChoices = {{QStringLiteral("auto"), tr("Automatic")}};
    for (int d = 0; d <= 6; ++d) {
      decimalChoices.append({QString::number(d), QString::number(d)});
    }
    QComboBox* decimals =
        comboOf(decimalChoices, ownDecimals.isDouble() ? QString::number(ownDecimals.toInt()) : QStringLiteral("auto"));
    decimals->setObjectName(QStringLiteral("drawingDefaultDecimals"));
    connect(decimals, &QComboBox::currentIndexChanged, this, [this, decimals] {
      const QJsonObject command =
          drawingDefaultsEdit(m_drawing, QStringLiteral("decimals"), decimals->currentData().toString());
      if (!command.isEmpty()) {
        afterEvent([this, command] { run(command); });
      }
    });
    addFittedRow(tr("Decimals"), decimals);
    // In the drawing's Paper Units (mitcad#4580), kept in paper mm.
    const QString paper = shownPaperUnit();
    const QJsonValue ownHeight = m_answer.value(QStringLiteral("text_height"));
    const QString shownHeight = ownHeight.isDouble() ? paperLengthText(ownHeight.toDouble(), paper) : QString();
    auto* textHeight = new QLineEdit(shownHeight);
    textHeight->setObjectName(QStringLiteral("drawingDefaultTextHeight"));
    textHeight->setPlaceholderText(paperLengthText(3.5, paper));
    textHeight->setToolTip(
        tr("The letters' height of every dimension, note and text on every sheet without its own, %1").arg(paper));
    connect(textHeight, &QLineEdit::editingFinished, this, [this, textHeight, shownHeight, paper] {
      const QString text = textHeight->text().trimmed();
      if (text == shownHeight) {
        return;
      }
      QString number;
      if (!text.isEmpty()) {
        const std::optional<double> millimetres = paperLengthMillimetres(text, paper);
        if (!millimetres) {
          setStatus(tr("A text height is a length (%1), not %2.").arg(paper, text), true);
          textHeight->setText(shownHeight);
          return;
        }
        number = paperMillimetreValue(paperLengthWithin(*millimetres, 0.0, 100.0, paper));
      }
      const QJsonObject command = drawingDefaultsEdit(m_drawing, QStringLiteral("text_height"), number);
      if (command.isEmpty()) {
        setStatus(tr("A text height is more than 0 and at most %1.").arg(paperLengthCaption(100.0, paper)), true);
        textHeight->setText(shownHeight);
        return;
      }
      afterEvent([this, command] { run(command); });
    });
    addFittedRow(tr("Text Height (%1)").arg(paper), textHeight);
    // The standard its dimensions are written to (mitcad#2047): every
    // dimension of the drawing follows, in one undo step.
    const QString ownStandard = m_answer.value(QStringLiteral("standard")).toString(QStringLiteral("iso"));
    QComboBox* standard =
        comboOf({{QStringLiteral("iso"), tr("ISO")}, {QStringLiteral("asme"), tr("ASME")}}, ownStandard);
    standard->setObjectName(QStringLiteral("drawingDefaultStandard"));
    standard->setToolTip(tr("ISO: values along the line. ASME: horizontal in a break, inches without leading zero"));
    connect(standard, &QComboBox::currentIndexChanged, this, [this, standard] {
      const QJsonObject command =
          drawingDefaultsEdit(m_drawing, QStringLiteral("standard"), standard->currentData().toString());
      if (!command.isEmpty()) {
        afterEvent([this, command] { run(command); });
      }
    });
    addFittedRow(tr("Standard"), standard);
    // Decimal Separator (mitcad#4118): every number the drawing writes
    // with a point or a comma, on the sheet, in print and in its files.
    const QString ownSeparator =
        m_answer.value(QStringLiteral("decimal_separator")).toString(QStringLiteral("point"));
    QComboBox* separator =
        comboOf({{QStringLiteral("point"), tr("Point")}, {QStringLiteral("comma"), tr("Comma")}}, ownSeparator);
    separator->setObjectName(QStringLiteral("drawingDefaultDecimalSeparator"));
    separator->setToolTip(tr("The drawing's numbers written with a decimal point, like 12.5, or a comma, like 12,5"));
    connect(separator, &QComboBox::currentIndexChanged, this, [this, separator, ownSeparator] {
      const QString chosen = separator->currentData().toString();
      if (chosen == ownSeparator) {
        return;
      }
      const QJsonObject command = drawingDefaultsEdit(m_drawing, QStringLiteral("decimal_separator"), chosen);
      if (!command.isEmpty()) {
        afterEvent([this, command] { run(command); });
      }
    });
    addFittedRow(tr("Decimal Separator"), separator);
    // Length Display and Fraction Precision (mitcad#5022): the lengths on
    // every inch and foot sheet as decimals, fractional inches or feet and
    // fractional inches, their fractions to 1/2 to 1/64 inch; a metric
    // sheet stays decimal.
    const QString ownDisplay = m_answer.value(QStringLiteral("length_display")).toString(QStringLiteral("decimal"));
    QComboBox* display = comboOf(lengthDisplayChoices(), ownDisplay);
    display->setObjectName(QStringLiteral("drawingDefaultLengthDisplay"));
    display->setToolTip(tr("How lengths read on inch and foot sheets; metric sheets show decimals"));
    connect(display, &QComboBox::currentIndexChanged, this, [this, display, ownDisplay] {
      const QString chosen = display->currentData().toString();
      if (chosen == ownDisplay) {
        return;
      }
      const QJsonObject command = drawingDefaultsEdit(m_drawing, QStringLiteral("length_display"), chosen);
      if (!command.isEmpty()) {
        afterEvent([this, command] { run(command); });
      }
    });
    addFittedRow(tr("Length Display"), display);
    const QString ownPrecision =
        QString::number(m_answer.value(QStringLiteral("fraction_precision")).toInt(fractionPrecisions().last()));
    QComboBox* precision = comboOf(fractionPrecisionChoices(), ownPrecision);
    precision->setObjectName(QStringLiteral("drawingDefaultFractionPrecision"));
    precision->setToolTip(tr("The smallest fraction of an inch fractional lengths are rounded to"));
    connect(precision, &QComboBox::currentIndexChanged, this, [this, precision, ownPrecision] {
      const QString chosen = precision->currentData().toString();
      if (chosen == ownPrecision) {
        return;
      }
      const QJsonObject command = drawingDefaultsEdit(m_drawing, QStringLiteral("fraction_precision"), chosen);
      if (!command.isEmpty()) {
        afterEvent([this, command] { run(command); });
      }
    });
    addFittedRow(tr("Fraction Precision"), precision);
    // Display alternate units and Alternate Units (mitcad#8119): the length
    // again after its own on every length dimension of the drawing without a
    // choice of its own; on, in on a metric sheet and mm on an inch or foot
    // one until another is chosen.
    const QString ownAlternate = m_answer.value(QStringLiteral("alternate_units")).toString();
    const auto sendAlternate = [this, ownAlternate](const QString& chosen) {
      if (chosen == ownAlternate) {
        return;
      }
      const QJsonObject command = drawingDefaultsEdit(m_drawing, QStringLiteral("alternate_units"), chosen);
      if (!command.isEmpty()) {
        afterEvent([this, command] { run(command); });
      }
    };
    auto* alternateOn = new QCheckBox(tr("Display alternate units"));
    alternateOn->setObjectName(QStringLiteral("drawingDefaultAlternateOn"));
    alternateOn->setChecked(!ownAlternate.isEmpty());
    alternateOn->setToolTip(
        tr("Writes lengths again in another unit on every sheet, 12 mm / .47 in; a dimension can choose its own"));
    const QString offeredAlternate = imperialSheet() ? QStringLiteral("mm") : QStringLiteral("in");
    connect(alternateOn, &QCheckBox::toggled, this,
            [sendAlternate, offeredAlternate](bool on) { sendAlternate(on ? offeredAlternate : QString()); });
    m_form->addRow(alternateOn);
    QComboBox* alternate = comboOf(dimensionDisplayChoices(false),
                                   ownAlternate.isEmpty() ? offeredAlternate : ownAlternate);
    alternate->setObjectName(QStringLiteral("drawingDefaultAlternateUnits"));
    alternate->setEnabled(!ownAlternate.isEmpty());
    alternate->setToolTip(ownAlternate.isEmpty() ? tr("Turn on Display alternate units to choose the unit")
                                                 : tr("The unit or fractional display of the alternate values"));
    connect(alternate, &QComboBox::currentIndexChanged, this,
            [sendAlternate, alternate] { sendAlternate(alternate->currentData().toString()); });
    addFittedRow(tr("Alternate Units"), alternate);
    fillDrawingSettings();
    // The section's rows shown or hidden with its heading (mitcad#3466).
    const int settingsTo = m_form->rowCount();
    // Its paper lengths as the rows show them (mitcad#4580), when they
    // change: each row's label and its text, [the placeholder] when empty.
    {
      static const QStringList paperRows{
          QStringLiteral("drawingDefaultPaperUnits"),   QStringLiteral("drawingDefaultTextHeight"),
          QStringLiteral("drawingDefaultCenterReach"),  QStringLiteral("drawingDefaultExtensionGap"),
          QStringLiteral("drawingDefaultLetterGap"),    QStringLiteral("drawingDefaultLabelHeight"),
          QStringLiteral("drawingDefaultGrid"),
          // Custom Line Widths (mitcad#4683), shown with Custom alone.
          QStringLiteral("drawingDefaultThinWidth"),    QStringLiteral("drawingDefaultThickWidth"),
          QStringLiteral("drawingDefaultExtraThickWidth")};
      QStringList shown;
      for (int row = settingsFrom; row < settingsTo; ++row) {
        const QLayoutItem* labelItem = m_form->itemAt(row, QFormLayout::LabelRole);
        const QLayoutItem* fieldItem = m_form->itemAt(row, QFormLayout::FieldRole);
        const auto* label = labelItem != nullptr ? qobject_cast<QLabel*>(labelItem->widget()) : nullptr;
        QWidget* field = fieldItem != nullptr ? fieldItem->widget() : nullptr;
        if (label == nullptr || field == nullptr || !paperRows.contains(field->objectName())) {
          continue;
        }
        QString value;
        if (const auto* edit = qobject_cast<QLineEdit*>(field)) {
          value = edit->text().isEmpty() ? QStringLiteral("[%1]").arg(edit->placeholderText()) : edit->text();
        } else if (const auto* combo = qobject_cast<QComboBox*>(field)) {
          value = combo->currentText();
        }
        shown << QStringLiteral("%1=%2").arg(label->text(), value);
      }
      const QString line = QStringLiteral("Drawing paper lengths: %1").arg(shown.join(QStringLiteral("; ")));
      // The sheet is part of the key, so another sheet logs its lengths even when they read the same.
      const QString key = QStringLiteral("%1 %2").arg(m_sheet).arg(line);
      if (key != m_loggedPaperLengths) {
        m_loggedPaperLengths = key;
        qDebug().noquote() << line;
      }
    }
    const auto foldSettings = [this, settingsHeading, settingsFrom, settingsTo](bool open) {
      settingsHeading->setArrowType(open ? Qt::DownArrow : Qt::RightArrow);
      for (int row = settingsFrom; row < settingsTo; ++row) {
        m_form->setRowVisible(row, open);
      }
    };
    foldSettings(m_drawingSettingsOpen);
    connect(settingsHeading, &QToolButton::toggled, this, [this, foldSettings](bool open) {
      m_drawingSettingsOpen = open;
      qDebug().noquote() << QStringLiteral("Drawing settings %1").arg(open ? QStringLiteral("open")
                                                                            : QStringLiteral("folded"));
      foldSettings(open);
    });
    // The revision table (mitcad#707 phase 4): a row per revision, the
    // latest last; a click edits or deletes it.
    for (const QJsonValue& value : m_answer.value(QStringLiteral("revisions")).toArray()) {
      const QJsonObject revision = value.toObject();
      const QString letter = revision.value(QStringLiteral("letter")).toString();
      auto* row = new QToolButton;
      row->setObjectName(QStringLiteral("drawingRevision_") + letter);
      row->setText(revision.value(QStringLiteral("description")).toString());
      row->setToolTip(QStringLiteral("%1 %2").arg(revision.value(QStringLiteral("date")).toString(),
                                                  revision.value(QStringLiteral("author")).toString()));
      row->setAutoRaise(true);
      connect(row, &QToolButton::clicked, this, [this, letter] { editRevision(letter); });
      m_form->addRow(tr("Revision %1").arg(letter), row);
    }
    auto* add = new QPushButton(tr("Add Revision…"));
    add->setObjectName(QStringLiteral("drawingPanelAddRevision"));
    connect(add, &QPushButton::clicked, this, [this] { addRevision(); });
    m_form->addRow(QString(), add);
  }
  capFormLabels();
  refocus();
  QTimer::singleShot(0, this, [this] { logButtons(); });
}

void DrawingWorkspace::fillToolPanel(const DrawingToolDef& tool) {
  m_panelTitle->setText(tool.name);
  const QString toolId = tool.id;
  // Base View's Shows and Orient In (mitcad#3661), which follows it.
  QComboBox* showsBox = nullptr;
  QComboBox* orientInBox = nullptr;
  // Section View's Section Type and its Section Depth, which a
  // cross-section has none of (mitcad#6983).
  QComboBox* sectionTypeBox = nullptr;
  QLineEdit* depthField = nullptr;
  settleScaleOption(toolId);
  // Section View's Placement, which follows its Cut (mitcad#4032), and its
  // Revolved's label.
  QPointer<QComboBox> placementBox;
  QString revolvedLabel;
  // Base View's Shaded and its Edges (mitcad#4621), which follows it.
  QCheckBox* shadedBox = nullptr;
  QCheckBox* edgesBox = nullptr;
  // Base View's Exploded View and its Step (mitcad#7285), which follows it.
  QComboBox* explodeBox = nullptr;
  QComboBox* stepBox = nullptr;
  for (const ToolOption& option : tool.options) {
    const QString id = option.id;
    const QString value = optionValue(tool, m_options.value(toolId), id);
    QWidget* field = nullptr;
    switch (option.kind) {
    case ToolOption::Kind::Choice: {
      // A base view's Shows: the drawing's component, its occurrences and
      // bodies by name (mitcad#725); a choice no longer there, the whole.
      QList<QPair<QString, QString>> choices = option.choices;
      QString chosen = value;
      if (toolId == QStringLiteral("drawing.base_view") && id == QStringLiteral("subject")) {
        choices = subjects();
        const bool listed = std::any_of(choices.cbegin(), choices.cend(),
                                        [&chosen](const QPair<QString, QString>& c) { return c.first == chosen; });
        if (!listed) {
          chosen = QStringLiteral("design");
          m_options[toolId].insert(id, chosen);
        }
      }
      // Flat Pattern View's Shows (mitcad#2446): the Flat Patterns alone,
      // the first chosen unless another one is.
      if (toolId == QStringLiteral("drawing.flat_pattern_view") && id == QStringLiteral("subject")) {
        choices = flatSubjects();
        const bool listed = std::any_of(choices.cbegin(), choices.cend(),
                                        [&chosen](const QPair<QString, QString>& c) { return c.first == chosen; });
        if (!listed) {
          chosen = choices.isEmpty() ? QString() : choices.first().first;
          m_options[toolId].insert(id, chosen);
        }
        qDebug().noquote() << QStringLiteral("Drawing Flat Pattern View shows: %1 of %2")
                                  .arg(chosen.isEmpty() ? QStringLiteral("none") : chosen)
                                  .arg(choices.size());
      }
      // Its Exploded View: the component's explode views (mitcad#2113); one
      // no longer there, assembled.
      // Its Orientation (mitcad#4361): the fixed directions, Current View,
      // then the design's named views; a named view no longer there, Front.
      if (toolId == QStringLiteral("drawing.base_view") && id == QStringLiteral("direction")) {
        choices.append(namedViewChoices(namedViews()));
        const bool listed = std::any_of(choices.cbegin(), choices.cend(),
                                        [&chosen](const QPair<QString, QString>& c) { return c.first == chosen; });
        if (!listed) {
          chosen = QStringLiteral("front");
          m_options[toolId].insert(id, chosen);
        }
        qDebug().noquote() << QStringLiteral("Drawing Base View Orientation: %1 named view(s)")
                                  .arg(choices.size() - option.choices.size());
      }
      if (toolId == QStringLiteral("drawing.base_view") && id == QStringLiteral("explode")) {
        choices = explodeChoices();
        const bool listed = std::any_of(choices.cbegin(), choices.cend(),
                                        [&chosen](const QPair<QString, QString>& c) { return c.first == chosen; });
        if (!listed) {
          chosen = QString();
          m_options[toolId].insert(id, chosen);
        }
      }
      // Its Step (mitcad#7285): the exploded view's, by number and name; one
      // no longer there, all of them.
      if (toolId == QStringLiteral("drawing.base_view") && id == QStringLiteral("explode_step")) {
        choices = stepChoices(m_options.value(toolId).value(QStringLiteral("explode")));
        const bool listed = std::any_of(choices.cbegin(), choices.cend(),
                                        [&chosen](const QPair<QString, QString>& c) { return c.first == chosen; });
        if (!listed) {
          chosen = QStringLiteral("0");
          m_options[toolId].insert(id, chosen);
        }
      }
      // Fiducial's Item (mitcad#6963): the drawing's inspection items after
      // Click on the Sheet; one no longer there, to be clicked.
      if (toolId == QStringLiteral("drawing.fiducial") && id == QStringLiteral("item")) {
        choices.append(inspectionItemChoices());
        const bool listed = std::any_of(choices.cbegin(), choices.cend(),
                                        [&chosen](const QPair<QString, QString>& c) { return c.first == chosen; });
        if (!listed) {
          afterEvent([this] { chooseFiducialItem(0); });
        }
      }
      // Notebook Page's Page and Section (mitcad#8137): the Notebook's, the
      // first page unless another one is chosen.
      const bool ofNotebook = toolId == QStringLiteral("drawing.notebook_page");
      if (ofNotebook) {
        choices = notebookToolChoices(id);
        chosen = m_options.value(toolId).value(id);
      }
      // Section View's Placement (mitcad#4032): Revolved only with a
      // Straight Cut; a Revolved chosen before, Removed with another.
      const bool sectionPlacement =
          toolId == QStringLiteral("drawing.section_view") && id == QStringLiteral("placement");
      if (sectionPlacement) {
        for (const QPair<QString, QString>& entry : choices) {
          if (entry.first == QStringLiteral("revolved")) {
            revolvedLabel = entry.second;
          }
        }
        if (!straightCut(m_options.value(toolId).value(QStringLiteral("cut")))) {
          choices = placementChoices(choices, false);
          if (chosen == QStringLiteral("revolved")) {
            chosen = QStringLiteral("removed");
            m_options[toolId].insert(id, chosen);
          }
        }
      }
      // On an inch or foot sheet the architectural scales after the ratios
      // (mitcad#5022).
      if (id == QStringLiteral("scale") && imperialSheet()) {
        choices.append(architecturalScaleChoices());
      }
      // The sheet's scale after the first choice (mitcad#6965), where the
      // sheet has a view that gives it.
      if (id == QStringLiteral("scale")) {
        const QJsonObject of = sheetScaleView(m_sheet, toolId == QStringLiteral("drawing.detail_view"));
        if (!of.isEmpty()) {
          choices.insert(1, {QStringLiteral("sheet"),
                             sheetScaleLabel(of.value(QStringLiteral("scale_text")).toString())});
        } else if (chosen == QStringLiteral("sheet")) {
          chosen = option.defaultValue;
          m_options[toolId].insert(id, chosen);
        }
      }
      QComboBox* combo = comboOf(choices, chosen);
      if (sectionPlacement) {
        placementBox = combo;
        logPlacements(combo);
      }
      if (toolId == QStringLiteral("drawing.section_view") && id == QStringLiteral("section_type")) {
        sectionTypeBox = combo;
      }
      if (toolId == QStringLiteral("drawing.base_view")) {
        if (id == QStringLiteral("subject")) {
          showsBox = combo;
        } else if (id == QStringLiteral("frame")) {
          orientInBox = combo;
        } else if (id == QStringLiteral("explode")) {
          explodeBox = combo;
        } else if (id == QStringLiteral("explode_step")) {
          stepBox = combo;
        }
      }
      // Base View's Flat Patterns after a separator of their own
      // (mitcad#2446): another kind of view than the design's.
      if (toolId == QStringLiteral("drawing.base_view") && id == QStringLiteral("subject")) {
        if (const int flat = firstFlatPattern(choices); flat > 0) {
          combo->insertSeparator(flat);
          qDebug().noquote() << QStringLiteral("Drawing Base View Shows: %1 Flat Pattern(s) after a separator")
                                    .arg(choices.size() - flat);
        }
      }
      if (id == QStringLiteral("scale")) {
        // Any ratio typed too (mitcad#1169).
        watchScale(combo, [this, toolId, id](const QString& scale) {
          m_options[toolId].insert(id, scale);
          qDebug().noquote() << QStringLiteral("Drawing option %1: %2").arg(id, scale);
        });
        field = combo;
        break;
      }
      if (ofNotebook) {
        if (id == QStringLiteral("section")) {
          agent::markPrivateFromAgents(combo); // the page's headings
        }
        connect(combo, &QComboBox::currentIndexChanged, this,
                [this, combo, id](int row) { notebookToolChosen(id, combo->currentData().toString(), row); });
        field = combo;
        break;
      }
      connect(combo, &QComboBox::currentIndexChanged, this, [this, combo, toolId, id, placementBox, revolvedLabel] {
        m_options[toolId].insert(id, combo->currentData().toString());
        qDebug().noquote() << QStringLiteral("Drawing option %1: %2").arg(id, combo->currentData().toString());
        // Fiducial's Item (mitcad#6963): the next click is its mark's place,
        // or the item's on the sheet again. After the choice: the panel is
        // filled again.
        if (toolId == QStringLiteral("drawing.fiducial")) {
          const int item = combo->currentData().toString().toInt();
          afterEvent([this, item] { chooseFiducialItem(item); });
          return;
        }
        // Parameter Table's Rows (mitcad#8220): Chosen lists the design's
        // parameters under it. After the choice: the panel is filled again.
        if (toolId == QStringLiteral("drawing.parameter_table")) {
          afterEvent([this, toolId] {
            if (m_tool != nullptr && m_tool->id == toolId) {
              fillPanel();
            }
          });
          return;
        }
        // The Dimension tool's Type chosen while the right-click menu's
        // direction holds (mitcad#5674): its picks start again with it.
        if (id == QStringLiteral("type") && (!m_placingAlong.isEmpty() || !m_placingAxis.isEmpty()) &&
            m_tool != nullptr && m_tool->id == toolId) {
          m_sheetView->cancelPicks();
          clearToolPicks();
          showHint();
        }
        // Line's attach (mitcad#5003): its second end's angles.
        if (m_tool != nullptr && m_tool->id == toolId) {
          m_sheetView->setSegmentAngles(lineTurnsEnd(m_tool, m_options.value(toolId)));
        }
        // Section View's Placement offers Revolved with a Straight Cut alone
        // (mitcad#4032): another Cut takes it away, Removed chosen instead.
        if (id == QStringLiteral("cut") && placementBox != nullptr) {
          offerRevolved(placementBox, revolvedLabel, straightCut(combo->currentData().toString()));
        }
        // A local section's boundary (mitcad#3589): a sketched one is one
        // click on a drawn line or arc, the others corners; the clicks so
        // far dropped.
        // Where its depth comes from (mitcad#3854): a boundary waiting for
        // its depth's click is dropped too.
        // Section View's Cut (mitcad#3954): a straight line's two clicks,
        // an offset or an angled one's until its last corner is clicked
        // again; the clicks so far dropped.
        if (id == QStringLiteral("cut") && m_tool != nullptr && m_tool->id == toolId &&
            !localSectionOn(m_options.value(toolId))) {
          takeSectionCorners(m_sheetView, m_options.value(toolId));
          showHint();
        }
        // Dimension's Type (mitcad#4324): Radius and Diameter name what
        // their click takes; the hint follows the Type.
        if (id == QStringLiteral("type") && toolId == QStringLiteral("drawing.dimension") && m_tool != nullptr &&
            m_tool->id == toolId && m_toolPicks.isEmpty() && !m_sheetView->isPlacing()) {
          showHint();
        }
        if ((id == QStringLiteral("local_boundary") || id == QStringLiteral("local_depth_from")) &&
            m_tool != nullptr && m_tool->id == toolId && localSectionOn(m_options.value(toolId))) {
          m_localBoundary = ToolPicks();
          m_localDepthPending = false;
          if (!(m_localIndex >= 0 && m_localDepthOnly)) {
            m_sheetView->setPick(localSectionPick(m_options.value(toolId)), false);
          }
          showHint();
        }
        // A revolved cross-section (mitcad#3892) lies on its line: no
        // click places it; the clicks so far dropped.
        if (id == QStringLiteral("placement") && m_tool != nullptr && m_tool->id == toolId &&
            !localSectionOn(m_options.value(toolId))) {
          m_sheetView->setPick(m_tool->pick, m_tool->place && !revolvedSection(m_options.value(toolId)));
          // An offset or an angled line's corners kept (mitcad#3954).
          takeSectionCorners(m_sheetView, m_options.value(toolId));
          showHint();
        }
      });
      field = combo;
      break;
    }
    case ToolOption::Kind::Check: {
      auto* check = new QCheckBox;
      check->setChecked(value == QStringLiteral("true"));
      if (toolId == QStringLiteral("drawing.base_view")) {
        if (id == QStringLiteral("shaded")) {
          shadedBox = check;
        } else if (id == QStringLiteral("edges")) {
          edgesBox = check;
        }
      }
      connect(check, &QCheckBox::toggled, this, [this, toolId, id](bool on) {
        m_options[toolId].insert(id, on ? QStringLiteral("true") : QStringLiteral("false"));
        qDebug().noquote() << QStringLiteral("Drawing option %1: %2").arg(id, on ? QStringLiteral("on")
                                                                             : QStringLiteral("off"));
        // Half Section's own hint (mitcad#3466), before its first click.
        if (id == QStringLiteral("half") && !m_sheetView->isPlacing()) {
          showHint();
        }
        // Local Section (mitcad#3519): the corners of a boundary instead
        // of a line, or the line again; the clicks so far dropped.
        if (id == QStringLiteral("local") && m_tool != nullptr && m_tool->id == toolId) {
          // A boundary waiting for its depth's click, or a local section
          // changed from its view's panel, dropped (mitcad#3854).
          m_localBoundary = ToolPicks();
          m_localDepthPending = false;
          m_localView = 0;
          m_localIndex = -1;
          m_localDepthOnly = false;
          // A revolved cross-section needs no placing click (mitcad#3892).
          m_sheetView->setPick(on ? localSectionPick(m_options.value(toolId)) : m_tool->pick,
                               !on && m_tool->place && !revolvedSection(m_options.value(toolId)));
          if (!on) {
            takeSectionCorners(m_sheetView, m_options.value(toolId));
          }
          showHint();
        }
      });
      field = check;
      break;
    }
    case ToolOption::Kind::Text: {
      auto* edit = new QLineEdit(value);
      if (id == QStringLiteral("letter")) {
        edit->setPlaceholderText(tr("Next free"));
      }
      if (toolId == QStringLiteral("drawing.section_view") && id == QStringLiteral("depth")) {
        edit->setPlaceholderText(tr("No limit"));
        depthField = edit;
      }
      connect(edit, &QLineEdit::textChanged, this, [this, toolId, id](const QString& text) {
        m_options[toolId].insert(id, text);
        qDebug().noquote() << QStringLiteral("Drawing option %1: %2").arg(id, text);
      });
      // A Text's or a Note's words may show parameters (mitcad#2483) and
      // the properties a title block field shows (mitcad#5049), the sheet's
      // values among them (mitcad#5145).
      if (id == QStringLiteral("text") &&
          (toolId == QStringLiteral("drawing.text") || toolId == QStringLiteral("drawing.note"))) {
        addInsertParameter(edit, designParameters(m_host), {},
                           [this] { return notePropertyEntries(templatePropertyNames()); });
      }
      field = edit;
      break;
    }
    case ToolOption::Kind::Icons: {
      // A weld symbol's basic symbol chosen from icons first (mitcad#2350).
      field = iconChoices(option, value, [this, toolId, id](const QString& chosen) {
        m_options[toolId].insert(id, chosen);
        qDebug().noquote() << QStringLiteral("Drawing option %1: %2").arg(id, chosen);
      });
      break;
    }
    }
    field->setObjectName(QStringLiteral("drawingOption_") + id);
    addOptionRow(m_form, option.label, field);
  }
  if (toolId == QStringLiteral("drawing.parameter_table")) {
    addParameterToolRows();
  }
  // Orient In (mitcad#3661): only a single component or subassembly is
  // oriented in its own axes; for any other Shows the view is the
  // assembly's, and the choice waits, greyed, with the reason.
  if (orientInBox != nullptr) {
    const auto follow = [this, toolId, orientInBox] {
      const bool one = optionValue(*drawingTool(toolId), m_options.value(toolId), QStringLiteral("subject"))
                           .startsWith(QStringLiteral("occurrence:"));
      orientInBox->setEnabled(one);
      orientInBox->setToolTip(one ? tr("Component keeps the view's orientation when the assembly moves or turns "
                                       "the component")
                                  : tr("Only a single component or subassembly is oriented in its own axes"));
      qDebug().noquote() << QStringLiteral("Drawing Base View Orient In: %1")
                                .arg(one ? orientInBox->currentData().toString() : QStringLiteral("assembly (Shows)"));
    };
    follow();
    if (showsBox != nullptr) {
      connect(showsBox, &QComboBox::currentIndexChanged, orientInBox, follow);
    }
  }
  // Section Depth (mitcad#6983) is a section view's: with a cross-section,
  // removed or revolved, it waits, grayed, with the reason.
  if (depthField != nullptr && sectionTypeBox != nullptr) {
    const auto follow = [this, toolId, depthField] {
      const QHash<QString, QString> options = m_options.value(toolId);
      const bool cross = options.value(QStringLiteral("section_type")) == QStringLiteral("cross_section") ||
                         revolvedSection(options);
      depthField->setEnabled(!cross);
      depthField->setToolTip(sectionDepthTip(cross));
    };
    follow();
    connect(sectionTypeBox, &QComboBox::currentIndexChanged, depthField, follow);
    if (placementBox != nullptr) {
      connect(placementBox.data(), &QComboBox::currentIndexChanged, depthField, follow);
    }
  }
  // Step (mitcad#7285) is an exploded view's: assembled, it waits, grayed,
  // with the reason, and another exploded view lists its own.
  if (explodeBox != nullptr && stepBox != nullptr) {
    const auto offer = [explodeBox, stepBox] {
      const bool exploded = !explodeBox->currentData().toString().isEmpty();
      stepBox->setEnabled(exploded);
      stepBox->setToolTip(exploded ? explodeStepTip() : explodeStepWaitsTip());
    };
    offer();
    connect(explodeBox, &QComboBox::currentIndexChanged, stepBox, [this, toolId, explodeBox, stepBox, offer] {
      {
        const QSignalBlocker blocked(stepBox);
        stepBox->clear();
        for (const auto& [value, label] : stepChoices(explodeBox->currentData().toString())) {
          stepBox->addItem(label, value);
        }
        stepBox->setCurrentIndex(0);
      }
      m_options[toolId].insert(QStringLiteral("explode_step"), QStringLiteral("0"));
      qDebug().noquote() << QStringLiteral("Drawing Base View Step: %1 step(s) to choose from")
                                .arg(stepBox->count() - 1);
      offer();
    });
    // What a step adds is told from what is in place by its shading: Shaded
    // goes on with a step, and can be turned off again.
    if (shadedBox != nullptr) {
      connect(stepBox, &QComboBox::currentIndexChanged, shadedBox, [stepBox, shadedBox] {
        if (stepBox->currentData().toString() != QStringLiteral("0")) {
          shadedBox->setChecked(true);
        }
      });
    }
  }
  // Edges (mitcad#4621) applies to a shaded view: without Shaded it waits,
  // grayed, with the reason.
  if (shadedBox != nullptr && edgesBox != nullptr) {
    const auto follow = [edgesBox](bool shaded) {
      edgesBox->setEnabled(shaded);
      edgesBox->setToolTip(shaded ? edgesTip() : edgesUnshadedReason());
    };
    follow(shadedBox->isChecked());
    connect(shadedBox, &QCheckBox::toggled, edgesBox, follow);
  }
  // A tool without picks (Model Items, mitcad#1406): the views it works on
  // and its Apply.
  if (tool.pick == SheetPick::None && tool.command != nullptr) {
    const QList<int> views = m_sheetView->selectedViews();
    QStringList ids;
    for (const int view : views) {
      ids << QString::number(view);
    }
    m_form->addRow(tr("Views"), panelValue(views.isEmpty() ? tr("All of the sheet's") : ids.join(QStringLiteral(", "))));
    auto* apply = new QPushButton(tr("Apply"));
    apply->setObjectName(QStringLiteral("drawingToolApply"));
    connect(apply, &QPushButton::clicked, this, [this] { afterEvent([this] { applyTool(); }); });
    m_form->addRow(QString(), apply);
  }
}

void DrawingWorkspace::applyTool() {
  if (m_tool == nullptr || m_tool->pick != SheetPick::None || m_tool->command == nullptr) {
    return;
  }
  const DrawingToolDef* tool = m_tool;
  const QList<int> views = m_sheetView->selectedViews();
  ToolPicks picks;
  QStringList ids;
  for (const int view : views) {
    picks.picks.append(view);
    ids << QString::number(view);
  }
  const QJsonObject command = toolCommand(*tool, picks, m_options.value(tool->id));
  if (command.isEmpty()) {
    setStatus(tr("%1: choose what it brings in.").arg(tool->name), true);
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing %1 on %2")
                            .arg(tool->name, views.isEmpty() ? QStringLiteral("all views")
                                                             : QStringLiteral("views ") + ids.join(QStringLiteral(", ")));
  if (run(command)) {
    setTool(nullptr);
  }
}

void DrawingWorkspace::editView(int view, const QString& field, const QString& value) {
  const SheetView* shown = m_sheetView->view(view);
  if (shown == nullptr) {
    return;
  }
  const QJsonObject command =
      viewEdit(m_drawing, view, field, value, shown->json.value(QStringLiteral("style")).toObject());
  if (command.isEmpty()) {
    setStatus(tr("%1 is not a size.").arg(value), true);
    return;
  }
  // A new scale (mitcad#1997): the old lines scaled meanwhile, until the
  // model's new ones come; as they were when it refuses or is cancelled.
  const bool scaling = field == QStringLiteral("scale") && showScaling(view, value);
  afterEvent([this, command, scaling] {
    if (!run(command) && scaling) {
      m_sheetView->clearUpdating();
    }
  });
}

bool DrawingWorkspace::showScaling(int view, const QString& value) {
  const SheetView* shown = m_sheetView->view(view);
  if (shown == nullptr) {
    return false;
  }
  const double now = shown->json.value(QStringLiteral("scale")).toDouble();
  // The new scale where the panel knows it: a ratio, or its parent's (the
  // panel's automatic scale); Fit the Sheet is the model's to choose.
  std::optional<double> next;
  if (value == QStringLiteral("auto")) {
    next = scaleRatio(shown->json.value(QStringLiteral("automatic_scale")).toString());
  } else if (value == QStringLiteral("sheet")) {
    next = scaleRatio(shown->json.value(QStringLiteral("sheet_scale_text")).toString());
  } else if (value != QStringLiteral("fit")) {
    next = scaleRatio(value);
  }
  const double factor = next && now > 0.0 ? *next / now : 1.0;
  // The views whose scale follows it (its projected views, sections and
  // details without a scale of their own, and those at the sheet's scale
  // when it is this view's, mitcad#6965) change with it.
  QList<int> views{view};
  if (sheetScaleView(m_sheet, true).value(QStringLiteral("id")).toInt() == view) {
    for (const SheetView& v : m_sheetView->views()) {
      if (v.id != view && v.json.value(QStringLiteral("sheet_scale")).toBool()) {
        views.append(v.id);
      }
    }
  }
  bool grew = true;
  while (grew) {
    grew = false;
    for (const SheetView& v : m_sheetView->views()) {
      if (!views.contains(v.id) && views.contains(v.parent) &&
          !v.json.value(QStringLiteral("own_scale")).toBool() &&
          !v.json.value(QStringLiteral("sheet_scale")).toBool()) {
        views.append(v.id);
        grew = true;
      }
    }
  }
  m_sheetView->showUpdating(views, factor);
  return true;
}

void DrawingWorkspace::watchScale(QComboBox* combo, const std::function<void(const QString&)>& chosen) {
  combo->setEditable(true);
  combo->setInsertPolicy(QComboBox::NoInsert);
  // No completion: "1" and Enter is 1:1 typed, not the list's 10:1.
  combo->setCompleter(nullptr);
  QLineEdit* line = combo->lineEdit();
  // The error border of the app's fields (CommandPanel's), on the text.
  const auto showError = [line](bool error) {
    line->setProperty("invalid", error);
    setErrorStyleSheet(line, error ? QStringLiteral("border: 1px solid %1;") : QString());
  };
  // A choice picked in the list and its text sent with Enter come both:
  // the change is sent once.
  const auto sent = std::make_shared<QString>(combo->currentData().toString());
  const auto take = [chosen, sent](const QString& value) {
    if (value != *sent) {
      *sent = value;
      chosen(value);
    }
  };
  connect(combo, &QComboBox::activated, this, [combo, showError, take](int index) {
    showError(false);
    take(combo->itemData(index).toString());
  });
  connect(line, &QLineEdit::editingFinished, this, [this, combo, line, showError, take] {
    QList<QPair<QString, QString>> choices;
    for (int i = 0; i < combo->count(); ++i) {
      choices.append({combo->itemData(i).toString(), combo->itemText(i)});
    }
    const QString text = line->text().trimmed();
    // Several views whose scales differ (mitcad#5471): nothing chosen and
    // nothing typed changes nothing.
    if (text.isEmpty() && combo->currentIndex() < 0) {
      showError(false);
      return;
    }
    const std::optional<QString> value = scaleEntry(text, choices);
    if (!value) {
      showError(true);
      qDebug().noquote() << QStringLiteral("Drawing scale refused: %1").arg(logname::text(text));
      setStatus(tr("A scale is a ratio such as 2:3 or 1:1.5, or inches to feet such as 3/4\" = 1', not %1.").arg(text),
                true);
      return;
    }
    showError(false);
    take(*value);
  });
  connect(line, &QLineEdit::textEdited, this, [showError] { showError(false); });
}

bool DrawingWorkspace::imperialSheet() const {
  const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(m_sheet).toObject();
  const QString own = sheet.value(QStringLiteral("units")).toString();
  const QString unit = own.isEmpty() ? m_host.model().lengthUnit() : own;
  return unit == QStringLiteral("in") || unit == QStringLiteral("ft");
}

QJsonObject DrawingWorkspace::sheetScaleView(int sheet, bool other) const {
  return sheetScaleSource(m_answer.value(QStringLiteral("sheets")).toArray().at(sheet).toObject(), other);
}

void DrawingWorkspace::settleScaleOption(const QString& tool) {
  if (tool != QStringLiteral("drawing.base_view") && tool != QStringLiteral("drawing.flat_pattern_view")) {
    return;
  }
  const bool based = !sheetScaleView(m_sheet).isEmpty();
  if (based && !m_scaleSettled) {
    m_options[tool].insert(QStringLiteral("scale"), QStringLiteral("sheet"));
    qDebug().noquote() << QStringLiteral("Drawing option scale starts at the sheet's");
  }
  m_scaleSettled = based;
}

QString DrawingWorkspace::shownPaperUnit() const {
  const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(m_sheet).toObject();
  return paperUnit(m_answer.value(QStringLiteral("paper_units")).toString(),
                   sheet.value(QStringLiteral("units")).toString(), m_host.model().lengthUnit());
}

void DrawingWorkspace::fillDrawingSettings() {
  const auto send = [this](const QString& field, const QString& value) {
    const QJsonObject command = drawingDefaultsEdit(m_drawing, field, value);
    if (command.isEmpty()) {
      return false;
    }
    afterEvent([this, command] { run(command); });
    return true;
  };
  // The pattern of the center marks and centerlines added by hand whose
  // own is Auto.
  QList<QPair<QString, QString>> patterns{{QStringLiteral("auto"), tr("Auto")}};
  patterns.append(patternChoices());
  const QString ownPattern = m_answer.value(QStringLiteral("center_pattern")).toString(QStringLiteral("auto"));
  QComboBox* pattern = comboOf(patterns, ownPattern);
  pattern->setObjectName(QStringLiteral("drawingDefaultCenterPattern"));
  pattern->setToolTip(tr("The pattern of the center marks and centerlines added by hand without their own"));
  connect(pattern, &QComboBox::currentIndexChanged, this, [send, pattern, ownPattern] {
    const QString chosen = pattern->currentData().toString();
    if (chosen != ownPattern) {
      send(QStringLiteral("center_pattern"), chosen);
    }
  });
  m_form->addRow(tr("Center Line Pattern"), pattern);
  // A length field of the drawing's: kept in paper mm, shown and typed in
  // its Paper Units (mitcad#4580); empty for its default (`fallback` mm).
  // `tip` and `refusal` take the unit and the limits in it.
  const QString paper = shownPaperUnit();
  const auto length = [this, send, paper](const QString& field, double fallback, double minimum, double maximum,
                                          const QString& tip, const QString& refusal, const QString& label,
                                          const char* object) {
    const QJsonValue own = m_answer.value(field);
    const QString shownValue = own.isDouble() ? paperLengthText(own.toDouble(), paper) : QString();
    auto* edit = new QLineEdit(shownValue);
    edit->setObjectName(QString::fromLatin1(object));
    edit->setPlaceholderText(paperLengthText(fallback, paper));
    edit->setToolTip(tip);
    connect(edit, &QLineEdit::editingFinished, this,
            [this, send, edit, field, shownValue, refusal, paper, minimum, maximum] {
      const QString text = edit->text().trimmed();
      // Left as shown (a rounded value only focused and left): the stored
      // length stays.
      if (text == shownValue) {
        return;
      }
      QString number;
      if (!text.isEmpty()) {
        const std::optional<double> millimetres = paperLengthMillimetres(text, paper);
        if (millimetres) {
          number = paperMillimetreValue(paperLengthWithin(*millimetres, minimum, maximum, paper));
        }
        if (!millimetres || !send(field, number)) {
          setStatus(refusal, true);
          edit->setText(shownValue);
        }
        return;
      }
      send(field, number);
    });
    m_form->addRow(label, edit);
  };
  const auto in = [paper](double millimetres) { return paperLengthCaption(millimetres, paper); };
  length(QStringLiteral("center_reach"), 0.0, -100.0, 100.0,
         tr("How much further every end of the center marks and centerlines added by hand reaches, %1").arg(paper),
         tr("A center line's extra reach is from %1 to %2.").arg(in(-100.0), in(100.0)),
         tr("Center Line Reach (%1)").arg(paper), "drawingDefaultCenterReach");
  // Extension Line Gap (mitcad#4359): every extension line of the drawing.
  length(QStringLiteral("extension_gap"), 1.0, 0.0, 10.0,
         tr("How far every extension line stands off the edge, corner or center mark it starts from, %1").arg(paper),
         tr("An extension line's gap is from %1 to %2.").arg(in(0.0), in(10.0)),
         tr("Extension Line Gap (%1)").arg(paper), "drawingDefaultExtensionGap");
  length(QStringLiteral("letter_gap"), 1.5, 0.0, 100.0,
         tr("How far a section's letter stands behind its arrow on the cutting line, %1").arg(paper),
         tr("A section letter's gap is from %1 to %2.").arg(in(0.0), in(100.0)),
         tr("Section Letter Gap (%1)").arg(paper), "drawingDefaultLetterGap");
  // The letters' height of every view's label and of its section and
  // detail letters (mitcad#4360).
  length(QStringLiteral("label_height"), 5.0, 1.8, 20.0,
         tr("The letters' height of the views' labels and of the section and detail letters, %1").arg(paper),
         tr("A view label's height is from %1 to %2.").arg(in(1.8), in(20.0)),
         tr("View Label Height (%1)").arg(paper), "drawingDefaultLabelHeight");
  // Two switches: new sections cut only along their line; a dimension
  // dragged shows its whole box.
  const auto check = [this, send](const QString& field, const QString& tip, const QString& label, const char* object) {
    // A switch carries its own label, on a row of its own (mitcad#5885).
    auto* box = new QCheckBox(label);
    box->setObjectName(QString::fromLatin1(object));
    box->setChecked(m_answer.value(field).toBool());
    box->setToolTip(tip);
    connect(box, &QCheckBox::toggled, this, [send, field](bool on) {
      send(field, on ? QStringLiteral("true") : QStringLiteral("false"));
    });
    m_form->addRow(box);
  };
  check(QStringLiteral("sections_along_line"), tr("New section views cut only along their line, not across the whole view"),
        tr("New Sections Only Along the Line"), "drawingDefaultSectionsAlongLine");
  check(QStringLiteral("drag_box"), tr("A dimension being dragged shows its whole box as well as itself"),
        tr("Show Dimension Drag Box"), "drawingDefaultDragBox");
  // Snap to Grid and its step (mitcad#4137): views on the sheet's grid,
  // annotations on their view's.
  // The steps keep their sizes in paper mm (the choices' data); only their
  // captions are in the Paper Units (mitcad#4580).
  const double ownStep = m_answer.value(QStringLiteral("grid")).toDouble(5.0);
  QList<QPair<QString, QString>> steps;
  for (const double step : {1.0, 2.0, 5.0, 10.0}) {
    steps.append({QString::number(step), in(step)});
  }
  // A step set otherwise (a script's) is shown as it is.
  if (std::none_of(steps.cbegin(), steps.cend(),
                   [ownStep](const QPair<QString, QString>& s) { return s.first.toDouble() == ownStep; })) {
    steps.append({paperMillimetreValue(ownStep), in(ownStep)});
  }
  QComboBox* grid = comboOf(steps, paperMillimetreValue(ownStep));
  grid->setObjectName(QStringLiteral("drawingDefaultGrid"));
  grid->setToolTip(tr("The step of the grid that views and annotations snap to: one of the list or any typed"));
  // Any step typed (mitcad#4703), as a scale field takes any ratio
  // (watchScale): editable, nothing added to the list, no completion (a
  // typed "1" stays 1, not the list's 10), the error border on a bad entry.
  grid->setEditable(true);
  grid->setInsertPolicy(QComboBox::NoInsert);
  grid->setCompleter(nullptr);
  QLineEdit* gridLine = grid->lineEdit();
  const auto gridError = [gridLine](bool error) {
    gridLine->setProperty("invalid", error);
    setErrorStyleSheet(gridLine, error ? QStringLiteral("border: 1px solid %1;") : QString());
  };
  // A step picked in the list and its caption sent with Enter come both:
  // the edit is sent once.
  const auto sentStep = std::make_shared<double>(ownStep);
  const auto takeStep = [send, sentStep](double step) {
    if (step != *sentStep) {
      *sentStep = step;
      send(QStringLiteral("grid"), paperMillimetreValue(step));
    }
  };
  connect(grid, &QComboBox::activated, this, [grid, gridError, takeStep](int index) {
    bool number = false;
    const double step = grid->itemData(index).toString().toDouble(&number);
    if (number) {
      gridError(false);
      takeStep(step);
    }
  });
  connect(gridLine, &QLineEdit::editingFinished, this, [this, grid, gridLine, gridError, takeStep, paper, in] {
    QList<QPair<QString, QString>> choices;
    for (int i = 0; i < grid->count(); ++i) {
      choices.append({grid->itemData(i).toString(), grid->itemText(i)});
    }
    const QString text = gridLine->text().trimmed();
    const std::optional<double> step = paperGridStep(text, choices, paper);
    if (!step) {
      gridError(true);
      qDebug().noquote() << QStringLiteral("Drawing grid step refused: %1, error border %2")
                                .arg(text, gridLine->property("invalid").toBool() ? QStringLiteral("shown")
                                                                                   : QStringLiteral("not shown"));
      setStatus(tr("A drawing's grid step is from %1 to %2.").arg(in(kPaperGridStepMin), in(kPaperGridStepMax)),
                true);
      return;
    }
    gridError(false);
    takeStep(*step);
  });
  connect(gridLine, &QLineEdit::textEdited, this, [gridError] { gridError(false); });
  m_form->addRow(tr("Grid"), grid);
  check(QStringLiteral("snap_grid"),
        tr("Views snap to the sheet's grid, annotations to their view's grid; Alt places freely"),
        tr("Snap to Grid"), "drawingDefaultSnapGrid");
  // A linear dimension's text in the middle, its line on the grid
  // (mitcad#7441).
  check(QStringLiteral("center_dimension_text"),
        tr("With Snap to Grid, linear dimensions keep their text centered and their line on the grid"),
        tr("Center Dimension Text"), "drawingDefaultCenterDimensionText");
  // Line Widths (mitcad#4683): the widths of every thin, thick and extra
  // thick line of the drawing, on the sheet, in print and in its files;
  // Custom's own three widths under it. Standard leaves them alone.
  const QString ownWidths = m_answer.value(QStringLiteral("line_widths")).toString(QStringLiteral("iso_128"));
  QComboBox* widths = comboOf({{QStringLiteral("iso_128"), tr("ISO 128")},
                               {QStringLiteral("asme_y14_2"), tr("ASME Y14.2")},
                               {QStringLiteral("custom"), tr("Custom")}},
                              ownWidths);
  widths->setObjectName(QStringLiteral("drawingDefaultLineWidths"));
  widths->setToolTip(tr("The widths of the drawing's thin, thick and extra thick lines"));
  connect(widths, &QComboBox::currentIndexChanged, this, [send, widths, ownWidths] {
    const QString chosen = widths->currentData().toString();
    if (chosen != ownWidths) {
      send(QStringLiteral("line_widths"), chosen);
    }
  });
  m_form->addRow(tr("Line Widths"), widths);
  if (ownWidths == QStringLiteral("custom")) {
    const QString refused = tr("A line's width is from %1 to %2.").arg(in(0.05), in(2.0));
    length(QStringLiteral("thin_width"), 0.18, 0.05, 2.0,
           tr("The width of thin lines: dimensions, hidden edges, center lines, %1").arg(paper), refused,
           tr("Thin Line Width (%1)").arg(paper), "drawingDefaultThinWidth");
    length(QStringLiteral("thick_width"), 0.35, 0.05, 2.0, tr("The width of thick lines: visible edges, %1").arg(paper),
           refused, tr("Thick Line Width (%1)").arg(paper), "drawingDefaultThickWidth");
    length(QStringLiteral("extra_thick_width"), 0.7, 0.05, 2.0,
           tr("The width of extra thick lines chosen with Edit Line, %1").arg(paper), refused,
           tr("Extra Thick Line Width (%1)").arg(paper), "drawingDefaultExtraThickWidth");
  }
  // New Dimension Color (mitcad#6704): what a dimension added from now on
  // starts with, Auto (none) or a drafting color, drawn as an annotation's
  // Color row; each dimension's own Color still changes it.
  const QString ownColor = m_answer.value(QStringLiteral("dimension_color")).toString();
  qDebug().noquote() << QStringLiteral("Drawing settings New Dimension Color: %1")
                            .arg(ownColor.isEmpty() ? QStringLiteral("auto") : ownColor);
  // A sheet still being worked out lists no colors yet: its own is named all
  // the same.
  QJsonArray palette = m_sheetView->annotationColors();
  if (!ownColor.isEmpty() && std::none_of(palette.cbegin(), palette.cend(), [&ownColor](const QJsonValue& value) {
        return value.toObject().value(QStringLiteral("color")).toString() == ownColor;
      })) {
    palette.append(QJsonObject{{QStringLiteral("color"), ownColor}});
  }
  QComboBox* color = colorCombo(palette, ownColor, false);
  color->setObjectName(QStringLiteral("drawingDefaultDimensionColor"));
  color->setToolTip(tr("The color new dimensions start with; those already placed keep theirs"));
  connect(color, &QComboBox::currentIndexChanged, this, [send, color, ownColor] {
    const QString chosen = color->currentData().toString();
    if (chosen != ownColor) {
      send(QStringLiteral("dimension_color"), chosen);
    }
  });
  m_form->addRow(tr("New Dimension Color"), color);
}

void DrawingWorkspace::fillLinkedViewPanel(int id, const QJsonObject& json) {
  m_panelTitle->setText(tr("Linked View %1").arg(id));
  if (const QString error = json.value(QStringLiteral("error")).toString(); !error.isEmpty()) {
    // Its design, drawing or view is gone (mitcad#3661): the placement
    // stays with the reason, to be deleted or brought back in the source.
    auto* why = new QLabel(userText(error));
    why->setWordWrap(true);
    setErrorStyleSheet(why);
    m_form->addRow(why);
  }
  if (json.value(QStringLiteral("hidden")).toBool()) {
    addHiddenRow(tr("Hidden: it is not on the sheet."), id, 0);
  }
  // Where it is defined: the linked design's file, its drawing and the view
  // there, by name.
  const QString design = QFileInfo(json.value(QStringLiteral("source")).toString()).fileName();
  QString drawing = json.value(QStringLiteral("source_name")).toString();
  if (drawing.isEmpty()) {
    drawing = json.value(QStringLiteral("label")).toString();
  }
  const QString kind = json.value(QStringLiteral("source_kind")).toString();
  // A model space view there (mitcad#5591): named as its own panel does, by
  // its number there (mitcad#6105).
  const int sourceView = json.value(QStringLiteral("source_view")).toInt();
  const int number = json.value(QStringLiteral("source_model_space_number")).toInt(sourceView);
  const QString kindText = json.value(QStringLiteral("source_model_space")).toBool() ? tr("Model Space View")
                           : kind == QStringLiteral("base")                          ? tr("Base View")
                           : kind == QStringLiteral("projected") ? tr("Projected View")
                           : kind == QStringLiteral("section")   ? tr("Section View")
                           : kind == QStringLiteral("detail")    ? tr("Detail View")
                           : kind == QStringLiteral("auxiliary") ? tr("Auxiliary View")
                                                                 : QString();
  QString viewText = json.value(QStringLiteral("source_label")).toString();
  if (viewText.isEmpty()) {
    viewText = kindText.isEmpty() ? tr("View %1").arg(sourceView) : tr("%1 %2").arg(kindText).arg(number);
  }
  auto* from = new QLabel(tr("%1 › %2 › %3").arg(design, drawing, viewText));
  from->setWordWrap(true);
  from->setObjectName(QStringLiteral("drawingLinkedViewSource"));
  from->setToolTip(tr("Its geometry, dimensions and annotations are edited in its own drawing"));
  m_form->addRow(tr("Source"), from);
  // Its scale here: its own drawing's, or one of its own on this sheet; on
  // an inch or foot sheet the architectural scales too, kept as chosen
  // (mitcad#5188).
  const QString ownScale = json.value(QStringLiteral("own_scale")).toBool()
                               ? json.value(QStringLiteral("scale_text")).toString()
                               : QStringLiteral("auto");
  QComboBox* scales = comboOf(scaleChoices(false, imperialSheet()), ownScale);
  scales->setItemText(0, json.value(QStringLiteral("own_scale")).toBool()
                             ? tr("Its Own Drawing's")
                             : tr("Its Own Drawing's (%1)").arg(json.value(QStringLiteral("scale_text")).toString()));
  scales->setObjectName(QStringLiteral("drawingViewScale"));
  watchScale(scales, [this, id](const QString& chosen) { editView(id, QStringLiteral("scale"), chosen); });
  m_form->addRow(tr("Scale"), scales);
  auto* open = new QPushButton(tr("Edit in Source Drawing"));
  open->setObjectName(QStringLiteral("drawingLinkedViewOpen"));
  open->setToolTip(tr("Opens its design with this view selected in its drawing; saved edits show here"));
  connect(open, &QPushButton::clicked, this, [this, id] { afterEvent([this, id] { openLinkedSource(id); }); });
  m_form->addRow(open);
  qDebug().noquote() << QStringLiteral("Drawing linked view %1 panel: %2, scale %3%4")
                            .arg(id)
                            .arg(from->text(), scales->currentText(),
                                 json.value(QStringLiteral("broken")).toBool() ? QStringLiteral(", broken")
                                                                               : QString());
}

void DrawingWorkspace::openLinkedSource(int id) {
  const SheetView* view = m_sheetView->view(id);
  if (view == nullptr || view->type != QStringLiteral("linked")) {
    return;
  }
  const QJsonObject json = view->json;
  const QString source = json.value(QStringLiteral("source")).toString();
  const QString drawing = json.value(QStringLiteral("source_drawing")).toString();
  const int sheet = json.value(QStringLiteral("source_sheet")).toInt();
  const int inSource = json.value(QStringLiteral("source_view")).toInt();
  qDebug().noquote() << QStringLiteral("Drawing linked view %1: Edit in Source Drawing (%2, %3, sheet %4, view %5)")
                            .arg(id)
                            .arg(source, drawing)
                            .arg(sheet)
                            .arg(inSource);
  emit linkedSourceOpened(source, drawing, sheet, inSource);
}

QStringList DrawingWorkspace::containingSourceFiles() const {
  QStringList files;
  if (!isOpen() || m_sheetView == nullptr) {
    return files;
  }
  for (const SheetView& view : m_sheetView->views()) {
    const QString file = view.json.value(QStringLiteral("file")).toString();
    if (view.type == QStringLiteral("linked") && view.json.value(QStringLiteral("containing")).toBool() &&
        !file.isEmpty() && !files.contains(file)) {
      files << file;
    }
  }
  return files;
}

bool DrawingWorkspace::placeLinkedView(const QJsonObject& choice) {
  if (!isOpen() || m_cutSheet) {
    return false;
  }
  QJsonObject command = choice;
  command.insert(QStringLiteral("cmd"), QStringLiteral("add_linked_drawing_view"));
  command.insert(QStringLiteral("drawing"), m_drawing);
  command.insert(QStringLiteral("sheet"), m_sheet);
  // Its place on the sheet's grid while Snap to Grid is on (mitcad#4137).
  if (m_snapGrid) {
    command.insert(QStringLiteral("on_grid"), true);
  }
  QJsonObject result;
  if (!run(command, &result)) {
    return false;
  }
  const int added = result.value(QStringLiteral("view")).toInt();
  qDebug().noquote() << QStringLiteral("Drawing linked view placed: view %1 of %2%3")
                            .arg(added)
                            .arg(choice.value(QStringLiteral("source")).toString(),
                                 m_snapGrid ? QStringLiteral(", on the %1 mm grid").arg(millimetres(m_gridStep))
                                            : QString());
  if (added != 0) {
    m_sheetView->selectView(added);
  }
  return true;
}

void DrawingWorkspace::fillViewPanel(int id) {
  const SheetView* view = m_sheetView->view(id);
  if (view == nullptr) {
    return;
  }
  const QJsonObject json = view->json;
  const QString type = view->type;
  if (type == QStringLiteral("linked")) {
    fillLinkedViewPanel(id, json);
    return;
  }
  // A model space viewport (mitcad#5584): its scale, frame and layers.
  if (json.value(QStringLiteral("subject")).toObject().value(QStringLiteral("type")).toString() ==
      QLatin1String("model_space")) {
    fillModelSpaceViewPanel(id, json);
    return;
  }
  const QString kind = type == QStringLiteral("base")        ? tr("Base View")
                       : type == QStringLiteral("projected") ? tr("Projected View")
                       : type == QStringLiteral("section")   ? tr("Section View")
                       : type == QStringLiteral("auxiliary") ? tr("Auxiliary View")
                                                             : tr("Detail View");
  m_panelTitle->setText(tr("%1 %2").arg(kind).arg(id));
  const QJsonObject viewStyle = json.value(QStringLiteral("style")).toObject();
  const auto edit = [this, id](const QString& field, const QString& value) { editView(id, field, value); };
  const auto named = [](QWidget* widget, const char* name) {
    widget->setObjectName(QString::fromLatin1(name));
    return widget;
  };
  if (!view->error.isEmpty()) {
    auto* why = new QLabel(view->error);
    why->setWordWrap(true);
    setErrorStyleSheet(why); // the view is missing (mitcad#1041)
    m_form->addRow(why);
  }
  // Hidden (mitcad#2620): chosen in the Drawings card, it is not on the
  // sheet; Show on Sheet draws it again.
  if (json.value(QStringLiteral("hidden")).toBool()) {
    addHiddenRow(tr("Hidden: it and its annotations are not on the sheet."), id, 0);
  }
  // Bodies or occurrences it keeps that are gone (mitcad#1293): each
  // warning once, with how many times it came (GitHub mitcad/Mitcad#694:
  // a label for each of 141 bodies gone made the panel far taller than the
  // window).
  QStringList warnings;
  for (const QJsonValue& warning : json.value(QStringLiteral("warnings")).toArray()) {
    warnings << userText(warning.toString());
  }
  QStringList said;
  for (const RepeatedText& warning : repeatedTexts(warnings)) {
    auto* gone = new QLabel(timesText(warning));
    gone->setWordWrap(true);
    setWarningStyleSheet(gone);
    m_form->addRow(gone);
    said << gone->text();
  }
  if (!said.isEmpty()) {
    // How many warnings, and the labels that say them ("; " between).
    qDebug().noquote() << QStringLiteral("Drawing view %1 panel warnings (%2 of them): %3")
                              .arg(id)
                              .arg(warnings.size())
                              .arg(logname::text(said.join(QStringLiteral("; "))));
  }
  // Out of date (mitcad#3649): in the warning's box, as its marker on the
  // sheet says; a view from an out-of-date base view is traced to it.
  const auto staleBox = [this](const QString& message, const char* name) {
    auto* box = new QLabel(noticeHtml(NoticeLevel::Warning, message, palette()));
    box->setObjectName(QString::fromLatin1(name));
    box->setTextFormat(Qt::RichText);
    box->setWordWrap(true);
    box->setAccessibleName(noticeLevelText(NoticeLevel::Warning, message));
    setWarningStyleSheet(box, QStringLiteral("color: %1; background: %2; padding: 4px; border-radius: 3px;"),
                         ColorRole::WarningFill);
    m_form->addRow(box);
  };
  const int staleBase = json.value(QStringLiteral("out_of_date_from")).toInt();
  const SheetView* baseView = m_sheetView->view(staleBase);
  const QJsonValue staleSheet = json.value(QStringLiteral("out_of_date_from_sheet"));
  if (staleMarked(json)) {
    staleBox(tr("View out of date: %1. Update from Model brings it up to date.").arg(staleText(json)),
             "drawingViewOutOfDate");
    qDebug().noquote() << QStringLiteral("Drawing view %1 panel: out of date, %2 not shown, %3 gone")
                              .arg(id)
                              .arg(staleMissing(json))
                              .arg(staleGone(json));
  } else if (baseView != nullptr && staleMarked(baseView->json)) {
    staleBox(tr("Out of date: it shows what Base View %1 shows, which is out of date.").arg(staleBase),
             "drawingViewOutOfDateFrom");
    auto* base = new QPushButton(tr("Select Base View"));
    base->setToolTip(tr("Selects the view this one is made from, to update it"));
    connect(base, &QPushButton::clicked, this, [this, staleBase] { selectNow(staleBase, 0); });
    m_form->addRow(named(base, "drawingViewSelectBase"));
    qDebug().noquote() << QStringLiteral("Drawing view %1 panel: out of date from view %2").arg(id).arg(staleBase);
  } else if (staleBase != 0 && staleSheet.isDouble()) {
    // Its base view is on another sheet (mitcad#6961), which the button
    // shows with the view selected.
    const int sheet = staleSheet.toInt();
    const QString name =
        m_answer.value(QStringLiteral("sheets")).toArray().at(sheet).toObject().value(QStringLiteral("name")).toString();
    staleBox(tr("Out of date: it shows what Base View %1 on %2 shows, which is out of date.").arg(staleBase).arg(name),
             "drawingViewOutOfDateFrom");
    auto* base = new QPushButton(tr("Select Base View"));
    base->setToolTip(tr("Selects the view this one is made from, to update it"));
    connect(base, &QPushButton::clicked, this, [this, sheet, staleBase] {
      afterEvent([this, sheet, staleBase] { selectItem(sheet, staleBase, 0); });
    });
    m_form->addRow(named(base, "drawingViewSelectBase"));
    qDebug().noquote() << QStringLiteral("Drawing view %1 panel: out of date from view %2 on sheet %3")
                              .arg(id)
                              .arg(staleBase)
                              .arg(sheet + 1);
  }
  const QJsonObject subject = json.value(QStringLiteral("subject")).toObject();
  const bool flat = subject.value(QStringLiteral("type")).toString() == QStringLiteral("flat_pattern");
  if (type == QStringLiteral("base") && flat) {
    // A Flat Pattern's view (mitcad#2280): square onto the blank, its
    // orientation the pattern's; what it shows by name, and its bend
    // notes on or off.
    const QJsonObject pattern = json.value(QStringLiteral("flat_pattern")).toObject();
    QString body = pattern.value(QStringLiteral("name")).toString();
    try {
      // Not drawn (its reason above): still by the body's name.
      if (body.isEmpty()) {
        body = readModel().bodyName(subject.value(QStringLiteral("body")).toString());
      }
      // One in an occurrence as the Shows list names it (mitcad#7661).
      const QString path = subject.value(QStringLiteral("occurrence")).toString();
      if (!path.isEmpty()) {
        const QString names = occurrenceNames(
            component(), readModel().queryObject({{QStringLiteral("query"), QStringLiteral("components")}}), path);
        if (!names.isEmpty()) {
          body = names + QLatin1Char('/') + body;
        }
      }
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Drawing Flat Pattern's body not named: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
    auto* shows = new QLabel(flatPatternLabel(body));
    shows->setWordWrap(true);
    m_form->addRow(tr("Shows"), named(shows, "drawingViewShowsFlat"));
    // Its switches carry their own labels, each on a row of its own
    // (docs/ui-conventions.md, mitcad#5885).
    auto* notes = new QCheckBox(tr("Bend Notes"));
    notes->setChecked(subject.value(QStringLiteral("bend_notes")).toBool(true));
    notes->setToolTip(tr("Each bend line's direction, angle and inside radius"));
    connect(notes, &QCheckBox::toggled, this,
            [edit](bool on) { edit(QStringLiteral("bend_notes"), on ? QStringLiteral("true") : QStringLiteral("false")); });
    m_form->addRow(named(notes, "drawingViewBendNotes"));
    // Flip (mitcad#4696): the blank seen from the other side of the
    // body's Seen From, for this view alone; its bend lines, notes and
    // bend tables follow.
    auto* flip = new QCheckBox(tr("Flip"));
    flip->setChecked(subject.value(QStringLiteral("flipped")).toBool(false));
    flip->setToolTip(tr("Show the blank from the other side of the body's Seen From"));
    connect(flip, &QCheckBox::toggled, this,
            [edit](bool on) { edit(QStringLiteral("flipped"), on ? QStringLiteral("true") : QStringLiteral("false")); });
    m_form->addRow(named(flip, "drawingViewFlatFlip"));
  } else if (type == QStringLiteral("base")) {
    const DrawingToolDef& base = *drawingTool(QStringLiteral("drawing.base_view"));
    const QJsonValue direction = json.value(QStringLiteral("direction"));
    QList<QPair<QString, QString>> directions;
    for (const ToolOption& option : base.options) {
      if (option.id == QStringLiteral("direction")) {
        directions = option.choices;
      }
    }
    // The design's named views after Current View (mitcad#4361): one
    // chosen sends its direction, copied as Current View's.
    directions.append(namedViewChoices(namedViews()));
    // A given direction (Current View or a named view when it was placed)
    // is not one of the list's: shown as Given; Current View takes the 3D
    // view's again.
    QComboBox* orientation = comboOf(directions, direction.isString() ? direction.toString() : QString());
    if (!direction.isString()) {
      orientation->addItem(tr("Given"), QString());
      orientation->setCurrentIndex(orientation->count() - 1);
    }
    connect(orientation, &QComboBox::currentIndexChanged, this, [this, id, orientation] {
      const QString value = orientation->currentData().toString();
      if (!value.isEmpty()) {
        setDirection(id, value);
      }
    });
    m_form->addRow(tr("Orientation"), named(orientation, "drawingViewOrientation"));
    // Orient In (mitcad#3661): a single component or subassembly in its
    // own origin and axes, so that it keeps its orientation when the
    // assembly moves or turns it, or in the assembly's; one undo step.
    // Any other Shows is the assembly's, greyed with the reason.
    const QString frame = json.value(QStringLiteral("frame")).toString(QStringLiteral("assembly"));
    QComboBox* orientIn = comboOf(frameChoices(), frame);
    const bool one = subject.value(QStringLiteral("type")).toString() == QStringLiteral("occurrence");
    orientIn->setEnabled(one);
    orientIn->setToolTip(one ? tr("Component keeps the view's orientation when the assembly moves or turns the "
                                  "component")
                             : tr("Only a single component or subassembly is oriented in its own axes"));
    connect(orientIn, &QComboBox::currentIndexChanged, this, [edit, orientIn, frame] {
      const QString chosen = orientIn->currentData().toString();
      if (chosen != frame) {
        qDebug().noquote() << QStringLiteral("Drawing view oriented in: %1").arg(chosen);
        edit(QStringLiteral("frame"), chosen);
      }
    });
    addFittedRow(tr("Orient In"), named(orientIn, "drawingViewOrientIn"));
    // Its Display State (mitcad#5547): the bodies a Display State of the
    // design shows, worked out by the model each time the view is drawn,
    // without applying the state; None after a state shows what the 3D
    // view shows now (as Update from Model). One undo step. A state that
    // was deleted stays chosen by its name, marked so; the model's warning
    // above says what the view shows instead. A design without Display
    // States and a view without one get no row: it would only offer None
    // and make the panel taller.
    const bool byState = subject.value(QStringLiteral("type")).toString() == QStringLiteral("display_state");
    QStringList states;
    try {
      for (const QJsonValue& value : readModel().queryArray(QStringLiteral("display_states"))) {
        states << value.toObject().value(QStringLiteral("name")).toString();
      }
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Drawing display states not listed: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
    if (byState || !states.isEmpty()) {
      const QString chosenState = byState ? subject.value(QStringLiteral("name")).toString() : QString();
      QList<QPair<QString, QString>> stateChoices{{QString(), tr("None")}};
      for (const QString& name : std::as_const(states)) {
        stateChoices.append({name, name});
      }
      const bool stateGone = byState && !states.contains(chosenState);
      if (stateGone) {
        stateChoices.append({chosenState, tr("%1 (deleted)").arg(chosenState)});
      }
      QComboBox* stateBox = comboOf(stateChoices, chosenState);
      if (stateGone) {
        stateBox->setItemIcon(stateBox->count() - 1, noticeIcon(NoticeLevel::Warning));
      }
      stateBox->setToolTip(stateGone ? tr("Its Display State was deleted: choose another or None")
                                     : tr("Draws the bodies a Display State shows, without applying it"));
      connect(stateBox, &QComboBox::currentIndexChanged, this, [this, id, stateBox, chosenState] {
        const QString chosen = stateBox->currentData().toString();
        if (chosen == chosenState) {
          return;
        }
        qDebug().noquote() << QStringLiteral("Drawing view %1 display state: %2")
                                  .arg(id)
                                  .arg(chosen.isEmpty() ? QStringLiteral("none") : chosen);
        editView(id, QStringLiteral("subject"),
                 chosen.isEmpty() ? QStringLiteral(R"({"type": "design"})")
                                  : compact(QJsonObject{{QStringLiteral("type"), QStringLiteral("display_state")},
                                                        {QStringLiteral("name"), chosen}}));
      });
      addFittedRow(tr("Display State"), named(stateBox, "drawingViewDisplayState"));
      if (byState && !stateGone) {
        auto* note = new QLabel(tr("It draws the bodies the Display State %1 shows. A change in Shows leaves the "
                                   "state.")
                                    .arg(chosenState));
        note->setWordWrap(true);
        setRoleStyleSheet(note, ColorRole::TextSecondary);
        m_form->addRow(named(note, "drawingViewDisplayStateNote"));
      }
      if (byState) {
        qDebug().noquote() << QStringLiteral("Drawing view %1 panel display state: %2%3")
                                  .arg(id)
                                  .arg(chosenState, stateGone ? QStringLiteral(" (deleted)") : QString());
      }
    }
    // What it shows (mitcad#1293): the occurrences and bodies it keeps,
    // checked in a list of the component's; each change one undo step.
    // Update from Model takes what the 3D view shows now. Both span the
    // panel (mitcad#1692): the names have its whole width, and the button
    // its whole text. The list folds under its heading (mitcad#2498).
    addShows(id, json.value(QStringLiteral("subject")).toObject(), json);
    auto* update = new QPushButton(tr("Update from Model"));
    update->setToolTip(tr("Shows the occurrences and bodies the 3D view shows now"));
    connect(update, &QPushButton::clicked, this, [edit, id] {
      qDebug().noquote() << QStringLiteral("Drawing view %1 updated from the model").arg(id);
      edit(QStringLiteral("subject"), QStringLiteral(R"({"type": "design"})"));
    });
    m_form->addRow(named(update, "drawingViewUpdate"));
    // Warn When View Is Out of Date (mitcad#3649): a whole design's or
    // component's view; off, nothing marks it, the query still says it.
    // A view of a file written before views kept their scope is checked
    // once Shows is reviewed or Update from Model is used. The check box
    // carries its label and spans the panel: in the label column the long
    // label left the fields beside it too narrow to type in (Scale's text
    // under its arrow).
    const QJsonValue scope = json.value(QStringLiteral("scope"));
    if (scope.toString() == QStringLiteral("component")) {
      auto* warn = new QCheckBox(tr("Warn When View Is Out of Date"));
      warn->setChecked(json.value(QStringLiteral("warn_out_of_date")).toBool(true));
      warn->setToolTip(tr("Marks the view when the model has placements it does not show"));
      connect(warn, &QCheckBox::toggled, this, [edit](bool on) {
        edit(QStringLiteral("warn_out_of_date"), on ? QStringLiteral("true") : QStringLiteral("false"));
      });
      m_form->addRow(named(warn, "drawingViewWarnOutOfDate"));
    } else if (json.contains(QStringLiteral("scope")) && scope.isNull()) {
      auto* unchecked = new QLabel(tr("New placements are not checked yet: review Shows or use Update from Model."));
      unchecked->setWordWrap(true);
      setRoleStyleSheet(unchecked, ColorRole::TextSecondary);
      m_form->addRow(named(unchecked, "drawingViewScopeUnchecked"));
    }
    // Its explode view (mitcad#2113): the parts at their explode places
    // with thin phantom trail lines; one undo step.
    const QString explode = json.value(QStringLiteral("explode")).toString();
    QComboBox* exploded = comboOf(explodeChoices(), explode);
    exploded->setToolTip(tr("Shows the parts at an explode view's places, with trail lines"));
    connect(exploded, &QComboBox::currentIndexChanged, this, [edit, exploded, explode] {
      const QString chosen = exploded->currentData().toString();
      if (chosen != explode) {
        qDebug().noquote() << QStringLiteral("Drawing view exploded: %1")
                                  .arg(chosen.isEmpty() ? QStringLiteral("assembled") : chosen);
        edit(QStringLiteral("explode"), chosen);
      }
    });
    addFittedRow(tr("Exploded View"), named(exploded, "drawingViewExplode"));
    // One step of it alone (mitcad#7285), as the instructions number them;
    // a step no longer there keeps its place in the list until another is
    // chosen.
    const bool stepGone = !json.value(QStringLiteral("explode_step_id")).isNull() &&
                          !json.value(QStringLiteral("explode_step_id")).isUndefined() &&
                          json.value(QStringLiteral("explode_step")).isNull();
    const QString step = stepGone ? QStringLiteral("gone")
                                  : QString::number(json.value(QStringLiteral("explode_step")).toInt());
    QList<QPair<QString, QString>> steps = stepChoices(explode);
    if (stepGone) {
      steps.append({step, tr("Removed Step")});
    }
    QComboBox* stepBox = comboOf(steps, step);
    stepBox->setEnabled(!explode.isEmpty());
    stepBox->setToolTip(explode.isEmpty() ? explodeStepWaitsTip() : explodeStepTip());
    connect(stepBox, &QComboBox::currentIndexChanged, this, [edit, stepBox, step] {
      const QString chosen = stepBox->currentData().toString();
      if (chosen != step) {
        qDebug().noquote() << QStringLiteral("Drawing view step: %1")
                                  .arg(chosen == QStringLiteral("0") ? QStringLiteral("all") : chosen);
        edit(QStringLiteral("explode_step"), chosen);
      }
    });
    addFittedRow(tr("Step"), named(stepBox, "drawingViewExplodeStep"));
  }
  if (type == QStringLiteral("projected")) {
    QComboBox* side = comboOf(sideChoices(), json.value(QStringLiteral("side")).toString());
    connect(side, &QComboBox::currentIndexChanged, this,
            [edit, side] { edit(QStringLiteral("side"), side->currentData().toString()); });
    m_form->addRow(tr("Side"), named(side, "drawingViewSide"));
  }
  // An auxiliary view's letter too (mitcad#5184).
  if (type == QStringLiteral("section") || type == QStringLiteral("detail") || type == QStringLiteral("auxiliary")) {
    auto* letter = new QLineEdit(json.value(QStringLiteral("letter")).toString());
    connect(letter, &QLineEdit::editingFinished, this, [edit, letter, json] {
      if (letter->text().trimmed() != json.value(QStringLiteral("letter")).toString()) {
        edit(QStringLiteral("letter"), letter->text().trimmed());
      }
    });
    m_form->addRow(tr("Letter"), named(letter, "drawingViewLetter"));
  }
  if (type == QStringLiteral("section")) {
    // A section view or a cross-section (mitcad#3892), changed in place;
    // a cross-section removed beside its parent or revolved onto its line
    // (one with its line on a parent view). One undo step each.
    const QString sectionType = json.value(QStringLiteral("section_type")).toString(QStringLiteral("view"));
    QComboBox* typeBox = comboOf({{QStringLiteral("view"), tr("Section View")},
                                  {QStringLiteral("cross_section"), tr("Cross-Section")}},
                                 sectionType);
    typeBox->setToolTip(tr("A section view also shows what lies behind the plane; a cross-section only the cut faces"));
    connect(typeBox, &QComboBox::currentIndexChanged, this, [edit, typeBox, sectionType] {
      const QString chosen = typeBox->currentData().toString();
      if (chosen != sectionType) {
        edit(QStringLiteral("section_type"), chosen);
      }
    });
    m_form->addRow(tr("Section Type"), named(typeBox, "drawingViewSectionType"));
    const QString placement = json.value(QStringLiteral("placement")).toString(QStringLiteral("removed"));
    // Revolved only for a section along a straight line (mitcad#4032).
    QComboBox* placementBox =
        comboOf(placementChoices({{QStringLiteral("removed"), tr("Removed")}, {QStringLiteral("revolved"), tr("Revolved")}},
                                 straightCut(json.value(QStringLiteral("cut")).toString())),
                placement);
    // Onto its line only on its parent's own sheet (mitcad#6961).
    const bool apart = json.value(QStringLiteral("parent_sheet")).isDouble();
    placementBox->setEnabled(json.value(QStringLiteral("parent")).isDouble() && !apart);
    placementBox->setToolTip(apart ? tr("Revolved only on the sheet of the view it is cut in: move it there first")
                                   : tr("Beside the view, or turned onto its line on the view"));
    connect(placementBox, &QComboBox::currentIndexChanged, this, [edit, placementBox, placement] {
      const QString chosen = placementBox->currentData().toString();
      if (chosen != placement) {
        edit(QStringLiteral("placement"), chosen);
      }
    });
    m_form->addRow(tr("Placement"), named(placementBox, "drawingViewPlacement"));
    // A switch with its own label (mitcad#5885), as Only Along the Line.
    auto* hatch = new QCheckBox(tr("Hatching"));
    hatch->setChecked(json.value(QStringLiteral("hatch")).toBool(true));
    connect(hatch, &QCheckBox::toggled, this,
            [edit](bool on) { edit(QStringLiteral("hatch"), on ? QStringLiteral("true") : QStringLiteral("false")); });
    m_form->addRow(named(hatch, "drawingViewHatch"));
    // Limited to its line, or of the whole plane (mitcad#2479); a section
    // without a line on a parent view has only the whole plane.
    auto* bounded = new QCheckBox(tr("Only Along the Line"));
    bounded->setChecked(json.value(QStringLiteral("bounded")).toBool(false));
    bounded->setEnabled(json.value(QStringLiteral("span")).isArray());
    bounded->setToolTip(tr("Cut only along the section line, not across the whole view"));
    connect(bounded, &QCheckBox::toggled, this,
            [edit](bool on) { edit(QStringLiteral("bounded"), on ? QStringLiteral("true") : QStringLiteral("false")); });
    m_form->addRow(named(bounded, "drawingViewBounded"));
    // How far behind the cut it shows (mitcad#6983), also set by dragging
    // its depth line on the parent; empty: everything behind it.
    const bool crossSection = sectionType == QStringLiteral("cross_section");
    const QJsonValue depthNow = json.value(QStringLiteral("depth"));
    const QString shownDepth = depthNow.isDouble() ? QString::number(depthNow.toDouble(), 'g', 6) : QString();
    auto* depth = new QLineEdit(shownDepth);
    depth->setPlaceholderText(tr("No limit"));
    depth->setEnabled(!crossSection);
    depth->setToolTip(sectionDepthTip(crossSection));
    connect(depth, &QLineEdit::editingFinished, this, [this, edit, depth, shownDepth] {
      const QString text = depth->text().trimmed();
      if (text == shownDepth) {
        return;
      }
      QString number;
      if (!text.isEmpty()) {
        const std::optional<double> value = parsePlainNumber(text, &number);
        if (!value || !(*value > 0.0)) {
          setStatus(tr("A section's depth is a length in millimeters more than 0, not %1.").arg(text), true);
          depth->setText(shownDepth);
          return;
        }
      }
      edit(QStringLiteral("depth"), number);
    });
    m_form->addRow(tr("Section Depth (mm)"), named(depth, "drawingViewDepth"));
    auto* flip = new QPushButton(tr("Look the Other Way"));
    connect(flip, &QPushButton::clicked, this, [edit] { edit(QStringLiteral("flip"), QStringLiteral("true")); });
    m_form->addRow(QString(), named(flip, "drawingViewFlip"));
  }
  // An auxiliary view seen from the other side of its edge (mitcad#5184).
  if (type == QStringLiteral("auxiliary")) {
    auto* flip = new QPushButton(tr("Look the Other Way"));
    connect(flip, &QPushButton::clicked, this, [edit] { edit(QStringLiteral("flip"), QStringLiteral("true")); });
    m_form->addRow(QString(), named(flip, "drawingViewAuxiliaryFlip"));
  }
  if (type == QStringLiteral("detail")) {
    // As the app's number fields take them: a point or a comma, shown
    // with a point (framework/Numbers.hpp); leaving the field unchanged
    // sends nothing.
    const double r = json.value(QStringLiteral("circle")).toObject().value(QStringLiteral("radius")).toDouble();
    const QString shown = QString::number(r, 'g', 6);
    auto* radius = new QLineEdit(shown);
    radius->setToolTip(tr("The circle's radius on the sheet, mm"));
    connect(radius, &QLineEdit::editingFinished, this, [this, edit, radius, shown] {
      const QString text = radius->text().trimmed();
      if (text == shown) {
        return;
      }
      QString number;
      const std::optional<double> value = parsePlainNumber(text, &number);
      if (!value || !(*value > 0.0)) {
        setStatus(tr("A detail's radius is a size in millimeters, not %1.").arg(text), true);
        radius->setText(shown);
        return;
      }
      edit(QStringLiteral("radius"), number);
    });
    m_form->addRow(tr("Radius (mm)"), named(radius, "drawingViewRadius"));
    // The circle's centre on the sheet; also moved by dragging the circle
    // while the detail is selected.
    const QJsonArray center = json.value(QStringLiteral("circle")).toObject().value(QStringLiteral("center")).toArray();
    for (int axis = 0; axis < 2; ++axis) {
      const QString shownAt = QString::number(center.at(axis).toDouble(), 'g', 6);
      auto* field = new QLineEdit(shownAt);
      field->setToolTip(tr("The circle's center on the sheet, mm from its lower left corner"));
      const double other = center.at(1 - axis).toDouble();
      connect(field, &QLineEdit::editingFinished, this, [this, edit, field, shownAt, axis, other] {
        const QString text = field->text().trimmed();
        if (text == shownAt) {
          return;
        }
        QString number;
        const std::optional<double> value = parsePlainNumber(text, &number);
        if (!value) {
          setStatus(tr("A detail's center is a place in millimeters, not %1.").arg(text), true);
          field->setText(shownAt);
          return;
        }
        const QString otherText = QString::number(other, 'g', 17);
        edit(QStringLiteral("center"), axis == 0 ? number + QLatin1Char(' ') + otherText
                                                 : otherText + QLatin1Char(' ') + number);
      });
      m_form->addRow(axis == 0 ? tr("Center X (mm)") : tr("Center Y (mm)"),
                     named(field, axis == 0 ? "drawingViewCenterX" : "drawingViewCenterY"));
    }
  }
  // The scale: a base view's fits the sheet when asked (its own scale
  // then; one without any draws at 1:1 and says so); another's follows its
  // parent's (twice it for a detail) unless it has its own.
  // Any ratio can be typed (mitcad#1169); the field then shows the model's
  // scale as drawings write it, 1:X or X:1 (ISO 5455): 2:3 as 1:1.5.
  // Or it follows the sheet's (mitcad#6965), offered to every view but the
  // one whose scale that is.
  const bool base = type == QStringLiteral("base");
  const QString scale = json.value(QStringLiteral("sheet_scale")).toBool() ? QStringLiteral("sheet")
                        : json.value(QStringLiteral("own_scale")).toBool() || base
                            ? json.value(QStringLiteral("scale_text")).toString()
                            : QStringLiteral("auto");
  QComboBox* scales =
      comboOf(scaleChoices(base, imperialSheet(), json.value(QStringLiteral("sheet_scale_text")).toString()), scale);
  const QString automatic = json.value(QStringLiteral("automatic_scale")).toString();
  if (!base) {
    scales->setItemText(0, type == QStringLiteral("detail") ? tr("Twice Its Parent's (%1)").arg(automatic)
                                                            : tr("Its Parent's (%1)").arg(automatic));
  }
  watchScale(scales, [edit](const QString& chosen) { edit(QStringLiteral("scale"), chosen); });
  m_form->addRow(tr("Scale"), named(scales, "drawingViewScale"));
  qDebug().noquote() << QStringLiteral("Drawing view %1 scale: %2 (%3)")
                            .arg(id)
                            .arg(scales->currentText())
                            .arg(json.value(QStringLiteral("scale")).toDouble(), 0, 'f', 3);
  // Turned on the sheet (mitcad#729), the views from it and its
  // annotations with it; a detail turns with its parent.
  if (type != QStringLiteral("detail")) {
    const QString shownTurn = QString::number(json.value(QStringLiteral("rotation")).toDouble(), 'g', 6);
    auto* rotation = new QLineEdit(shownTurn);
    rotation->setToolTip(tr("How far the view is turned on the sheet, degrees counter-clockwise"));
    connect(rotation, &QLineEdit::editingFinished, this, [this, edit, rotation, shownTurn] {
      const QString text = rotation->text().trimmed();
      if (text == shownTurn) {
        return;
      }
      QString number;
      if (!parsePlainNumber(text, &number)) {
        setStatus(tr("A rotation is a number of degrees, not %1.").arg(text), true);
        rotation->setText(shownTurn);
        return;
      }
      edit(QStringLiteral("rotation"), number);
    });
    m_form->addRow(tr("Rotation (°)"), named(rotation, "drawingViewRotation"));
  }
  // A detail of a model space view (mitcad#6960) shows the drafting: no
  // edges, shading or annotations of a 3D model to choose.
  const bool ofDrafting = showsModelSpace(json);
  for (const auto& [field, label] : {std::pair{"hidden_lines", QT_TR_NOOP("Hidden Edges")},
                                     std::pair{"tangent_edges", QT_TR_NOOP("Tangent Edges")},
                                     std::pair{"shaded", QT_TR_NOOP("Shaded")},
                                     std::pair{"edges", QT_TR_NOOP("Edges")}}) {
    const QString name = QString::fromLatin1(field);
    if (ofDrafting) {
      continue;
    }
    // Edges applies where the view is shaded (mitcad#4621): offered only
    // there, the panel of an unshaded view as before.
    const bool edges = name == QStringLiteral("edges");
    if (edges && !viewStyle.value(QStringLiteral("shaded")).toBool()) {
      continue;
    }
    // A switch carries its own label (UI conventions, "A field row";
    // mitcad#5347).
    auto* check = new QCheckBox(tr(label));
    check->setObjectName(QStringLiteral("drawingViewStyle_") + name);
    // Edges is on unless the style says otherwise.
    check->setChecked(viewStyle.value(name).toBool(edges));
    if (edges) {
      check->setToolTip(edgesTip());
    }
    // A section draws no hidden edges whatever its style (mitcad#2447):
    // the switch is off and says why. An isometric view's is its own
    // (mitcad#4116).
    const QString noHidden = noHiddenLinesReason(json);
    if (name == QStringLiteral("hidden_lines") && !noHidden.isEmpty()) {
      check->setChecked(false);
      check->setEnabled(false);
      check->setToolTip(noHidden);
    }
    connect(check, &QCheckBox::toggled, this,
            [edit, name](bool on) { edit(name, on ? QStringLiteral("true") : QStringLiteral("false")); });
    m_form->addRow(check);
  }
  // Thread Symbols (mitcad#4690), beside Shaded: the view's own
  // choice, off from the start in an isometric or shaded view. Only a
  // view that sees a thread has the row (a Flat Pattern's blank and a
  // cross-section draw none), so a design without threads keeps its
  // panel as it was.
  if (!flat && json.value(QStringLiteral("threaded")).toBool()) {
    auto* symbols = new QCheckBox(tr("Thread Symbols"));
    symbols->setChecked(json.value(QStringLiteral("thread_symbols")).toBool(true));
    symbols->setToolTip(tr("Draws the view's threads by the drawing convention; off, as their edges show them"));
    connect(symbols, &QCheckBox::toggled, this, [edit](bool on) {
      edit(QStringLiteral("thread_symbols"), on ? QStringLiteral("true") : QStringLiteral("false"));
    });
    m_form->addRow(named(symbols, "drawingViewThreadSymbols"));
  }
  auto* label = new QLineEdit(json.value(QStringLiteral("label")).toString());
  connect(label, &QLineEdit::editingFinished, this, [edit, label, json] {
    if (label->text() != json.value(QStringLiteral("label")).toString()) {
      edit(QStringLiteral("label"), label->text());
    }
  });
  m_form->addRow(tr("Label"), named(label, "drawingViewLabel"));
  // Show Zone in Label (mitcad#6959): the sheet and the zone of a detail's
  // circle or a section's line after the label.
  if (type == QStringLiteral("section") || type == QStringLiteral("detail")) {
    auto* zone = new QCheckBox(tr("Show Zone in Label"));
    zone->setChecked(json.value(QStringLiteral("show_zone")).toBool());
    zone->setToolTip(showZoneTip());
    connect(zone, &QCheckBox::toggled, this, [edit](bool on) {
      edit(QStringLiteral("show_zone"), on ? QStringLiteral("true") : QStringLiteral("false"));
    });
    m_form->addRow(named(zone, "drawingViewShowZone"));
  }
  // What the model works out for the view: centre marks and centrelines
  // on its round edges and faces, the sketch dimensions it sees square on.
  for (const auto& [flag, caption, object] :
       {std::tuple{"center_marks", QT_TR_NOOP("Center Marks"), "drawingViewCenterMarks"},
        std::tuple{"retrieved_dimensions", QT_TR_NOOP("Sketch Dimensions"), "drawingViewRetrievedDimensions"},
        std::tuple{"model_annotations", QT_TR_NOOP("Model Annotations"), "drawingViewModelAnnotations"}}) {
    const QString flagName = QString::fromLatin1(flag);
    // A Flat Pattern's blank retrieves nothing of the model's
    // (mitcad#2280).
    if (ofDrafting || (flat && flagName != QStringLiteral("center_marks"))) {
      continue;
    }
    auto* flagBox = new QCheckBox(tr(caption));
    flagBox->setChecked(json.value(flagName).toBool());
    connect(flagBox, &QCheckBox::toggled, this,
            [edit, flagName](bool on) { edit(flagName, on ? QStringLiteral("true") : QStringLiteral("false")); });
    m_form->addRow(named(flagBox, object));
  }
  // The lines and the automatic centre marks it leaves out (mitcad#5933):
  // how many, and a way back, since what is not drawn cannot be clicked.
  const int linesHidden = json.value(QStringLiteral("lines_hidden")).toInt();
  if (linesHidden > 0) {
    auto* showLines = new QPushButton(tr("Show All Lines (%1)").arg(linesHidden));
    showLines->setToolTip(tr("Draws again the lines of the %n edges or bodies this view leaves out", nullptr,
                             linesHidden));
    connect(showLines, &QPushButton::clicked, this, [this, id] {
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("show_drawing_lines")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("view"), id}};
      afterEvent([this, command] { run(command); });
    });
    m_form->addRow(QString(), named(showLines, "drawingViewShowAllLines"));
  }
  // The edges among them by name, each to bring back on its own
  // (mitcad#6952).
  const auto edgesHidden = static_cast<int>(hiddenEdges(json).size());
  if (edgesHidden > 0) {
    auto* showEdge = new QPushButton(edgesHidden > 1 ? tr("Show Edges (%n)…", nullptr, edgesHidden)
                                                     : tr("Show Edge (%n)…", nullptr, edgesHidden));
    showEdge->setToolTip(tr("Lists the edges hidden one by one in this view, to draw one of them again"));
    connect(showEdge, &QPushButton::clicked, this, [this, id, showEdge] { openHiddenEdges(id, showEdge); });
    m_form->addRow(QString(), named(showEdge, "drawingViewShowEdge"));
  }
  const auto marksHidden = static_cast<int>(json.value(QStringLiteral("hidden_marks")).toArray().size());
  if (marksHidden > 0) {
    auto* showMarks = new QPushButton(tr("Show All Center Marks (%1)").arg(marksHidden));
    showMarks->setToolTip(tr("Draws again the automatic center marks and centerlines hidden one by one in this view"));
    connect(showMarks, &QPushButton::clicked, this, [this, id] {
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("show_drawing_center_marks")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("view"), id}};
      afterEvent([this, command] { run(command); });
    });
    m_form->addRow(QString(), named(showMarks, "drawingViewShowAllCenterMarks"));
  }
  // The model's annotations it draws (mitcad#1406), kept as the drawing's
  // own to move or edit them; the model stays as it is.
  int drawnItems = 0;
  const QJsonArray shownItems = m_answer.value(QStringLiteral("sheets"))
                                    .toArray()
                                    .at(m_sheet)
                                    .toObject()
                                    .value(QStringLiteral("model_items"))
                                    .toArray();
  for (const QJsonValue& item : shownItems) {
    if (item.toObject().value(QStringLiteral("view")).toInt() == id) {
      ++drawnItems;
    }
  }
  if (drawnItems > 0) {
    auto* keep = new QPushButton(tr("Keep Model Annotations (%1)").arg(drawnItems));
    keep->setToolTip(tr("Makes them the drawing's own, to move or edit them; the model stays as it is"));
    connect(keep, &QPushButton::clicked, this, [this, id] {
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("keep_drawing_model_items")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("view"), id}};
      afterEvent([this, command] { run(command); });
    });
    m_form->addRow(QString(), named(keep, "drawingViewKeepModelItems"));
  }
  // An auxiliary view on its projection line (mitcad#5184).
  if (type == QStringLiteral("projected") || type == QStringLiteral("section") ||
      type == QStringLiteral("auxiliary")) {
    auto* aligned = new QCheckBox(tr("In Line with Its Parent"));
    aligned->setChecked(!json.value(QStringLiteral("aligned")).isNull());
    connect(aligned, &QCheckBox::toggled, this,
            [edit](bool on) { edit(QStringLiteral("aligned"), on ? QStringLiteral("true") : QStringLiteral("false")); });
    m_form->addRow(named(aligned, "drawingViewAligned"));
  }
  // Inherit Break (mitcad#4712): a projected view in line with its parent
  // takes the parent's breaks across the axis both share.
  if (json.value(QStringLiteral("can_inherit_breaks")).toBool()) {
    auto* inherit = new QCheckBox(tr("Inherit Break"));
    inherit->setChecked(json.value(QStringLiteral("inherit_breaks")).toBool());
    inherit->setToolTip(tr("Takes its parent's breaks across the axis both views share, so that they stay in line"));
    connect(inherit, &QCheckBox::toggled, this, [edit](bool on) {
      edit(QStringLiteral("inherit_breaks"), on ? QStringLiteral("true") : QStringLiteral("false"));
    });
    m_form->addRow(named(inherit, "drawingViewInheritBreak"));
  }
  // Its own breaks' sides as numbers (mitcad#4712): model millimeters
  // along the break's direction from the view's origin, which a view in
  // line with it shares.
  const QJsonArray ownBreaks = json.value(QStringLiteral("breaks")).toArray();
  for (qsizetype k = 0; k < ownBreaks.size(); ++k) {
    const QJsonObject band = ownBreaks.at(k).toObject();
    const int index = static_cast<int>(k);
    for (const bool start : {true, false}) {
      const QString key = start ? QStringLiteral("from") : QStringLiteral("to");
      const QString shownSide = QString::number(band.value(key).toDouble(), 'g', 6);
      auto* side = new QLineEdit(shownSide);
      side->setToolTip(start ? tr("Where the band taken out starts, model millimeters from the view's origin")
                             : tr("Where the band taken out ends, model millimeters from the view's origin"));
      connect(side, &QLineEdit::editingFinished, this, [this, id, index, key, side, shownSide] {
        const QString text = side->text().trimmed();
        if (text == shownSide) {
          return;
        }
        const std::optional<double> value = parsePlainNumber(text);
        if (!value) {
          setStatus(tr("A break's side is a place in millimeters, not %1.").arg(text), true);
          side->setText(shownSide);
          return;
        }
        const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                                  {QStringLiteral("drawing"), m_drawing},
                                  {QStringLiteral("view"), id},
                                  {QStringLiteral("edit_break"),
                                   QJsonObject{{QStringLiteral("index"), index}, {key, *value}}}};
        afterEvent([this, command] { run(command); });
      });
      const QString breakLabel = ownBreaks.size() == 1
                                     ? (start ? tr("Break Start (mm)") : tr("Break End (mm)"))
                                     : (start ? tr("Break %1 Start (mm)").arg(index + 1)
                                              : tr("Break %1 End (mm)").arg(index + 1));
      m_form->addRow(breakLabel, named(side, start ? "drawingViewBreakStart" : "drawingViewBreakEnd"));
    }
  }
  if (!json.value(QStringLiteral("breaks")).toArray().isEmpty()) {
    auto* unbreak = new QPushButton(tr("Remove Breaks"));
    connect(unbreak, &QPushButton::clicked, this, [this, id] {
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("view"), id},
                                {QStringLiteral("breaks"), QJsonArray()}};
      afterEvent([this, command] { run(command); });
    });
    m_form->addRow(QString(), named(unbreak, "drawingViewRemoveBreaks"));
  }
  // Its local sections (mitcad#3519): each one's depth, and all of them
  // taken out.
  const QJsonArray locals = json.value(QStringLiteral("local_sections")).toArray();
  for (qsizetype k = 0; k < locals.size(); ++k) {
    const QString shownDepth =
        QString::number(locals.at(k).toObject().value(QStringLiteral("depth")).toDouble(), 'g', 6);
    auto* depth = new QLineEdit(shownDepth);
    depth->setToolTip(tr("How deep the local section cuts from the front of the view, in millimeters"));
    const int index = static_cast<int>(k);
    connect(depth, &QLineEdit::editingFinished, this, [this, id, index, depth, shownDepth] {
      const QString text = depth->text().trimmed();
      if (text == shownDepth) {
        return;
      }
      const std::optional<double> value = parsePlainNumber(text);
      if (!value) {
        setStatus(tr("A depth is a number of millimeters, not %1.").arg(text), true);
        depth->setText(shownDepth);
        return;
      }
      const QJsonObject command{
          {QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
          {QStringLiteral("drawing"), m_drawing},
          {QStringLiteral("view"), id},
          {QStringLiteral("local_section_depth"),
           QJsonObject{{QStringLiteral("index"), index}, {QStringLiteral("depth"), *value}}}};
      afterEvent([this, command] { run(command); });
    });
    const QString depthLabel =
        locals.size() == 1 ? tr("Local Section Depth (mm)") : tr("Local Section %1 Depth (mm)").arg(index + 1);
    // Where its depth comes from (mitcad#3854): the value above, or an edge,
    // an axis or a hole's center picked on a view across it; the value
    // waits while a pick sets the depth.
    const bool picked = locals.at(k).toObject().value(QStringLiteral("depth_from")).isObject();
    depth->setEnabled(!picked);
    m_form->addRow(depthLabel, named(depth, "drawingViewLocalSectionDepth"));
    auto* from = new QComboBox;
    from->addItem(tr("Depth Value"), QStringLiteral("value"));
    from->addItem(tr("Picked on a View"), QStringLiteral("picked"));
    from->setCurrentIndex(picked ? 1 : 0);
    from->setToolTip(tr("The depth value, or the depth to an edge, axis or hole center picked on a view across it"));
    connect(from, &QComboBox::currentIndexChanged, this, [this, id, index, from] {
      if (from->currentData().toString() == QStringLiteral("picked")) {
        afterEvent([this, id, index] { startLocalEdit(id, index, true); });
        return;
      }
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("view"), id},
                                {QStringLiteral("edit_local_section"),
                                 QJsonObject{{QStringLiteral("index"), index},
                                             {QStringLiteral("depth_from"), QJsonValue::Null}}}};
      afterEvent([this, command] { run(command); });
    });
    const QString fromLabel =
        locals.size() == 1 ? tr("Local Section Depth From") : tr("Local Section %1 Depth From").arg(index + 1);
    m_form->addRow(fromLabel, named(from, "drawingViewLocalSectionDepthFrom"));
    if (picked) {
      auto* again = new QPushButton(tr("Pick Depth Again"));
      again->setToolTip(tr("Click another edge, axis or hole center on a view across this one"));
      connect(again, &QPushButton::clicked, this,
              [this, id, index] { afterEvent([this, id, index] { startLocalEdit(id, index, true); }); });
      m_form->addRow(QString(), named(again, "drawingViewLocalSectionPickDepth"));
    }
    // Its boundary drawn again, its depth kept.
    auto* redraw = new QPushButton(tr("Draw Boundary Again"));
    redraw->setToolTip(tr("Draw the local section's boundary anew on this view, keeping its depth"));
    connect(redraw, &QPushButton::clicked, this,
            [this, id, index] { afterEvent([this, id, index] { startLocalEdit(id, index, false); }); });
    m_form->addRow(QString(), named(redraw, "drawingViewLocalSectionRedraw"));
  }
  if (!locals.isEmpty()) {
    auto* uncut = new QPushButton(locals.size() == 1 ? tr("Remove Local Section") : tr("Remove Local Sections"));
    connect(uncut, &QPushButton::clicked, this, [this, id] {
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("view"), id},
                                {QStringLiteral("local_sections"), QJsonArray()}};
      afterEvent([this, command] { run(command); });
    });
    m_form->addRow(QString(), named(uncut, "drawingViewRemoveLocalSections"));
  }
  // A model space viewport's layers with its own VP Freeze (mitcad#4743).
  if (json.value(QStringLiteral("subject")).toObject().value(QStringLiteral("type")).toString() ==
      QStringLiteral("model_space")) {
    addDraftLayersSection(id);
  }
  auto* remove = new QPushButton(tr("Delete View"));
  connect(remove, &QPushButton::clicked, this,
          [this, id] { afterEvent([this, id] { deleteView(id); }); });
  m_form->addRow(QString(), named(remove, "drawingViewDelete"));
}

QList<QPair<QString, QString>> DrawingWorkspace::subjects() const {
  const QString component = m_answer.value(QStringLiteral("component")).toString();
  const bool root = component.isEmpty() || component == QStringLiteral("C0");
  // The root's drawings show the design: by the design's name.
  const QString title = m_title ? m_title() : QString();
  const QString name = root && !title.isEmpty() ? title : m_answer.value(QStringLiteral("component_name")).toString();
  QJsonObject components;
  QJsonArray bodies;
  // The sheet-metal bodies, whose Flat Patterns are listed too
  // (mitcad#2280).
  QJsonArray sheets;
  try {
    components = readModel().queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
    bodies = readModel().queryArray(QStringLiteral("bodies"));
    sheets = readModel().queryArray(QStringLiteral("sheet_bodies"));
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing subjects not listed: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
  QList<QPair<QString, QString>> choices = subjectChoices(component, name, components, bodies, sheets);
  // The selection's bodies the drawing was made from (mitcad#2399), after
  // the whole component.
  if (m_selectionDrawing == m_drawing && m_selectionChoice.first.startsWith(QStringLiteral("selection:"))) {
    choices.insert(1, m_selectionChoice);
  }
  return choices;
}

QList<QPair<QString, QString>> DrawingWorkspace::flatSubjects() const {
  QJsonObject components;
  QJsonArray bodies;
  QJsonArray sheets;
  try {
    sheets = readModel().queryArray(QStringLiteral("sheet_bodies"));
    // No sheet-metal body: no need for the bodies and their occurrences.
    if (!sheets.isEmpty()) {
      bodies = readModel().queryArray(QStringLiteral("bodies"));
      components = readModel().queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing Flat Patterns not listed: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
  return flatPatternChoices(component(), components, bodies, sheets);
}

QList<QPair<QString, QString>> DrawingWorkspace::explodeChoices() const {
  QString component = m_answer.value(QStringLiteral("component")).toString();
  if (component.isEmpty()) {
    component = QStringLiteral("C0");
  }
  QList<QPair<QString, QString>> choices{{QString(), tr("Assembled")}};
  try {
    for (const QJsonValue& value : readModel().queryArray(QStringLiteral("explode_views"))) {
      const QJsonObject view = value.toObject();
      if (view.value(QStringLiteral("component")).toString() == component) {
        const QString name = view.value(QStringLiteral("name")).toString();
        choices.append({name, name});
      }
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Explode views not listed: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
  return choices;
}

QList<QPair<QString, QString>> DrawingWorkspace::stepChoices(const QString& explode) const {
  QJsonArray views;
  if (!explode.isEmpty()) {
    try {
      views = readModel().queryArray(QStringLiteral("explode_views"));
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Explode steps not listed: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  return explodeStepChoices(views, explode);
}

QJsonArray DrawingWorkspace::namedViews() const {
  try {
    return readModel().queryArray(QStringLiteral("named_views"));
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Named views not listed: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {};
}

QJsonObject DrawingWorkspace::namedViewDirection(const QString& name) {
  const QJsonArray views = namedViews();
  const bool listed = std::any_of(views.cbegin(), views.cend(), [&name](const QJsonValue& v) {
    return v.toObject().value(QStringLiteral("name")).toString() == name;
  });
  const QJsonObject camera = namedViewCamera(views, name);
  if (!listed) {
    setStatus(tr("The named view is no longer in the design."), true);
  } else if (camera.isEmpty()) {
    setStatus(tr("The named view has no direction to take."), true);
  }
  qDebug().noquote() << QStringLiteral("Drawing named view %1: %2")
                            .arg(name, camera.isEmpty() ? QStringLiteral("none")
                                                        : QString::fromUtf8(QJsonDocument(camera).toJson(
                                                              QJsonDocument::Compact)));
  return camera;
}

void DrawingWorkspace::addShows(int view, const QJsonObject& subject, const QJsonObject& viewJson) {
  const QString component = m_answer.value(QStringLiteral("component")).toString();
  // Hidden and tangent edges per body (mitcad#5158): the view's choices and
  // its own switches, which a row without a choice follows (a view that
  // draws no hidden edges whatever its style draws none of a body either).
  const QJsonArray edgeChoices = viewJson.value(QStringLiteral("body_edges")).toArray();
  const QJsonObject viewStyle = viewJson.value(QStringLiteral("style")).toObject();
  const bool viewHidden = viewStyle.value(QStringLiteral("hidden_lines")).toBool() &&
                          viewJson.value(QStringLiteral("no_hidden_lines")).isNull();
  const bool viewTangent = viewStyle.value(QStringLiteral("tangent_edges")).toBool();
  QJsonObject components;
  QJsonArray bodies;
  try {
    components = readModel().queryObject({{QStringLiteral("query"), QStringLiteral("components")}});
    bodies = readModel().queryArray(QStringLiteral("bodies"));
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing subjects not listed: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
  // A view of a Display State (mitcad#5547): its rows checked as the state
  // shows them, worked out by the model without applying it (a state that
  // is gone: as the 3D view shows them, as the view draws them then).
  std::optional<QSet<QString>> byState;
  if (subject.value(QStringLiteral("type")).toString() == QStringLiteral("display_state")) {
    try {
      byState = displayStateRows(
          component,
          readModel()
              .query(QJsonObject{{QStringLiteral("query"), QStringLiteral("instances")},
                                 {QStringLiteral("display_state"), subject.value(QStringLiteral("name")).toString()}})
              .toArray(),
          readModel()
              .query(QJsonObject{{QStringLiteral("query"), QStringLiteral("instances")}, {QStringLiteral("hidden"), true}})
              .toArray());
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Drawing view %1 display state's bodies not listed: %2")
                                .arg(view)
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  auto* tree = new ShowsTree;
  tree->setObjectName(QStringLiteral("drawingViewShows"));
  // The names, then the Hidden and Tangent boxes in two narrow columns at
  // the right (mitcad#5158), each as wide as its header; the names keep the
  // room left (docs/ui-conventions.md, "Columns: the name keeps its room").
  tree->setColumnCount(kShowsColumns);
  tree->setHeaderLabels({tr("Name"), tr("Hidden"), tr("Tangent")});
  tree->headerItem()->setToolTip(kShowsHiddenColumn,
                                 tr("Draws the body's hidden edges, whatever the view's Hidden Edges says"));
  tree->headerItem()->setToolTip(kShowsTangentColumn,
                                 tr("Draws the body's tangent edges, whatever the view's Tangent Edges says"));
  {
    QHeaderView* header = tree->header();
    header->setStretchLastSection(false);
    header->setSectionsMovable(false);
    header->setHighlightSections(false);
    header->setMinimumSectionSize(1);
    header->setSectionResizeMode(0, QHeaderView::Stretch);
    header->setSectionResizeMode(kShowsHiddenColumn, QHeaderView::ResizeToContents);
    header->setSectionResizeMode(kShowsTangentColumn, QHeaderView::ResizeToContents);
  }
  tree->setRootIsDecorated(true);
  // Occurrences fold over their bodies and occurrences: a tree.
  panel::setCompactIndentation(tree, panel::Indent::Tree);
  tree->setUniformRowHeights(true);
  tree->setToolTip(tr("The occurrences and bodies the view draws"));
  // A click anywhere on a row makes its name's cell current (mitcad#5158),
  // so that Space checks or clears the row's visibility box; the arrow
  // keys move the current cell to the row's Hidden and Tangent boxes too
  // (mitcad#5377, ShowsTree), where Space checks or clears that box. The
  // current cell logged (the UI tests' keys).
  connect(tree->selectionModel(), &QItemSelectionModel::currentChanged, tree,
          [tree, view](const QModelIndex& current, const QModelIndex&) {
            if (!current.isValid()) {
              return;
            }
            if (current.column() != 0 && !tree->keepsColumn()) {
              // Logged by the change this makes.
              tree->selectionModel()->setCurrentIndex(current.siblingAtColumn(0), QItemSelectionModel::NoUpdate);
              return;
            }
            const QTreeWidgetItem* row = tree->itemFromIndex(current);
            qDebug().noquote() << QStringLiteral("Drawing view %1 Shows current cell %2: %3")
                                      .arg(view)
                                      .arg(row != nullptr ? row->text(0) : QString(), showsColumnName(current.column()));
          });
  // A panel list never scrolls sideways (mitcad#5543): a long name is
  // elided, whole in its row's tooltip.
  tree->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  tree->setTextElideMode(Qt::ElideRight);
  // An occurrence's box follows its bodies' (all, some, none); a click on
  // it checks or clears them all.
  QVector<QTreeWidgetItem*> parents;
  int bodiesListed = 0;
  int bodiesShown = 0;
  for (const SubjectRow& row : subjectRows(component, components, bodies)) {
    parents.resize(std::min(static_cast<int>(parents.size()), row.depth));
    QTreeWidgetItem* item = parents.isEmpty() ? new QTreeWidgetItem(tree) : new QTreeWidgetItem(parents.last());
    item->setText(0, row.label);
    item->setToolTip(0, row.label);
    item->setData(0, kShowsBody, row.body);
    item->setData(0, kShowsPath, row.occurrence);
    if (row.body.isEmpty()) {
      item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable | Qt::ItemIsAutoTristate);
      parents.append(item);
    } else {
      const bool on = byState ? byState->contains(row.body + QLatin1Char('@') + row.occurrence)
                              : subjectShows(subject, row.body, row.occurrence);
      item->setFlags(Qt::ItemIsEnabled | Qt::ItemIsSelectable | Qt::ItemIsUserCheckable);
      item->setCheckState(0, on ? Qt::Checked : Qt::Unchecked);
      // Its hidden and tangent edges (mitcad#5158): its own choice, else
      // the view's; an occurrence's boxes follow its bodies'.
      const BodyEdgesShown edges = bodyEdgesOf(edgeChoices, viewHidden, viewTangent, row.body, row.occurrence);
      item->setCheckState(kShowsHiddenColumn, edges.hidden ? Qt::Checked : Qt::Unchecked);
      item->setCheckState(kShowsTangentColumn, edges.tangent ? Qt::Checked : Qt::Unchecked);
      item->setToolTip(kShowsHiddenColumn, edges.ownHidden ? tr("Hidden edges chosen for this body")
                                                           : tr("Hidden edges as the view's Hidden Edges"));
      item->setToolTip(kShowsTangentColumn, edges.ownTangent ? tr("Tangent edges chosen for this body")
                                                             : tr("Tangent edges as the view's Tangent Edges"));
      ++bodiesListed;
      bodiesShown += on ? 1 : 0;
    }
  }
  // An occurrence without bodies below it has no box of its own.
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    if (item->data(0, kShowsBody).toString().isEmpty() && !item->data(0, Qt::CheckStateRole).isValid()) {
      item->setFlags(item->flags() & ~(Qt::ItemIsUserCheckable | Qt::ItemIsAutoTristate));
    }
  }
  qDebug().noquote() << QStringLiteral("Drawing view %1 shows %2 of %3 bodies").arg(view).arg(bodiesShown).arg(bodiesListed);
  // At the place of the view's tree before it (mitcad#2434): a visibility
  // edit redraws the drawing and builds the panel again, and the list stays
  // unfolded and scrolled as it was. The occurrences are unfolded now,
  // before its height is fitted and its signals connected; its row at the
  // top and its current row once it is shown.
  const QString placeKey = QStringLiteral("%1/%2").arg(m_drawing).arg(view);
  tree->setProperty(kShowsPlaceKey, placeKey);
  tree->setProperty(kShowsView, view);
  const auto kept = m_showsPlaces.constFind(placeKey);
  const bool shown = kept != m_showsPlaces.constEnd() && kept.value().shown;
  int keptHeight = 0;
  if (kept != m_showsPlaces.constEnd()) {
    const ShowsPlace& place = kept.value();
    keptHeight = place.height;
    for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
      if ((*it)->childCount() > 0 && place.open.contains(showsRowKey(*it))) {
        (*it)->setExpanded(true);
      }
    }
    // The keyboard back in the list that had it (mitcad#5377): fillPanel
    // gives it back by the list's name, but the rebuilt list is not shown
    // yet then, so it is given again once the list is shown.
    const bool keyboard = place.keyboard;
    new ShowsPlaceKeeper(tree, place.top, place.current, place.column, [tree, view, keyboard] {
      if (keyboard && !tree->hasFocus()) {
        tree->setFocus(Qt::OtherFocusReason);
      }
      qDebug().noquote()
          << QStringLiteral("Drawing view %1 Shows place after the rebuild: %2").arg(view).arg(showsPlaceText(tree));
    });
    // Once only: a later rebuild without the keyboard in the list leaves it
    // where it is.
    m_showsPlaces[placeKey].keyboard = false;
  }
  // Compact under its heading (mitcad#2498, GitHub #703): Shows, with how
  // many of the bodies the view draws, and an arrow that opens the list
  // under it. Folded at first; once opened, the list stays open for the
  // drawing's view through every rebuild of the panel (each visibility edit
  // builds it again), until it is folded.
  auto* heading = new QToolButton;
  heading->setObjectName(QStringLiteral("drawingViewShowsToggle"));
  heading->setText(tr("Shows: %1 of %2 bodies").arg(bodiesShown).arg(bodiesListed));
  heading->setToolTip(tr("Shows or hides the list of the occurrences and bodies the view draws"));
  heading->setCheckable(true);
  heading->setChecked(shown);
  heading->setAutoRaise(true);
  heading->setArrowType(shown ? Qt::DownArrow : Qt::RightArrow);
  heading->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  heading->setIconSize(QSize(9, 9));
  heading->setFocusPolicy(Qt::TabFocus);
  {
    // A section heading (UI conventions, Typography): 0.85, DemiBold, dim.
    QFont font = heading->font();
    if (font.pointSizeF() > 0) {
      font.setPointSizeF(font.pointSizeF() * 0.85);
    }
    font.setWeight(QFont::DemiBold);
    heading->setFont(font);
  }
  setRoleStyleSheet(heading, ColorRole::TextSecondary,
                    QStringLiteral("QToolButton { color: %1; border: none; background: transparent; padding: 2px 0px; }"));
  // The list's height follows the rows in sight (those under a folded
  // occurrence not counted), up to kShowsMaxRows (mitcad#1692) and up to
  // the height the panel's page has left over and under its other settings
  // (mitcad#2498); more scroll in the list. At least kShowsMinRows rows:
  // a panel lower than that scrolls its page. Fitted when it is shown
  // (opened, or the panel built again), when the panel's height changes,
  // when the page is laid out again and when an occurrence is unfolded or
  // folded; a folded list is not fitted. `given` (the height it had before
  // the panel was built again) is its height instead of the room: when the
  // list is shown in a panel built again, the rows under it are not shown
  // yet and the page has more room than it will have (the room is fitted
  // again once they are laid out, and is then the same), and its kept row
  // at the top is scrolled to with its height as it was.
  //
  // The names keep their room (mitcad#5377, docs/ui-conventions.md,
  // "Columns: the name keeps its room"): while the list is open, the panel
  // is at least as wide as every name needs whole beside the Hidden and
  // Tangent columns, its own margins and its page's scroll bar (up to its
  // widest, kPanelMaxWidth); the width chosen by its edge is kept for when
  // the list is folded or the panel shows something else (fitPanelWidth).
  // Only wider for one tree: a scroll bar the list or the page shows once
  // the panel is wider does not narrow it again.
  const auto fitNames = [this, tree, view] {
    // Its fonts and sizes are known once it is shown.
    if (!tree->isVisible()) {
      return;
    }
    const auto across = [](const QLayout* layout) {
      return layout != nullptr ? layout->contentsMargins().left() + layout->contentsMargins().right() : 0;
    };
    const int around = across(m_panel->layout()) + (m_panelScroll->width() - m_panelScroll->viewport()->width()) +
                       across(m_panelScroll->widget()->layout()) + across(m_form);
    const int needs = std::max(tree->property("mitcadShowsNamesWidth").toInt(), around + tree->namesWidth());
    if (tree->property("mitcadShowsNamesWidth").toInt() != needs) {
      tree->setProperty("mitcadShowsNamesWidth", needs);
      qDebug().noquote() << QStringLiteral("Drawing view %1 Shows names need a panel %2 px wide").arg(view).arg(needs);
    }
    if (m_panelNamesWidth != needs) {
      m_panelNamesWidth = needs;
      fitPanelWidth();
    }
  };
  const auto fitRows = [this, tree, view, fitNames](int given) {
    if (tree->isHidden()) {
      return;
    }
    fitNames();
    int inSight = 0;
    for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
      bool open = true;
      for (const QTreeWidgetItem* up = (*it)->parent(); up != nullptr && open; up = up->parent()) {
        open = up->isExpanded();
      }
      inSight += open ? 1 : 0;
    }
    const int rowHeight =
        std::max(tree->fontMetrics().height() + 6, tree->topLevelItemCount() > 0 ? tree->sizeHintForRow(0) : 0);
    // Its columns' header (mitcad#5158) over its rows where the room has it
    // beside kShowsMinRows rows; in less room the rows keep it (the header
    // hidden; each box's tooltip says Hidden or Tangent), so the list at
    // its least shows as many rows as it did without columns and is as
    // high (docs/ui-conventions.md, "A list's header gives way to its
    // rows").
    const int frame = 2 * tree->frameWidth() + 2;
    const int header = tree->header()->sizeHint().height();
    const int rows = std::clamp(inSight, kShowsMinRows, kShowsMaxRows) * rowHeight + frame;
    const int fewest = kShowsMinRows * rowHeight + frame;
    // The page's other rows: its height as laid out now, less the list's
    // (fixed, so the layout's hint has it whole).
    int room = rows + header;
    if (given > 0) {
      room = given;
    } else if (QLayout* page = m_panelScroll->widget()->layout()) {
      page->activate();
      // Wrapped texts (a view's warnings) as high as the page's width makes
      // them.
      const int pageHeight = page->hasHeightForWidth() ? page->totalHeightForWidth(m_panelScroll->widget()->width())
                                                       : page->totalSizeHint().height();
      room = m_panelScroll->viewport()->height() - (pageHeight - tree->maximumHeight());
    }
    const bool withHeader = room >= fewest + header;
    const int least = fewest + (withHeader ? header : 0);
    const int wanted = rows + (withHeader ? header : 0);
    const int height = std::clamp(room, least, wanted);
    if (tree->isHeaderHidden() == withHeader) {
      tree->setHeaderHidden(!withHeader);
    }
    if (height != tree->maximumHeight() || height != tree->minimumHeight()) {
      tree->setFixedHeight(height);
    }
    // Logged when it changes (the UI tests compare it with the page's).
    const QString fitted =
        QStringLiteral("Drawing view %1 Shows list height %2 (at least %3, at most %4, room %5, header %6)")
            .arg(view)
            .arg(height)
            .arg(least)
            .arg(wanted)
            .arg(room)
            .arg(withHeader ? QStringLiteral("shown") : QStringLiteral("hidden"));
    if (tree->property("mitcadShowsFit").toString() != fitted) {
      tree->setProperty("mitcadShowsFit", fitted);
      qDebug().noquote() << fitted;
    }
  };
  // At its least until it is fitted, its header shown once the room has it.
  tree->setHeaderHidden(true);
  tree->setFixedHeight(kShowsMinRows * (tree->fontMetrics().height() + 6) + 2 * tree->frameWidth() + 2);
  new ShowsFitter(tree, m_panelScroll->viewport(), m_panelScroll->widget(), keptHeight, fitRows);
  connect(tree, &QTreeWidget::itemExpanded, tree, [fitRows] { fitRows(0); });
  connect(tree, &QTreeWidget::itemCollapsed, tree, [fitRows] { fitRows(0); });
  // Hidden before it has a parent: a folded list stays hidden when the form
  // takes it (setVisible(true) now would make it a window of its own).
  if (!shown) {
    tree->hide();
  }
  connect(heading, &QToolButton::toggled, this, [this, heading, tree, placeKey, view](bool open) {
    heading->setArrowType(open ? Qt::DownArrow : Qt::RightArrow);
    m_showsPlaces[placeKey].shown = open;
    tree->setVisible(open);
    // Folded, the names need no room: the panel at its chosen width
    // (mitcad#5377); opened, the list fits it again as it is shown.
    if (!open && m_panelNamesWidth > 0) {
      m_panelNamesWidth = 0;
      fitPanelWidth();
      qDebug().noquote() << QStringLiteral("Drawing panel at its chosen width %1").arg(m_panel->width());
    }
    qDebug().noquote()
        << QStringLiteral("Drawing view %1 Shows %2").arg(view).arg(open ? QStringLiteral("opened") : QStringLiteral("folded"));
    QTimer::singleShot(0, this, [this] { logButtons(); });
  });
  m_form->addRow(heading);
  m_form->addRow(tree);
  // Its rows' places logged again once it is laid out (the UI tests click
  // them), and when a row is unfolded.
  new PlaceWatcher(tree, [this] { logButtons(); });
  connect(tree, &QTreeWidget::itemExpanded, this, [this] { QTimer::singleShot(0, this, [this] { logButtons(); }); });
  // A Hidden or Tangent box clicked (mitcad#5158): an occurrence's changes
  // its bodies' one by one before its own, and each row's change is
  // followed by its occurrences' above it. The row clicked is the first
  // changed whose every later change is of a row above it: its choice is
  // sent once, after the change.
  const auto edgeChanges = std::make_shared<QVector<QPair<QTreeWidgetItem*, int>>>();
  connect(tree, &QTreeWidget::itemChanged, this, [this, tree, view, edgeChanges](QTreeWidgetItem* item, int column) {
    if (column != kShowsHiddenColumn && column != kShowsTangentColumn) {
      return;
    }
    edgeChanges->append({item, column});
    if (edgeChanges->size() > 1) {
      return;
    }
    QTimer::singleShot(0, tree, [this, tree, view, edgeChanges] {
      const QVector<QPair<QTreeWidgetItem*, int>> changes = *edgeChanges;
      edgeChanges->clear();
      // The cell the click or Space acted on is the one changed when it is
      // among the changes (mitcad#5377: an occurrence with one body);
      // else the rule below.
      const QModelIndex acted = tree->takeActedCell();
      QTreeWidgetItem* actedRow = acted.isValid() ? tree->itemFromIndex(acted) : nullptr;
      const int actedColumn = acted.isValid() ? acted.column() : -1;
      const bool actedChanged =
          actedRow != nullptr && std::any_of(changes.cbegin(), changes.cend(), [actedRow, actedColumn](const auto& change) {
            return change.first == actedRow && change.second == actedColumn;
          });
      const auto above = [](const QTreeWidgetItem* row, const QTreeWidgetItem* other) {
        for (const QTreeWidgetItem* up = row->parent(); up != nullptr; up = up->parent()) {
          if (up == other) {
            return true;
          }
        }
        return false;
      };
      for (qsizetype i = 0; i < changes.size(); ++i) {
        QTreeWidgetItem* row = changes.at(i).first;
        const int column = changes.at(i).second;
        bool clicked = !actedChanged || (row == actedRow && column == actedColumn);
        for (qsizetype k = i + 1; k < changes.size() && clicked && !actedChanged; ++k) {
          clicked = changes.at(k).second == column && above(row, changes.at(k).first);
        }
        if (!clicked) {
          continue;
        }
        const bool on = row->checkState(column) == Qt::Checked;
        const QString field = column == kShowsHiddenColumn ? QStringLiteral("hidden") : QStringLiteral("tangent");
        const QJsonObject command = bodyEdgesEdit(m_drawing, view, row->data(0, kShowsBody).toString(),
                                                  row->data(0, kShowsPath).toString(), field, on);
        qDebug().noquote() << QStringLiteral("Drawing view %1 Shows %2 of %3 %4")
                                  .arg(view)
                                  .arg(field, showsRowKey(row), on ? QStringLiteral("on") : QStringLiteral("off"));
        if (!command.isEmpty()) {
          // The choice is taken from the rows now, which a job's end may
          // make anew; sent once the model is idle (mitcad#6319).
          onceReadable(m_host, this, [this, command] { run(command); })();
        }
        return;
      }
    });
  });
  // Use View Style in a row's menu (mitcad#5158): its choice of hidden
  // and tangent edges taken away (an occurrence's with those within it).
  tree->setContextMenuPolicy(Qt::CustomContextMenu);
  connect(tree, &QWidget::customContextMenuRequested, this, [this, tree, view, edgeChoices](const QPoint& at) {
    const QTreeWidgetItem* row = tree->itemAt(at);
    if (row == nullptr) {
      return;
    }
    const QString body = row->data(0, kShowsBody).toString();
    const QString path = row->data(0, kShowsPath).toString();
    QMenu menu(tree);
    QAction* useView = menu.addAction(tr("Use View Style"));
    useView->setToolTip(tr("The row's hidden and tangent edges as the view's Hidden Edges and Tangent Edges"));
    useView->setEnabled(bodyEdgesChosen(edgeChoices, body, path));
    if (execMenu(&menu, tree->viewport()->mapToGlobal(at)) == useView) {
      const QJsonObject command = bodyEdgesEdit(m_drawing, view, body, path, QString(), false, true);
      qDebug().noquote() << QStringLiteral("Drawing view %1 Shows %2 uses the view style").arg(view).arg(showsRowKey(row));
      if (!command.isEmpty()) {
        onceReadable(m_host, this, [this, command] { run(command); })();
      }
    }
  });
  // A change (one box, or an occurrence's, which changes its bodies' one
  // by one) sends the bodies checked once, after it.
  const auto pending = std::make_shared<bool>(false);
  connect(tree, &QTreeWidget::itemChanged, this, [this, tree, view, pending](QTreeWidgetItem*, int column) {
    // The visibility boxes only; the Hidden and Tangent ones above.
    if (column != 0 || *pending) {
      return;
    }
    *pending = true;
    QTimer::singleShot(0, tree, [this, tree, view, pending] {
      *pending = false;
      QVector<QPair<QString, QString>> chosen;
      for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
        const QTreeWidgetItem* item = *it;
        const QString body = item->data(0, kShowsBody).toString();
        if (!body.isEmpty() && item->checkState(0) == Qt::Checked) {
          chosen.append({body, item->data(0, kShowsPath).toString()});
        }
      }
      qDebug().noquote() << QStringLiteral("Drawing view %1 Shows changed: %2 bodies").arg(view).arg(chosen.size());
      editView(view, QStringLiteral("subject"), compact(chosenSubject(chosen)));
    });
  });
}

void DrawingWorkspace::keepShowsPlace(bool keyboard) {
  auto* tree = m_panel->findChild<QTreeWidget*>(QStringLiteral("drawingViewShows"));
  // A tree not shown yet (a rebuild right after another, before it was
  // laid out), or folded under its heading (mitcad#2498: the heading keeps
  // that), has no place of its own: the one kept before it stays.
  if (tree == nullptr || !tree->isVisible()) {
    return;
  }
  const QString key = tree->property(kShowsPlaceKey).toString();
  if (key.isEmpty()) {
    return;
  }
  ShowsPlace place;
  // A list in sight is an open one (a folded one is hidden), and its height
  // is the one its rebuilt list starts with (mitcad#2498).
  place.shown = true;
  place.height = tree->height();
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if ((*it)->childCount() > 0 && (*it)->isExpanded()) {
      place.open.insert(showsRowKey(*it));
    }
  }
  if (const QTreeWidgetItem* top = showsTopRow(tree)) {
    place.top = showsRowKey(top);
  }
  if (const QTreeWidgetItem* current = tree->currentItem()) {
    place.current = showsRowKey(current);
    place.column = std::max(tree->currentColumn(), 0);
  }
  place.keyboard = keyboard;
  m_showsPlaces.insert(key, place);
  qDebug().noquote() << QStringLiteral("Drawing view %1 Shows place before the rebuild: %2")
                            .arg(tree->property(kShowsView).toInt())
                            .arg(showsPlaceText(tree));
}

void DrawingWorkspace::fitPanelWidth() {
  if (m_panel == nullptr) {
    return;
  }
  const int width = std::clamp(std::max(m_panelChosenWidth, m_panelNamesWidth), kPanelMinWidth, kPanelMaxWidth);
  if (m_panel->minimumWidth() == width && m_panel->maximumWidth() == width) {
    return;
  }
  // Logged where an open Shows list takes part (a drag of the edge alone
  // logs its width when it is let go), before the width is set: setting it
  // lays the panel out at once, and a scroll bar that then shows can fit
  // the names again and widen it further from inside this call, so that a
  // line logged after it would come after the wider one's and name a width
  // the panel no longer has (the 0.93.0 Windows gate).
  if (m_panelNamesWidth > m_panelChosenWidth) {
    qDebug().noquote()
        << QStringLiteral("Drawing panel widened to %1 for the Shows names (chosen %2)").arg(width).arg(m_panelChosenWidth);
  } else if (m_panelNamesWidth > 0) {
    qDebug().noquote() << QStringLiteral("Drawing panel at its chosen width %1").arg(width);
  }
  m_panel->setFixedWidth(width);
  if (m_panelNamesWidth > 0) {
    QTimer::singleShot(0, this, [this] { logButtons(); });
  }
}

QJsonObject DrawingWorkspace::cameraDirection() {
  const QJsonObject camera = m_camera ? m_camera() : QJsonObject();
  if (camera.isEmpty()) {
    setStatus(tr("The 3D view has no direction to take."), true);
  }
  return camera;
}

void DrawingWorkspace::setDirection(int view, const QString& direction) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("view"), view}};
  if (direction == QStringLiteral("current")) {
    const QJsonObject camera = cameraDirection();
    if (camera.isEmpty()) {
      return;
    }
    // In the view's frame (mitcad#3661): the model turns the camera.
    command.insert(QStringLiteral("camera"), camera);
  } else if (const QString name = namedViewOf(direction); !name.isEmpty()) {
    // A named view's direction and up (mitcad#4361), copied as Current
    // View's: a later change of the named view leaves the view as it is.
    const QJsonObject camera = namedViewDirection(name);
    if (camera.isEmpty()) {
      return;
    }
    command.insert(QStringLiteral("camera"), camera);
  } else {
    command.insert(QStringLiteral("direction"), direction);
  }
  afterEvent([this, command] { run(command); });
}

void DrawingWorkspace::picked(ToolPicks picks) {
  if (m_tool == nullptr || m_tool->command == nullptr) {
    return;
  }
  // Inspection Balloon, Inspection Table and Fiducial (mitcad#6963).
  if (pickedInspection(picks)) {
    return;
  }
  // The click is taken: a new view's preview waiting for a job is not
  // asked for any more (mitcad#5931); the next move asks again.
  dropViewPreviews();
  QHash<QString, QString> options = toolOptions();
  if (m_tool->id == QStringLiteral("drawing.parameter_table")) {
    options = withoutGoneParameters(options);
  }
  // Along the 3D view's Current View (mitcad#725): its camera now.
  if (m_tool->id == QStringLiteral("drawing.base_view") &&
      optionValue(*m_tool, options, QStringLiteral("direction")) == QStringLiteral("current")) {
    picks.camera = cameraDirection();
    if (picks.camera.isEmpty()) {
      return;
    }
  }
  // Along a named view (mitcad#4361): its direction and up, no 3D view's.
  if (m_tool->id == QStringLiteral("drawing.base_view")) {
    if (const QString name = namedViewOf(optionValue(*m_tool, options, QStringLiteral("direction")));
        !name.isEmpty()) {
      picks.camera = namedViewDirection(name);
      if (picks.camera.isEmpty()) {
        return;
      }
    }
  }
  // An annotation's tool: the model's picks the workspace found, on their
  // view; a dialog for what its options leave out. A line, an arc, a
  // circle or a rectangle drawn outside the model (mitcad#729, mitcad#4685)
  // keeps its tool for the next one too.
  const bool annotating = m_tool->pick == SheetPick::Picks || drawsOutside(m_tool->pick) ||
                          m_tool->id == QStringLiteral("drawing.text") || m_tool->id == QStringLiteral("drawing.hatch");
  // One pick of the Dimension tool's Auto placed (mitcad#1272): a click on
  // another edge, circle or corner is its second pick, not its place.
  if (m_tool->pick == SheetPick::Picks && !picks.points.isEmpty() && secondPick(picks.points.last())) {
    return;
  }
  if (m_tool->pick == SheetPick::Picks) {
    picks.view = m_pickView;
    picks.picks = m_toolPicks;
    picks.clicks = m_pickClicks;
  }
  // Text's, Custom Table's and a table's place (mitcad#5682) on the point
  // of what is drawn on the sheet near the click, before the grid; Shift
  // or Alt: where it is clicked.
  bool placedOnDrawn = false;
  if (!picks.points.isEmpty() &&
      placeSnapsToDrawn(m_tool->id, m_tool->pick != SheetPick::ViewThenPlace || picks.points.size() >= 2)) {
    if (const std::optional<QPointF> to = drawnPlace(picks.points.last())) {
      picks.points.last() = *to;
      placedOnDrawn = true;
    }
  }
  if (annotating && !askAnnotationFields(*m_tool, options)) {
    clearToolPicks();
    showHint();
    return;
  }
  // Section View's Local Section (mitcad#3854): its depth clicked on a
  // view across it, after its boundary or alone; or its boundary drawn
  // again from the view's panel.
  int localHost = 0;
  if (m_tool->id == QStringLiteral("drawing.section_view") && localSectionOn(options)) {
    const auto depthClick = [&options](const ToolPicks& click) {
      options.insert(QStringLiteral("local_depth_view"), QString::number(click.view));
      const QPointF at = click.points.isEmpty() ? QPointF() : click.points.last();
      options.insert(QStringLiteral("local_depth_at"),
                     QStringLiteral("%1,%2").arg(at.x(), 0, 'g', 17).arg(at.y(), 0, 'g', 17));
    };
    if (m_localIndex >= 0) {
      options.insert(QStringLiteral("local_index"), QString::number(m_localIndex));
      options.insert(QStringLiteral("local_view"), QString::number(m_localView));
      localHost = m_localView;
      if (m_localDepthOnly) {
        options.insert(QStringLiteral("local_depth_only"), QStringLiteral("true"));
        depthClick(picks);
      } else if (picks.view != m_localView) {
        setStatus(tr("Draw the boundary again on the view whose local section it is."), true);
        m_sheetView->setPick(localSectionPick(options), false);
        return;
      }
    } else if (optionValue(*m_tool, options, QStringLiteral("local_depth_from")) == QStringLiteral("picked")) {
      if (!m_localDepthPending) {
        // The boundary drawn: its depth is clicked next.
        m_localBoundary = picks;
        m_localDepthPending = true;
        m_sheetView->setPick(SheetPick::Point, false);
        showHint();
        return;
      }
      // Kept until the local section is cut: a click the model refuses
      // leaves the boundary waiting for another (setTool ends the wait).
      depthClick(picks);
      localHost = m_localBoundary.view;
      picks = m_localBoundary;
    }
  }
  QJsonObject command = toolCommand(*m_tool, picks, options);
  // Of what is drawn on the sheet (mitcad#5553): on the sheet shown.
  if (m_pickSheet && !command.isEmpty() && !command.contains(QStringLiteral("view"))) {
    command.insert(QStringLiteral("sheet"), m_sheet);
  }
  // A Line's, an Arc's, a Circle's or a Rectangle's points in a view refer
  // to the points of the model they snapped to (mitcad#3323, mitcad#4685).
  command = withPointRefs(command, picks, m_snapped);
  if (drawsOutside(m_tool->pick)) {
    m_snapped.clear();
  }
  // A dimension goes where it snaps to the spacing of the one before, or
  // with Shift or Alt where it is clicked (mitcad#1173, mitcad#1362).
  // While Snap to Grid is on (mitcad#4137) every annotation and text with a
  // place goes to the grid, a dimension instead of the spacing.
  const bool spaced = m_tool->pick == SheetPick::Picks && m_tool->annotationType != nullptr &&
                      spacedType(m_tool->annotationType(options));
  const QString cmd = command.value(QStringLiteral("cmd")).toString();
  if (command.contains(QStringLiteral("at")) && cmd == QStringLiteral("add_drawing_annotation") &&
      (spaced || m_snapGrid) && !placedOnDrawn) {
    m_snapTimer->stop();
    m_snapPending = false;
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    QJsonObject placed;
    if (askSnap(command, freely, &placed)) {
      command.insert(QStringLiteral("at"), placed.value(QStringLiteral("at")));
      qDebug().noquote() << QStringLiteral("Drawing %1 placed: %2")
                                .arg(spaced ? QStringLiteral("dimension") : QStringLiteral("annotation"),
                                     placedText(placed, freely));
    }
    // A linear dimension's text on its view's grid too (mitcad#4276); with
    // Shift or Alt in the middle between its extension lines.
    if (m_snapGrid && !freely) {
      command.insert(QStringLiteral("on_grid"), true);
    }
  }
  // A new view's place on the sheet's grid (mitcad#4137); with Shift or Alt
  // where it is clicked.
  if (m_snapGrid && cmd == QStringLiteral("add_drawing_view") &&
      !DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers())) {
    command.insert(QStringLiteral("on_grid"), true);
    qDebug().noquote() << QStringLiteral("Drawing view placed on the %1 mm grid").arg(millimetres(m_gridStep));
  }
  if (command.isEmpty()) {
    if (annotating) {
      clearToolPicks();
    }
    // A sketch tool whose options ask for nothing says which one it needs
    // (mitcad#6816), rather than leaving the click without an answer.
    if (activeSketch().view > 0 && m_tool->id == QStringLiteral("drawing.sketch_line_type")) {
      setStatus(tr("Choose a Width or a Pattern for the line first."), true);
    } else if (activeSketch().view > 0 && m_tool->id == QStringLiteral("drawing.sketch_hatch")) {
      setStatus(tr("The hatch's Spacing is a number of millimeters greater than zero."), true);
    } else if (m_tool->id == QStringLiteral("drawing.notebook_page") &&
               m_options.value(m_tool->id).value(QStringLiteral("page")).isEmpty()) {
      setStatus(tr("The Notebook has no page to show yet. Add one in the Browser with New Page."), true);
    }
    showHint();
    return;
  }
  QJsonObject result;
  const bool done = run(command, &result);
  if (annotating) {
    // The tool stays for the next one; Ordinate's origin too, for the next
    // point of its series (mitcad#3566).
    if (done && keepsOrigin() && m_toolPicks.size() >= 2) {
      keepOrigin();
      return;
    }
    clearToolPicks();
    showHint();
    return;
  }
  // Drawing sketches (mitcad#5811): a sketch tool stays on for the next
  // click; Drawing Sketch opens the sketch it made.
  if (isSketchTool(m_tool->id)) {
    clearToolPicks();
    showHint();
    return;
  }
  if (done && cmd == QStringLiteral("add_drawing_sketch")) {
    const QString drawing = m_drawing;
    const int sheet = m_sheet;
    const int view = result.value(QStringLiteral("view")).toInt();
    const int sketch = result.value(QStringLiteral("sketch")).toInt();
    setTool(nullptr);
    // Once the sheet has it: its name is the `drawing` query's.
    afterEvent([this, drawing, sheet, view, sketch] {
      editDrawingSketch(drawing, sheet, view, sketch);
    });
    return;
  }
  showHint();
  if (!done) {
    return;
  }
  const int added = result.value(QStringLiteral("view")).toInt();
  const DrawingToolDef* tool = m_tool;
  if (tool->id == QStringLiteral("drawing.base_view") && added != 0) {
    // Then views projected from it, as the views around a base view come.
    setTool(drawingTool(QStringLiteral("drawing.projected_view")));
    m_sheetView->setParentView(added);
  } else if (tool->pick != SheetPick::OutOfView) {
    // One section, detail, break or table at a time; a table selected,
    // its panel shown.
    setTool(nullptr);
    const int table = result.value(QStringLiteral("annotation")).toInt();
    if (table != 0) {
      m_sheetView->selectAnnotation(table);
    } else {
      // A local section changed or cut through a view across it: its own
      // view (mitcad#3854).
      m_sheetView->selectView(added != 0 ? added : localHost != 0 ? localHost : picks.view);
    }
  }
}

bool DrawingWorkspace::clearToolPicks() {
  // A list for the picks dropped chooses nothing (mitcad#3190).
  closePickList(QStringLiteral("picks dropped"));
  const bool had = !m_toolPicks.isEmpty();
  m_toolPicks = QJsonArray();
  m_pickItems = QJsonArray();
  m_pickPoints.clear();
  m_pickClicks.clear();
  m_pickView = 0;
  m_pickSheet = false;
  m_firstPickItems = 0;
  m_loggedSnap.clear();
  // The direction the right-click menu chose was this dimension's
  // (mitcad#5674).
  m_placingAlong.clear();
  m_placingAxis.clear();
  m_loggedContacts.clear();
  if (had) {
    m_sheetView->setPickMarks(QJsonArray());
    m_sheetView->setPlacingPreview(QString(), {});
  }
  return had;
}

bool DrawingWorkspace::keepsOrigin() const {
  return m_tool != nullptr && m_tool->id == QStringLiteral("drawing.ordinate");
}

void DrawingWorkspace::keepOrigin() {
  const QJsonValue origin = m_toolPicks.first();
  const QPointF at = m_pickPoints.isEmpty() ? QPointF() : m_pickPoints.first();
  const QVector<QPointF> clicked = m_pickClicks.mid(0, 1);
  const int view = m_pickView;
  QJsonArray marks;
  for (qsizetype i = 0; i < m_firstPickItems && i < m_pickItems.size(); ++i) {
    marks.append(m_pickItems.at(i));
  }
  clearToolPicks();
  m_toolPicks.append(origin);
  m_pickItems = marks;
  m_firstPickItems = marks.size();
  m_pickPoints = {at};
  m_pickClicks = clicked;
  m_pickView = view;
  // The sheet dropped its marks with the placing click: the origin's again.
  m_sheetView->setPickMarks(m_pickItems);
  qDebug().noquote() << QStringLiteral("Drawing origin kept: %1 on view %2").arg(compact(origin.toObject())).arg(view);
  showHint();
}

void DrawingWorkspace::showPlacingPreview() {
  if (m_tool == nullptr) {
    return;
  }
  // A linear dimension's lines from its two picks; any other placed
  // annotation (a radius, a note, a symbol, a balloon) on a leader.
  // Until the model says what the placing click makes (mitcad#1272,
  // `previewMade`), two picks of a dimension whose picks choose its type
  // show lines too.
  const QString type =
      m_tool->annotationType != nullptr ? m_tool->annotationType(toolOptions()) : QString();
  const bool lines = (type == QStringLiteral("linear") || type == QStringLiteral("dimension")) &&
                     m_pickPoints.size() >= 2;
  m_sheetView->setPlacingPreview(lines ? QStringLiteral("dimension") : QStringLiteral("leader"), m_pickPoints);
  // Its value comes with the model's answer (previewMade).
  m_sheetView->setPlacingLabel(QString());
}

void DrawingWorkspace::previewMade(const QJsonObject& answer) {
  const QString type = answer.value(QStringLiteral("type")).toString();
  if (type.isEmpty() || !m_sheetView->isPlacing()) {
    return;
  }
  // What the click there writes (mitcad#1691): the value the placed
  // dimension gets, in its words and precision; a linear dimension's on
  // its view's grid while Snap to Grid is on (mitcad#4276).
  const QJsonArray textAt = answer.value(QStringLiteral("text_at")).toArray();
  m_sheetView->setPlacingLabel(answer.value(QStringLiteral("label")).toString(),
                               textAt.size() == 2
                                   ? std::optional<QPointF>(QPointF(textAt.at(0).toDouble(), textAt.at(1).toDouble()))
                                   : std::nullopt);
  const QJsonArray ends = answer.value(QStringLiteral("ends")).toArray();
  const QJsonArray direction = answer.value(QStringLiteral("direction")).toArray();
  const bool linear = type == QStringLiteral("linear");
  // A linear dimension's lines from where its extension lines start, along
  // what it measures along: "dimension horizontal", "dimension aligned".
  // An ordinate from its origin and its point, along the axis its
  // Direction chooses (mitcad#3566): "ordinate horizontal", "ordinate
  // vertical"; the pointer moves its value, never its axis.
  if ((linear || type == QStringLiteral("ordinate")) && ends.size() == 2 && direction.size() == 2) {
    const auto at = [](const QJsonValue& p) {
      const QJsonArray xy = p.toArray();
      return QPointF(xy.at(0).toDouble(), xy.at(1).toDouble());
    };
    const QString along = answer.value(QStringLiteral("along")).toString();
    m_sheetView->setPlacingPreview(
        QStringLiteral("%1 %2").arg(linear ? QStringLiteral("dimension") : QStringLiteral("ordinate"), along),
        {at(ends.at(0)), at(ends.at(1))}, at(direction));
    // Two rounds' contact points along that direction (mitcad#7829).
    if (linear && sidedPair()) {
      markContacts(ends);
    }
    return;
  }
  // An angle (mitcad#4500): its arc about the corner through the pointer,
  // between the rays of the sector the pointer is in, as the click there
  // measures it; it switches to the supplement as the pointer crosses a
  // line. The points: the corner and a unit step along each ray.
  const QJsonArray corner = answer.value(QStringLiteral("corner")).toArray();
  const QJsonArray rays = answer.value(QStringLiteral("rays")).toArray();
  if (type == QStringLiteral("angle") && corner.size() == 2 && rays.size() == 2) {
    const QPointF c(corner.at(0).toDouble(), corner.at(1).toDouble());
    QVector<QPointF> points{c};
    for (const QJsonValue& ray : rays) {
      const QJsonArray r = ray.toArray();
      points.append(c + QPointF(r.at(0).toDouble(), r.at(1).toDouble()));
    }
    m_sheetView->setPlacingPreview(
        QStringLiteral("angle %1%2")
            .arg(answer.value(QStringLiteral("reverse_a")).toBool() ? QStringLiteral("a") : QStringLiteral("-"),
                 answer.value(QStringLiteral("reverse_b")).toBool() ? QStringLiteral("b") : QStringLiteral("-")),
        points);
    return;
  }
  // A radius, a diameter: on a leader from the last pick.
  m_sheetView->setPlacingPreview(QStringLiteral("leader %1").arg(type), m_pickPoints);
}

QJsonObject DrawingWorkspace::placingCommand(QPointF at) const {
  if (m_tool == nullptr || m_tool->pick != SheetPick::Picks || m_tool->command == nullptr ||
      m_tool->annotationType == nullptr || m_toolPicks.isEmpty()) {
    return {};
  }
  const QHash<QString, QString> options = toolOptions();
  // Every annotation's place snaps while Snap to Grid is on (mitcad#4137).
  if (!spacedType(m_tool->annotationType(options)) && !m_snapGrid) {
    return {};
  }
  ToolPicks picks;
  picks.view = m_pickView;
  picks.picks = m_toolPicks;
  picks.points = {at};
  picks.clicks = m_pickClicks;
  QJsonObject command = toolCommand(*m_tool, picks, options);
  // Of what is drawn on the sheet (mitcad#5553): on the sheet shown.
  if (m_pickSheet && !command.isEmpty() && !command.contains(QStringLiteral("view"))) {
    command.insert(QStringLiteral("sheet"), m_sheet);
  }
  return command;
}

bool DrawingWorkspace::askSnap(const QJsonObject& command, bool freely, QJsonObject* answer, bool together) {
  // Not while a job computes the model (mitcad#753): placed as clicked.
  if (command.isEmpty() || !isOpen() || m_host.modelBusy()) {
    return false;
  }
  try {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_snap")},
                      {QStringLiteral("command"), command},
                      {QStringLiteral("free"), freely}};
    if (together) {
      query.insert(QStringLiteral("together"), true);
    }
    *answer = readModel().queryObject(query);
  } catch (const std::exception&) {
    // Placed as clicked: the command says why when it fails.
    return false;
  }
  return true;
}

void DrawingWorkspace::snapRequested(int annotation, QPointF point, bool freely) {
  m_snapAnnotation = annotation;
  m_snapView = 0;
  m_snapSelection = false;
  m_snapPoint = point;
  m_snapFree = freely;
  if (m_snapTimer->isActive()) {
    m_snapPending = true;
    return;
  }
  snapNow();
  m_snapTimer->start();
}

void DrawingWorkspace::viewSnapRequested(int view, QPointF delta, bool freely) {
  if (!m_snapGrid) {
    return;
  }
  m_snapAnnotation = 0;
  m_snapView = view;
  m_snapSelection = false;
  m_snapPoint = delta;
  m_snapFree = freely;
  if (m_snapTimer->isActive()) {
    m_snapPending = true;
    return;
  }
  snapNow();
  m_snapTimer->start();
}

QJsonObject DrawingWorkspace::selectionSnapCommand(int grabbedView, int grabbedAnnotation, QPointF delta) const {
  const QJsonArray move{delta.x(), delta.y()};
  if (grabbedView != 0) {
    return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
            {QStringLiteral("drawing"), m_drawing},
            {QStringLiteral("view"), grabbedView},
            {QStringLiteral("move"), move}};
  }
  const SheetAnnotation* grabbed = m_sheetView->annotation(grabbedAnnotation);
  if (grabbed == nullptr) {
    return {};
  }
  // On a view that moves with the selection it keeps its place on its
  // view's grid, and a table stands on the sheet; the others as dragged.
  if (!tableType(grabbed->type)) {
    const QList<int> views = m_sheetView->selectedViews();
    for (const SheetView* v = m_sheetView->view(grabbed->view); v != nullptr; v = m_sheetView->view(v->parent)) {
      if (views.contains(v->id)) {
        return {};
      }
      if (v->parent == 0) {
        break;
      }
    }
  }
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
          {QStringLiteral("drawing"), m_drawing},
          {QStringLiteral("annotation"), grabbedAnnotation},
          {QStringLiteral("move"), move}};
}

void DrawingWorkspace::selectionSnapRequested(int grabbedView, int grabbedAnnotation, QPointF delta, bool freely) {
  if (!m_snapGrid) {
    return;
  }
  m_snapAnnotation = grabbedAnnotation;
  m_snapView = grabbedView;
  m_snapSelection = true;
  m_snapPoint = delta;
  m_snapFree = freely;
  if (m_snapTimer->isActive()) {
    m_snapPending = true;
    return;
  }
  snapNow();
  m_snapTimer->start();
}

void DrawingWorkspace::snapNow() {
  QJsonObject answer;
  bool snapped = false;
  if (m_snapSelection) {
    // Several selected items dragged together (mitcad#4137): by the grid's
    // snap of the one under the pointer.
    const QJsonObject command = selectionSnapCommand(m_snapView, m_snapAnnotation, m_snapPoint);
    if (askSnap(command, m_snapFree, &answer, true)) {
      snapped = answer.value(QStringLiteral("snapped")).toBool() && answer.contains(QStringLiteral("grid"));
    }
    const QJsonArray move = answer.value(QStringLiteral("move")).toArray();
    m_sheetView->setViewDragSnap(snapped && move.size() == 2, QPointF(move.at(0).toDouble(), move.at(1).toDouble()));
  } else if (m_snapView != 0) {
    // A view dragged alone: its place on the sheet's grid (mitcad#4137).
    if (askSnap({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                 {QStringLiteral("drawing"), m_drawing},
                 {QStringLiteral("view"), m_snapView},
                 {QStringLiteral("move"), QJsonArray{m_snapPoint.x(), m_snapPoint.y()}}},
                m_snapFree, &answer)) {
      snapped = answer.value(QStringLiteral("snapped")).toBool();
    }
    const QJsonArray move = answer.value(QStringLiteral("move")).toArray();
    m_sheetView->setViewDragSnap(snapped && move.size() == 2, QPointF(move.at(0).toDouble(), move.at(1).toDouble()));
  } else if (m_snapAnnotation != 0) {
    const SheetAnnotation* dragged = m_sheetView->annotation(m_snapAnnotation);
    // Every annotation and text while Snap to Grid is on (mitcad#4137).
    // A balloon for its preview (mitcad#4558). A table for the frame and
    // the title block (mitcad#5473).
    if (dragged != nullptr &&
        (spacedType(dragged->type) || leaderType(dragged->type) || previewedType(dragged->type) ||
         tableType(dragged->type) || m_snapGrid) &&
        askSnap({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                 {QStringLiteral("drawing"), m_drawing},
                 {QStringLiteral("annotation"), m_snapAnnotation},
                 {QStringLiteral("move"), QJsonArray{m_snapPoint.x(), m_snapPoint.y()}}},
                m_snapFree, &answer)) {
      snapped = answer.value(QStringLiteral("snapped")).toBool();
    }
    const QJsonArray move = answer.value(QStringLiteral("move")).toArray();
    m_sheetView->setDragSnap(snapped && move.size() == 2, QPointF(move.at(0).toDouble(), move.at(1).toDouble()),
                            snapped ? snapHint(answer) : QString(), answer.value(QStringLiteral("preview")).toObject());
  } else {
    if (m_sheetView->isPlacing() && askSnap(placingCommand(m_snapPoint), m_snapFree, &answer)) {
      snapped = answer.value(QStringLiteral("snapped")).toBool();
      // What the click there makes, as the model says (mitcad#1272).
      previewMade(answer);
    }
    const QJsonArray at = answer.value(QStringLiteral("at")).toArray();
    m_sheetView->setPlacingSnap(snapped && at.size() == 2, QPointF(at.at(0).toDouble(), at.at(1).toDouble()),
                                snapped ? snapHint(answer) : QString());
  }
  // A leader's angle (mitcad#1294), the grid (mitcad#4137), or a
  // dimension's spacing.
  const QString logged =
      !snapped ? QString()
      // A table on the frame or the title block, with the hint shown
      // (mitcad#5473).
      : answer.contains(QStringLiteral("dock"))
          ? QStringLiteral("dock %1, hint \"%2\"")
                .arg(dockKeys(answer.value(QStringLiteral("dock")).toObject()), snapHint(answer))
      : answer.contains(QStringLiteral("angle"))
          ? QStringLiteral("leader at %1 degrees").arg(answer.value(QStringLiteral("angle")).toDouble(), 0, 'f', 0)
      : answer.contains(QStringLiteral("grid"))
          ? QStringLiteral("%1 mm grid").arg(millimetres(answer.value(QStringLiteral("grid")).toDouble()))
          : QStringLiteral("%1 mm x%2")
                .arg(millimetres(answer.value(QStringLiteral("spacing")).toDouble()))
                .arg(answer.value(QStringLiteral("multiple")).toInt());
  if (logged != m_loggedSnap) {
    m_loggedSnap = logged;
    if (!logged.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drawing snap: %1").arg(logged);
    }
  }
}

void DrawingWorkspace::hoverRequested(int view, QPointF at) {
  // The pick list's row shows what it stands for meanwhile (mitcad#3190).
  if (pickListOpen()) {
    return;
  }
  m_hoverView = view;
  m_hoverAt = at;
  if (view < 0) {
    m_hoverTimer->stop();
    hoverPick();
    return;
  }
  if (!m_hoverTimer->isActive()) {
    m_hoverTimer->start();
  }
}

void DrawingWorkspace::hoverPick() {
  if (pickListOpen()) {
    return; // its rows show their references (mitcad#3190)
  }
  QString seen = QStringLiteral("nothing");
  QJsonArray items;
  QString words;
  QString outlined = QStringLiteral("none");
  bool lone = false;
  // A line's or an arc's clicks snap on the view under each (mitcad#1272);
  // a section's line's or a break's on the view of its first click, which
  // the sheet gives (mitcad#1362), not once the section is placed.
  const bool snaps =
      snapsToPoints(m_tool) && !(m_tool->pick == SheetPick::Line && m_sheetView->isPlacing());
  // Re-attach's clicks pick as an annotation tool's (mitcad#5246): its
  // hover asks the same, on a view its click may pick on.
  const bool reattaching = m_reattach != 0 && m_tool == nullptr;
  const int on = reattaching ? (reattachTakesView(m_hoverView) ? m_hoverView : 0)
                 : m_pickView != 0 && !snaps ? m_pickView
                                             : m_hoverView;
  // Nothing while what was picked is placed (mitcad#725), unless a click
  // there may still pick (the Dimension tool's Auto, mitcad#1272).
  const bool picks = reattaching || (m_tool != nullptr && m_tool->pick == SheetPick::Picks &&
                                     (!m_sheetView->isPlacing() || picksWhilePlacing()));
  // What is drawn on the sheet (mitcad#5553): the Dimension tool's,
  // Centerline's and Center Mark's pick there before a view's (every pick
  // there once the first is), the line, arc, circle or point under the
  // pointer marked before the click; a drawing tool's snap there too, the
  // nearer of the view's point and the sheet's.
  const bool drawnPick =
      picks && !reattaching && picksDrawn() && (m_pickSheet || (m_toolPicks.isEmpty() && m_pickView == 0));
  // Text's and a table's place click (mitcad#5682): the point of what is
  // drawn on the sheet it would snap to, marked and named.
  const bool placeSnap = !picks && !snaps && placesOnDrawn();
  const bool drawnSnap = (snaps && snapsToDrawn()) || placeSnap;
  // Auxiliary View's straight edge before its first click (mitcad#5970):
  // marked as the Dimension tool marks what it would pick; nothing is said
  // while the pointer merely passes (the click says what to click).
  const bool edgePick =
      !reattaching && m_tool != nullptr && m_tool->pick == SheetPick::EdgeThenPlace && !m_sheetView->isPlacing();
  if (m_hoverView >= 0 && (on > 0 || drawnPick || drawnSnap) && (picks || snaps || placeSnap || edgePick) &&
      isOpen()) {
    if (m_host.modelBusy()) {
      // A job computes the model (its timers still fire while it is
      // waited for): asked once it is done (mitcad#753), the marks kept
      // meanwhile.
      if (!m_hoverWaits) {
        m_hoverWaits = true;
        m_host.whenIdle(this, [this] {
          m_hoverWaits = false;
          hoverPick();
        });
      }
      return;
    }
    std::optional<QJsonObject> sheetAnswer;
    if (drawnPick || drawnSnap) {
      sheetAnswer = askDrawn(m_hoverAt, !drawnPick);
    }
    std::optional<QJsonObject> found;
    // A view's, unless what is drawn on the sheet is picked there or the
    // picks are on the sheet; none for a place click (mitcad#5682).
    if (on > 0 && !placeSnap && !(drawnPick && (sheetAnswer || m_pickSheet))) {
      QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("sheet"), m_sheet},
                        {QStringLiteral("view"), on},
                        {QStringLiteral("at"), QJsonArray{m_hoverAt.x(), m_hoverAt.y()}}};
      if (reattaching) {
        reattachWanted(query);
      } else if (edgePick) {
        // The straight edge its click takes (straightEdgeAt).
        query.insert(QStringLiteral("want"), QStringLiteral("line"));
      } else {
        addWanted(query, toolOptions());
      }
      // An annotation tool's hover outlines the body its pick is on
      // (mitcad#1691); a line's or an arc's snap does not.
      if (picks) {
        query.insert(QStringLiteral("outline"), true);
      }
      // As Auxiliary View's click takes an edge: a straight one, not one
      // seen as a point.
      const auto straight = [](const QJsonObject& answer) {
        if (answer.value(QStringLiteral("seen")).toString() != QStringLiteral("line")) {
          return false;
        }
        for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
          const QJsonArray line = value.toObject().value(QStringLiteral("line")).toArray();
          if (line.size() == 2) {
            const QJsonArray a = line.at(0).toArray();
            const QJsonArray b = line.at(1).toArray();
            if (std::hypot(b.at(0).toDouble() - a.at(0).toDouble(), b.at(1).toDouble() - a.at(1).toDouble()) > 1e-6) {
              return true;
            }
          }
        }
        return false;
      };
      try {
        const QJsonObject answer = readModel().queryObject(query);
        if (answer.value(QStringLiteral("pick")).isObject() && (!edgePick || straight(answer))) {
          found = answer;
        }
      } catch (const std::exception&) {
        // Nothing to show: the click says why when it comes.
      }
    }
    const bool fromSheet =
        sheetAnswer && nearerSnap(found.value_or(QJsonObject()), *sheetAnswer, m_hoverAt) == 1;
    if (fromSheet) {
      // Its marks and words; no body to outline.
      const QJsonObject& answer = *sheetAnswer;
      seen = answer.value(QStringLiteral("seen")).toString();
      if (picks || placeSnap) {
        words = drawnPickWords(answer);
        outlined = QStringLiteral("sheet %1").arg(answer.value(QStringLiteral("drawn")).toString());
      }
      for (const QJsonValue& item : answer.value(QStringLiteral("items")).toArray()) {
        items.append(item);
      }
      lone = answer.contains(QStringLiteral("alone")) && !answer.value(QStringLiteral("alone")).toBool();
    } else if (found) {
      const QJsonObject& answer = *found;
      seen = answer.value(QStringLiteral("seen")).toString();
      // A centre picked on its centre mark's line (mitcad#1338).
      if (answer.value(QStringLiteral("center_line")).toBool()) {
        seen = QStringLiteral("center line");
      }
      // The body's lines first, under the pick's own marks.
      const QJsonObject outline = answer.value(QStringLiteral("outline")).toObject();
      const QJsonArray lines = outline.value(QStringLiteral("lines")).toArray();
      for (const QJsonValue& line : lines) {
        items.append(QJsonObject{{QStringLiteral("outline"), line}});
      }
      const QJsonObject pick = answer.value(QStringLiteral("pick")).toObject();
      const QString body = outline.value(QStringLiteral("body")).toString();
      if (picks) {
        words = pickWords(seen, answer, body);
        outlined = QStringLiteral("%1 (%2), %3 lines")
                       .arg(pick.value(QStringLiteral("body")).toString(), body)
                       .arg(lines.size());
      }
      for (const QJsonValue& item : answer.value(QStringLiteral("items")).toArray()) {
        items.append(item);
      }
      // A pick the Dimension tool's Auto cannot dimension alone
      // (mitcad#1361): the model says so.
      lone = answer.contains(QStringLiteral("alone")) && !answer.value(QStringLiteral("alone")).toBool();
    }
  }
  m_sheetView->setHoverMarks(items);
  m_sheetView->setHoverWords(words);
  // Line's second end near no point it snaps to (mitcad#5003), and Section
  // View's next corner (mitcad#6983): a straight edge under the pointer
  // lends its direction to the angle snap.
  const bool turnsLine = m_tool != nullptr && m_tool->id == QStringLiteral("drawing.line") &&
                         m_sheetView->placesSegmentEnd();
  const bool turnsSection = m_tool != nullptr && m_tool->id == QStringLiteral("drawing.section_view") &&
                            m_sheetView->placesSectionCorner();
  if (seen == QStringLiteral("nothing") && (turnsLine || turnsSection) && m_hoverView > 0 && isOpen() &&
      !m_host.modelBusy()) {
    hoverEdgeDirection(m_hoverView, m_hoverAt);
  }
  if (outlined != m_loggedOutline) {
    m_loggedOutline = outlined;
    // The body as the model's pick names it (F2.b0) and as the browser
    // does, for the tests (mitcad#1691).
    qDebug().noquote() << QStringLiteral("Drawing hover outline: %1").arg(outlined);
  }
  // Before the first pick of the Dimension tool's Auto (mitcad#1361): over
  // a pick that makes no dimension alone the hint says what comes after
  // it; elsewhere the tool's own.
  if (picksAuto() && m_toolPicks.isEmpty() && !m_sheetView->isPlacing()) {
    if (lone) {
      m_sheetView->setHint(tr("Click it, then a second edge, circle or corner to dimension it from"));
    } else {
      showHint();
    }
  }
  if (seen != m_loggedHover) {
    m_loggedHover = seen;
    // Where it was asked (sheet mm, the view under it; mitcad#1272: what
    // a test's pointer found).
    qDebug().noquote() << QStringLiteral("Drawing hover: %1 at %2,%3 on view %4")
                              .arg(seen)
                              .arg(m_hoverAt.x(), 0, 'f', 1)
                              .arg(m_hoverAt.y(), 0, 'f', 1)
                              .arg(m_hoverView);
  }
}

void DrawingWorkspace::addWanted(QJsonObject& query, const QHash<QString, QString>& options) const {
  // A line's or an arc's click snaps to a point (mitcad#1272); so does a
  // selected section's corner or leg dragged, as Section View's clicks do,
  // with no tool active (mitcad#3954, mitcad#4103).
  if (snapsToPoints(m_tool) || m_sheetView->draggingCutLine() || m_sheetView->draggingSketchEnd()) {
    query.insert(QStringLiteral("want"), QStringLiteral("snap"));
    // A Break's sides (mitcad#4712): the sides of the bands its parent
    // takes out first, then the view's points, then the grid while Snap
    // to Grid is on.
    if (m_tool != nullptr && m_tool->id == QStringLiteral("drawing.break")) {
      const QString direction = options.value(QStringLiteral("direction"));
      query.insert(QStringLiteral("break"), direction.isEmpty() ? QStringLiteral("horizontal") : direction);
    }
    // Line's, Arc's, Circle's and Rectangle's clicks snap to circles' and
    // arcs' quadrants too (mitcad#4685); Section View's and Break's as before.
    // So does a drawn line's or arc's end dragged (mitcad#5003).
    if ((m_tool != nullptr && drawsOutside(m_tool->pick) && !m_sheetView->draggingCutLine()) ||
        m_sheetView->draggingSketchEnd()) {
      query.insert(QStringLiteral("quadrants"), true);
    }
    return;
  }
  if (m_tool == nullptr || m_tool->annotationType == nullptr) {
    return;
  }
  const QString type = m_tool->annotationType(options);
  // A dimension whose picks choose its type picks anything (mitcad#1272).
  if (type != QStringLiteral("dimension")) {
    query.insert(QStringLiteral("type"), type);
  }
  // A dimension's second pick also finds the extreme points of circles and
  // round faces, and those along the line from its first (mitcad#1909).
  if ((type == QStringLiteral("dimension") || type == QStringLiteral("linear")) && m_pickPoints.size() == 1) {
    query.insert(QStringLiteral("from"), QJsonArray{m_pickPoints.first().x(), m_pickPoints.first().y()});
    // From a straight edge, the near and far tangent points of circles,
    // arcs and round faces along its normal too (mitcad#4285).
    if (m_firstPickEdge) {
      const auto [a, b] = *m_firstPickEdge;
      query.insert(QStringLiteral("from_edge"), QJsonArray{QJsonArray{a.x(), a.y()}, QJsonArray{b.x(), b.y()}});
    }
  }
  // Parallel to Edge or Perpendicular to Edge (mitcad#5429): the third
  // click takes a straight edge, whole, which sets the direction.
  if (dimensionTakesReference(m_tool, options) && m_pickPoints.size() == 2) {
    query.insert(QStringLiteral("want"), QStringLiteral("line"));
  }
}

QHash<QString, QString> DrawingWorkspace::toolOptions() const {
  if (m_tool == nullptr) {
    return {};
  }
  QHash<QString, QString> options = m_options.value(m_tool->id);
  // The right-click menu's direction for the dimension under way
  // (mitcad#5674), as its Type would set it.
  if (!m_placingAlong.isEmpty() && m_tool->id == QStringLiteral("drawing.dimension")) {
    options.insert(QStringLiteral("type"), m_placingAlong);
  }
  // Its Horizontal or Vertical for two rounds' sides (mitcad#7829).
  if (!m_placingAxis.isEmpty() && m_tool->id == QStringLiteral("drawing.dimension")) {
    options.insert(QLatin1String(kPlacingAxisOption), m_placingAxis);
  }
  return options;
}

bool DrawingWorkspace::picksAuto() const {
  return m_tool != nullptr && m_tool->pick == SheetPick::Picks && m_tool->pickCount != nullptr &&
         m_tool->pickCount(toolOptions()) == kAutoPicks;
}

bool DrawingWorkspace::picksWhilePlacing() const {
  return picksAuto() && m_toolPicks.size() == 1;
}

std::optional<QJsonObject> DrawingWorkspace::askPick(int view, QPointF at) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), view},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}}};
  // No tool is active while a selected section's corner or leg is dragged
  // (snapPoint, mitcad#4103): no tool's options then.
  addWanted(query, m_tool != nullptr ? toolOptions() : QHash<QString, QString>());
  try {
    return readModel().queryObject(query);
  } catch (const std::exception& e) {
    setStatus(mitcad::modelMessage(e.what()), true);
    return std::nullopt;
  }
}

QString DrawingWorkspace::pickAnswerWords(const QJsonObject& answer) const {
  // A centre picked on its centre mark's line (mitcad#1338) is a centre.
  const QString seen = answer.value(QStringLiteral("center_line")).toBool()
                           ? QStringLiteral("center line")
                           : answer.value(QStringLiteral("seen")).toString();
  const QString body = answer.value(QStringLiteral("name")).isString()
                           ? answer.value(QStringLiteral("name")).toString()
                           : answer.value(QStringLiteral("outline")).toObject().value(QStringLiteral("body")).toString();
  return pickWords(seen, answer, body);
}

QString DrawingWorkspace::sheetKey() const { return QStringLiteral("%1/%2").arg(m_drawing).arg(m_sheet); }

void DrawingWorkspace::addPick(const QJsonObject& answer, int view, QPointF at) {
  const QJsonValue pick = answer.value(QStringLiteral("pick"));
  m_pickView = view;
  m_toolPicks.append(pick);
  for (const QJsonValue& item : answer.value(QStringLiteral("items")).toArray()) {
    m_pickItems.append(item);
  }
  if (m_toolPicks.size() == 1) {
    m_firstPickItems = m_pickItems.size();
    // A straight edge's line, for the second pick's tangent points
    // (mitcad#4285); a centre picked on its mark's line is a point.
    m_firstPickEdge.reset();
    const QJsonArray line =
        answer.value(QStringLiteral("items")).toArray().at(0).toObject().value(QStringLiteral("line")).toArray();
    if (answer.value(QStringLiteral("seen")).toString() == QStringLiteral("line") &&
        !answer.value(QStringLiteral("center_line")).toBool() && line.size() == 2) {
      const QJsonArray a = line.at(0).toArray();
      const QJsonArray b = line.at(1).toArray();
      m_firstPickEdge = qMakePair(QPointF(a.at(0).toDouble(), a.at(1).toDouble()),
                                  QPointF(b.at(0).toDouble(), b.at(1).toDouble()));
    }
  }
  // Where it is on the sheet, for the preview while it is placed.
  const QJsonArray point = answer.value(QStringLiteral("at")).toArray();
  m_pickPoints.append(point.size() == 2 ? QPointF(point.at(0).toDouble(), point.at(1).toDouble()) : at);
  // And where it was clicked (mitcad#4109): the answer's point of a round
  // face seen from the side is on its axis, not on the outline clicked.
  m_pickClicks.append(at);
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  m_sheetView->setPickMarks(m_pickItems);
  // A centre picked on its centre mark's line says so (mitcad#1338).
  qDebug().noquote() << QStringLiteral("Drawing picked %1 (%2): %3")
                            .arg(answer.value(QStringLiteral("center_line")).toBool()
                                     ? QStringLiteral("center line")
                                     : answer.value(QStringLiteral("seen")).toString())
                            .arg(m_toolPicks.size())
                            .arg(compact(pick.toObject()));
}

void DrawingWorkspace::placePicks() {
  // One pick of the Dimension tool's Auto (mitcad#1272) may get a second
  // while it is placed.
  m_sheetView->startPlacing(); // its hint comes with `placing`
  m_sheetView->setPicksWhilePlacing(picksWhilePlacing());
  showPlacingPreview();
  // Two rounds' contact points and value at once (mitcad#7829), not first
  // when the pointer moves.
  if (sidedPair() && !m_pickClicks.isEmpty()) {
    snapRequested(0, m_pickClicks.last(), false);
  }
}

bool DrawingWorkspace::secondPick(QPointF at) {
  if (!picksWhilePlacing() || DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers())) {
    return false;
  }
  // The first pick on the sheet (mitcad#5553): the second is of what is
  // drawn there too.
  const std::optional<QJsonObject> answer = m_pickSheet ? askDrawn(at, false) : askPick(m_pickView, at);
  if (!answer) {
    return false;
  }
  const QJsonValue pick = answer->value(QStringLiteral("pick"));
  // Nothing there, or the same again: the click places it.
  if (!pick.isObject() || hasPick(m_toolPicks, pick)) {
    return false;
  }
  addPick(*answer, m_pickView, at);
  placePicks();
  return true;
}

std::optional<QPointF> DrawingWorkspace::snapPoint(int view, const QPointF& at) {
  // Not while a job computes the model (mitcad#753): as clicked. The job
  // preparing the picks gives way to it (mitcad#5041), and the snap goes
  // on from what that job worked out.
  // A selected section's corner or leg dragged snaps as Section View's
  // clicks do (mitcad#3954).
  // A selected drawn line's or arc's end dragged snaps as Line's clicks do
  // (mitcad#5003).
  // What is drawn on the sheet (mitcad#5553): the sheet's Line's, Arc's,
  // Circle's and Rectangle's clicks and a drawn line's end dragged snap to
  // its ends, middles, centres, quadrants and crossings too, on the sheet
  // away from every view as well; the nearer of the view's point and the
  // sheet's.
  const bool drawn = snapsToDrawn();
  if ((!snapsToPoints(m_tool) && !m_sheetView->draggingCutLine() && !m_sheetView->draggingSketchEnd()) ||
      (view <= 0 && !drawn) || !isOpen() || (m_host.modelBusy() && !m_preparing)) {
    return std::nullopt;
  }
  std::optional<QJsonObject> answer;
  if (view > 0) {
    answer = askPick(view, at);
  }
  const std::optional<QJsonObject> onSheet = drawn ? askDrawn(at, true) : std::nullopt;
  const int taken = nearerSnap(answer.value_or(QJsonObject()), onSheet.value_or(QJsonObject()), at);
  if (taken < 0) {
    return std::nullopt;
  }
  if (taken == 1) {
    answer = onSheet;
  }
  const QJsonArray point = answer->value(QStringLiteral("at")).toArray();
  const QJsonObject pick = answer->value(QStringLiteral("pick")).toObject();
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  const QPointF snapped(point.at(0).toDouble(), point.at(1).toDouble());
  if (taken == 1) {
    // A point of what is drawn on the sheet refers to nothing of the model.
    qDebug().noquote() << QStringLiteral("Drawing point snapped to %1 on the sheet at %2,%3")
                              .arg(answer->value(QStringLiteral("drawn")).toString())
                              .arg(snapped.x(), 0, 'f', 2)
                              .arg(snapped.y(), 0, 'f', 2);
    return snapped;
  }
  qDebug().noquote() << QStringLiteral("Drawing point snapped to %1").arg(compact(pick));
  // A point of the model (an edge's end, a straight edge's middle, a
  // circle's center) is what the point refers to (mitcad#3323); the foot
  // on a center line too where the pick says how far along the line it
  // lies (mitcad#5003, `along`), else not: its pick alone does not find it
  // again.
  const bool along = pick.contains(QStringLiteral("along"));
  if ((pick.contains(QStringLiteral("point")) || pick.contains(QStringLiteral("extreme")) || along) &&
      (along || !answer->value(QStringLiteral("center_line")).toBool())) {
    m_snapped.append(SnappedPoint{view, snapped, pick});
    if (m_snapped.size() > 8) {
      m_snapped.removeFirst();
    }
  }
  return snapped;
}

void DrawingWorkspace::sketchEndDragged(int id, int point, QPointF to) {
  const SheetAnnotation* a = m_sheetView->annotation(id);
  if (a == nullptr || !isOpen()) {
    return;
  }
  QVector<QPointF> points = DrawingSheetView::sketchPoints(*a);
  // The points the drag gives anew (their snap's reference) and those it
  // moves along (no reference any more).
  QList<qsizetype> snappedPoints{point};
  QList<qsizetype> movedAlong;
  const QVector<QPointF> grips = DrawingSheetView::sketchGrips(*a);
  if (points.isEmpty() && grips.size() == 5 && !a->lines.isEmpty()) {
    // A circle's grip (mitcad#5357), its points its centre and its point
    // on it twice (its start and its end), as Circle gives them.
    if (point < 0 || point >= grips.size()) {
      return;
    }
    if (point == 0) {
      // Its centre: moved, its point on it along, its radius kept.
      const QPointF on = to + (a->lines.first().p1() - grips[0]);
      points = {to, on, on};
      snappedPoints = {0};
      movedAlong = {1, 2};
    } else {
      // A quadrant: the circle about its centre through where it went.
      points = {grips[0], to, to};
      snappedPoints = {1, 2};
    }
  } else {
    if (point < 0 || point >= points.size()) {
      return;
    }
    points[point] = to;
  }
  QJsonArray given;
  for (const QPointF& p : std::as_const(points)) {
    given.append(QJsonArray{p.x(), p.y()});
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("annotation"), id},
                      {QStringLiteral("points"), given}};
  // Drawn in a view: what each point refers to, the dragged one's snap
  // (null where it snapped to nothing), the others' kept.
  if (a->view > 0) {
    const QStringList keys = points.size() == 2 ? QStringList{QStringLiteral("from_ref"), QStringLiteral("to_ref")}
                                                : QStringList{QStringLiteral("center_ref"), QStringLiteral("start_ref"),
                                                              QStringLiteral("end_ref")};
    QJsonArray refs;
    bool any = false;
    for (qsizetype i = 0; i < keys.size(); ++i) {
      QJsonValue ref(QJsonValue::Null);
      if (snappedPoints.contains(i)) {
        for (auto it = m_snapped.crbegin(); it != m_snapped.crend(); ++it) {
          if (it->view == a->view && std::hypot(it->at.x() - to.x(), it->at.y() - to.y()) < 1e-9) {
            ref = it->pick;
            break;
          }
        }
      } else if (!movedAlong.contains(i) && a->json.value(keys[i]).isObject()) {
        ref = a->json.value(keys[i]);
      }
      any = any || ref.isObject();
      refs.append(ref);
    }
    if (any) {
      command.insert(QStringLiteral("refs"), refs);
    }
  }
  m_snapped.clear();
  run(command);
}

void DrawingWorkspace::rectangleCornerDragged(int rectangle, int corner, QPointF to) {
  const QList<int> sides = m_sheetView->rectangleSides(rectangle);
  if (sides.size() != 4 || corner < 0 || corner > 3 || !isOpen()) {
    return;
  }
  // Its corners where they are drawn now, each its side's start.
  QVector<QPointF> was;
  for (const int side : sides) {
    was << m_sheetView->annotation(side)->lines.first().p1();
  }
  const QVector<QPointF> now = DrawingSheetView::rectangleCornerMoved(was, corner, to);
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("annotation"), rectangle},
                      {QStringLiteral("rectangle"), QJsonArray{QJsonArray{now[0].x(), now[0].y()},
                                                               QJsonArray{now[2].x(), now[2].y()}}}};
  // Drawn in a view: what each corner refers to, the dragged one's snap
  // (null where it snapped to nothing), one left where it was its own.
  const SheetAnnotation* first = m_sheetView->annotation(sides.first());
  if (first->view > 0) {
    QJsonArray refs;
    bool any = false;
    for (int k = 0; k < 4; ++k) {
      QJsonValue ref(QJsonValue::Null);
      if (k == corner) {
        for (auto it = m_snapped.crbegin(); it != m_snapped.crend(); ++it) {
          if (it->view == first->view && std::hypot(it->at.x() - to.x(), it->at.y() - to.y()) < 1e-9) {
            ref = it->pick;
            break;
          }
        }
      } else if (std::hypot(was[k].x() - now[k].x(), was[k].y() - now[k].y()) < 1e-9) {
        const QJsonValue kept = m_sheetView->annotation(sides[k])->json.value(QStringLiteral("from_ref"));
        if (kept.isObject()) {
          ref = kept;
        }
      }
      any = any || ref.isObject();
      refs.append(ref);
    }
    if (any) {
      command.insert(QStringLiteral("refs"), refs);
    }
  }
  m_snapped.clear();
  run(command);
}

std::optional<QLineF> DrawingWorkspace::straightEdgeAt(int view, const QPointF& at) {
  const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                          {QStringLiteral("drawing"), m_drawing},
                          {QStringLiteral("sheet"), m_sheet},
                          {QStringLiteral("view"), view},
                          {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                          {QStringLiteral("want"), QStringLiteral("line")}};
  try {
    const QJsonObject answer = readModel().queryObject(query);
    if (!answer.value(QStringLiteral("pick")).isObject() ||
        answer.value(QStringLiteral("seen")).toString() != QStringLiteral("line")) {
      return std::nullopt;
    }
    for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
      const QJsonArray line = value.toObject().value(QStringLiteral("line")).toArray();
      if (line.size() != 2) {
        continue;
      }
      const QJsonArray a = line.at(0).toArray();
      const QJsonArray b = line.at(1).toArray();
      const QLineF found(a.at(0).toDouble(), a.at(1).toDouble(), b.at(0).toDouble(), b.at(1).toDouble());
      // An edge seen as a point is no line to look square to.
      if (found.length() > 1e-6) {
        return found;
      }
    }
  } catch (const std::exception&) {
    // Nothing there: no edge.
  }
  return std::nullopt;
}

void DrawingWorkspace::hoverEdgeDirection(int view, QPointF at) {
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), view},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                    {QStringLiteral("want"), QStringLiteral("line")}};
  try {
    const QJsonObject answer = readModel().queryObject(query);
    if (!answer.value(QStringLiteral("pick")).isObject()) {
      return;
    }
    for (const QJsonValue& value : answer.value(QStringLiteral("items")).toArray()) {
      const QJsonArray line = value.toObject().value(QStringLiteral("line")).toArray();
      if (line.size() != 2) {
        continue;
      }
      const QJsonArray a = line.at(0).toArray();
      const QJsonArray b = line.at(1).toArray();
      const double dx = b.at(0).toDouble() - a.at(0).toDouble();
      const double dy = b.at(1).toDouble() - a.at(1).toDouble();
      if (std::hypot(dx, dy) > 1e-9) {
        constexpr double kDegrees = 57.29577951308232; // 180 / pi
        m_sheetView->setEdgeDirection(std::atan2(dy, dx) * kDegrees);
      }
      return;
    }
  } catch (const std::exception&) {
    // No edge to follow: the angles stay as they were.
  }
}

std::optional<QPointF> DrawingWorkspace::gridPoint(int view, QPointF at, const QString& along,
                                                   const std::optional<QPointF>& slide) {
  // Not while a job computes the model (mitcad#753): as clicked.
  if (!m_snapGrid || !isOpen() || m_host.modelBusy()) {
    return std::nullopt;
  }
  QJsonObject point{{QStringLiteral("drawing"), m_drawing}, {QStringLiteral("at"), QJsonArray{at.x(), at.y()}}};
  if (view > 0) {
    point.insert(QStringLiteral("view"), view);
  }
  if (!along.isEmpty()) {
    point.insert(QStringLiteral("along"), along);
  }
  if (slide) {
    point.insert(QStringLiteral("slide"), QJsonArray{slide->x(), slide->y()});
  }
  QJsonObject answer;
  try {
    answer = readModel().queryObject(
        {{QStringLiteral("query"), QStringLiteral("drawing_snap")}, {QStringLiteral("point"), point}});
  } catch (const std::exception&) {
    return std::nullopt;
  }
  const QJsonArray to = answer.value(QStringLiteral("at")).toArray();
  if (!answer.value(QStringLiteral("snapped")).toBool() || to.size() != 2) {
    return std::nullopt;
  }
  return QPointF(to.at(0).toDouble(), to.at(1).toDouble());
}

std::optional<QPointF> DrawingWorkspace::gridClick(int view, const QPointF& at) {
  // A drawn line's or arc's end dragged (mitcad#5003): on the grid of the
  // view it is drawn in, or the sheet's.
  if (m_snapGrid && m_sheetView->draggingSketchEnd()) {
    return gridPoint(view > 0 ? view : 0, at, QString());
  }
  if (!m_snapGrid || m_tool == nullptr) {
    return std::nullopt;
  }
  const QString& id = m_tool->id;
  if (id == QStringLiteral("drawing.line") || id == QStringLiteral("drawing.arc") ||
      id == QStringLiteral("drawing.circle") || id == QStringLiteral("drawing.rectangle")) {
    // Drawn In the View Clicked: on that view's grid, so that it keeps its
    // place on it as the view moves; On the Sheet: on the sheet's
    // (Circle's and Rectangle's too, mitcad#5357).
    const bool inView = optionValue(*m_tool, m_options.value(id), QStringLiteral("attach")) == QStringLiteral("view");
    return gridPoint(inView && view > 0 ? view : 0, at, QString());
  }
  if (id == QStringLiteral("drawing.break")) {
    if (view <= 0) {
      return std::nullopt;
    }
    // A side of a band the view's parent takes out snaps before the grid
    // (mitcad#4712), so that a view in line with it is broken at the same
    // place of the model.
    if (isOpen() && !m_host.modelBusy()) {
      if (const std::optional<QJsonObject> answer = askPick(view, at);
          answer && answer->value(QStringLiteral("seen")).toString() == QStringLiteral("break_side")) {
        const QJsonArray side = answer->value(QStringLiteral("at")).toArray();
        if (side.size() == 2) {
          return QPointF(side.at(0).toDouble(), side.at(1).toDouble());
        }
      }
    }
    return gridPoint(0, at, breakAxis());
  }
  if (id == QStringLiteral("drawing.detail_view")) {
    return gridPoint(0, at, QString());
  }
  return std::nullopt;
}

std::optional<QPointF> DrawingWorkspace::sectionGrid(const QPointF& at, const std::optional<QPointF>& slide) {
  if (!m_sheetView->draggingCutLine() &&
      (m_tool == nullptr || m_tool->id != QStringLiteral("drawing.section_view"))) {
    return std::nullopt;
  }
  return gridPoint(0, at, QString(), slide);
}

QString DrawingWorkspace::breakAxis() const {
  // A view turned a quarter has its breaks carried into its turned frame:
  // Horizontal is the sheet's x on every view.
  const QString direction = m_tool != nullptr && m_tool->id == QStringLiteral("drawing.break")
                                ? optionValue(*m_tool, toolOptions(), QStringLiteral("direction"))
                                : QStringLiteral("horizontal");
  return direction == QStringLiteral("vertical") ? QStringLiteral("y") : QStringLiteral("x");
}

bool DrawingWorkspace::pickRefused(const ToolPicks& picks, const QPointF& next) {
  if (m_tool == nullptr || picks.points.isEmpty()) {
    return false;
  }
  const QPointF first = picks.points.first();
  if (m_tool->id == QStringLiteral("drawing.break")) {
    const bool alongX = breakAxis() == QStringLiteral("x");
    if (std::abs(alongX ? next.x() - first.x() : next.y() - first.y()) > 1e-6) {
      return false;
    }
    m_host.showStatus(tr("Both sides of the band are at the same place: click the other side elsewhere."),
                      NoticeLevel::Hint);
    return true;
  }
  if (m_tool->id == QStringLiteral("drawing.detail_view")) {
    if (std::hypot(next.x() - first.x(), next.y() - first.y()) > 1e-6) {
      return false;
    }
    m_host.showStatus(tr("The edge is on the middle of the detail: click the edge elsewhere."), NoticeLevel::Hint);
    return true;
  }
  // Two points of a section's line that the grid puts at one place
  // (mitcad#6124).
  if (m_snapGrid && m_tool->id == QStringLiteral("drawing.section_view")) {
    const QPointF last = picks.points.last();
    if (std::hypot(next.x() - last.x(), next.y() - last.y()) > 1e-6) {
      return false;
    }
    m_host.showStatus(tr("The section line would have no length there: click its next point elsewhere."),
                      NoticeLevel::Hint);
    return true;
  }
  return false;
}

bool DrawingWorkspace::parentRefused(int view) {
  if (m_tool == nullptr ||
      (m_tool->id != QStringLiteral("drawing.section_view") && m_tool->id != QStringLiteral("drawing.projected_view") &&
       m_tool->id != QStringLiteral("drawing.auxiliary_view"))) {
    return false;
  }
  const SheetView* shown = m_sheetView->view(view);
  if (shown == nullptr || !showsModelSpace(shown->json)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Drawing view %1 turned down for %2: a view of the drafting")
                            .arg(view)
                            .arg(m_tool->id);
  m_host.showStatus(tr("A view of the drafting cannot be the parent of this view: use Plot to Sheet for another "
                       "area or scale."),
                    NoticeLevel::Hint);
  return true;
}

std::optional<QPointF> DrawingWorkspace::labelAnchor(int view, int letter) const {
  const SheetView* shown = m_sheetView->view(view);
  if (shown == nullptr) {
    return std::nullopt;
  }
  // As the model draws it: a label's middle of its baseline, a letter's
  // place.
  const QJsonArray anchor = letter < 0
                                ? shown->json.value(QStringLiteral("label_at")).toArray()
                                : shown->json.value(QStringLiteral("letter_at")).toArray().at(letter).toArray();
  if (anchor.size() != 2) {
    return std::nullopt;
  }
  return QPointF(anchor.at(0).toDouble(), anchor.at(1).toDouble());
}

std::optional<QPointF> DrawingWorkspace::labelSnap(int view, int letter, QPointF delta, bool freely) {
  if (!m_snapGrid || freely) {
    return std::nullopt;
  }
  const std::optional<QPointF> from = labelAnchor(view, letter);
  if (!from) {
    return std::nullopt;
  }
  const std::optional<QPointF> to = gridPoint(0, *from + delta, QString());
  if (!to) {
    return std::nullopt;
  }
  return *to - *from;
}

std::optional<double> DrawingWorkspace::arrowSnap(int view, int end, double by) {
  if (!m_snapGrid || !isOpen() || m_host.modelBusy()) {
    return std::nullopt;
  }
  const QJsonObject drag{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                         {QStringLiteral("drawing"), m_drawing},
                         {QStringLiteral("view"), view},
                         {QStringLiteral("arrow_move"), QJsonObject{{QStringLiteral("end"), end}, {QStringLiteral("by"), by}}}};
  QJsonObject answer;
  try {
    answer = readModel().queryObject(
        {{QStringLiteral("query"), QStringLiteral("drawing_snap")}, {QStringLiteral("command"), drag}});
  } catch (const std::exception&) {
    return std::nullopt;
  }
  const QJsonValue moved = answer.value(QStringLiteral("arrow_move")).toObject().value(QStringLiteral("by"));
  if (!answer.value(QStringLiteral("snapped")).toBool() || !moved.isDouble()) {
    return std::nullopt;
  }
  return moved.toDouble();
}

void DrawingWorkspace::pickRequested(int view, QPointF at) {
  // Re-attach's click (mitcad#3643).
  if (reattachPick(view, at)) {
    return;
  }
  // Convert to Projected View's (mitcad#6966).
  if (convertPick(view)) {
    return;
  }
  if (m_tool == nullptr || m_tool->pick != SheetPick::Picks) {
    return;
  }
  // While the picks are prepared, the click waits for them with the window
  // free (mitcad#5041): it made the job give way and worked out the whole
  // view on the window's thread, tens of seconds on a large assembly.
  if (waitForPrepared(view, at)) {
    return;
  }
  // The click is the pick: no hover's question comes after it.
  m_hoverTimer->stop();
  m_hoverView = -1;
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  // A line, an arc or a circle drawn on the sheet (mitcad#5553): the
  // Dimension tool's, Centerline's and Center Mark's first pick there
  // before a view's, and every other once the first is there.
  if (pickDrawn(at)) {
    return;
  }
  // Every pick of one annotation is on the view of the first.
  const int on = m_pickView != 0 ? m_pickView : view;
  // Surface Finish clicked on the sheet away from every view: a symbol of
  // the sheet there (mitcad#4170).
  if (on == 0 && m_tool->id == QStringLiteral("drawing.finish") && m_toolPicks.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing surface finish on the sheet at %1,%2")
                              .arg(at.x(), 0, 'f', 1)
                              .arg(at.y(), 0, 'f', 1);
    ToolPicks onSheet;
    onSheet.points = {at};
    picked(onSheet);
    return;
  }
  if (on == 0) {
    // A click that picks nothing is a hint, not an error (mitcad#1174);
    // the tools that take what is drawn on the sheet name it (mitcad#5553).
    m_host.showStatus(picksDrawn() ? tr("Click on a view, or on a line or a circle drawn on the sheet.")
                                   : tr("Click on a view."),
                      NoticeLevel::Hint);
    return;
  }
  // The edge that sets a dimension's direction (mitcad#5429) is one of the
  // view its picks are on.
  if (view > 0 && view != on && m_toolPicks.size() == 2 &&
      dimensionTakesReference(m_tool, toolOptions())) {
    qDebug().noquote() << QStringLiteral("Drawing pick: reference edge on another view refused");
    m_host.showStatus(tr("The edge that sets the direction is on the dimension's own view: click a straight edge "
                         "there."),
                      NoticeLevel::Hint);
    return;
  }
  // The Type Tangent Near or Tangent Far (mitcad#5674): the second click
  // takes a round's tangent point against the other pick.
  if (tangentTypePick(on, at)) {
    return;
  }
  const std::optional<QJsonObject> answer = askPick(on, at);
  // A line drawn on the sheet after a view's pick (mitcad#5682): refused
  // with why, not taken for nothing on the view.
  if (refusedMixedPick(at, answer)) {
    return;
  }
  if (!answer) {
    return;
  }
  takePick(*answer, on, at);
}

void DrawingWorkspace::takePick(const QJsonObject& answer, int on, QPointF at) {
  const QHash<QString, QString> options = toolOptions();
  const int needed = m_tool->pickCount != nullptr ? m_tool->pickCount(options) : 1;
  const QJsonValue pick = answer.value(QStringLiteral("pick"));
  // Parallel to Edge or Perpendicular to Edge (mitcad#5429): the third pick
  // is the straight edge that sets the direction, which may also be one
  // of the two measured.
  const bool reference = m_toolPicks.size() == 2 && dimensionTakesReference(m_tool, options);
  if (reference && (!pick.isObject() || answer.value(QStringLiteral("seen")).toString() != QStringLiteral("line") ||
                    answer.value(QStringLiteral("center_line")).toBool())) {
    qDebug().noquote() << QStringLiteral("Drawing pick: no straight edge for the direction at %1,%2")
                              .arg(at.x(), 0, 'f', 1)
                              .arg(at.y(), 0, 'f', 1);
    m_host.showStatus(tr("Only a straight edge sets the direction: click a straight edge of the view."),
                      NoticeLevel::Hint);
    return;
  }
  if (!pick.isObject()) {
    // Propose Welds takes one member at least (mitcad#2350), a series two
    // picks.
    const qsizetype least = m_tool->id == QStringLiteral("drawing.propose_welds") ? 1 : 2;
    if (needed == kOpenPicks && m_toolPicks.size() >= least) {
      // A free click places a series where it is.
      ToolPicks series;
      series.points = {at};
      picked(series);
      return;
    }
    qDebug().noquote() << QStringLiteral("Drawing pick: nothing at %1,%2").arg(at.x(), 0, 'f', 1).arg(at.y(), 0, 'f', 1);
    // A hint that fades, not an error (mitcad#1174). Dimension's Radius and
    // Diameter take only what is round (mitcad#4324).
    m_host.showStatus(dimensionWantsRound(m_tool, options)
                          ? tr("Nothing round there: click a circle, an arc or a rounded face.")
                          : tr("Nothing to pick there: click an edge, a circle or a corner of the view."),
                      NoticeLevel::Hint);
    return;
  }
  // The Dimension tool's same pick twice measures nothing (mitcad#1272: 0
  // mm was made); an ordinate of its origin itself is 0 by right.
  if (m_tool->id == QStringLiteral("drawing.dimension") && !reference && hasPick(m_toolPicks, pick)) {
    qDebug().noquote() << QStringLiteral("Drawing pick: picked already at %1,%2")
                              .arg(at.x(), 0, 'f', 1)
                              .arg(at.y(), 0, 'f', 1);
    m_host.showStatus(tr("Picked already: click another edge, circle or corner."), NoticeLevel::Hint);
    return;
  }
  // The side the first pick keeps, against this one (mitcad#7829).
  if (m_tool->id == QStringLiteral("drawing.dimension") && !settleFirstSide(answer)) {
    return;
  }
  addPick(answer, on, at);
  if (keepsOrigin() && m_toolPicks.size() == 1) {
    showHint(); // the origin picked: its points next (mitcad#3566)
  }
  if (m_toolPicks.size() == 2 && dimensionTakesReference(m_tool, options)) {
    showHint(); // the two measured: the edge that sets the direction next (mitcad#5429)
  }
  if (needed == kAutoPicks) {
    // The picks choose (mitcad#1272): a circle, an arc or a straight edge
    // is placed at once, a corner waits for a second pick. The model says
    // which pick makes a dimension alone (mitcad#1361: a section's cut
    // edge does, a point does not).
    const bool point = answer.value(QStringLiteral("seen")).toString() == QStringLiteral("point");
    const bool alone = answer.value(QStringLiteral("alone")).toBool(!point);
    if (m_toolPicks.size() >= 2 || alone) {
      placePicks();
    } else {
      // What to pick next, not a leader's preview.
      m_sheetView->setHint(tr("Click a second edge, circle or corner to dimension it from (Esc: start again)"));
    }
    return;
  }
  if (needed != kOpenPicks && m_toolPicks.size() >= needed) {
    if (m_tool->place) {
      placePicks();
    } else {
      picked(ToolPicks());
    }
  }
}

bool DrawingWorkspace::askAnnotationFields(const DrawingToolDef& tool, QHash<QString, QString>& options) {
  const SheetView* on = m_pickView != 0 ? m_sheetView->view(m_pickView) : nullptr;
  const QString what =
      m_pickView != 0 ? viewName(on != nullptr ? on->json : QJsonObject(), m_pickView) : tr("The sheet");
  if (tool.id == QStringLiteral("drawing.text") || tool.id == QStringLiteral("drawing.note")) {
    if (!optionValue(tool, options, QStringLiteral("text")).trimmed().isEmpty()) {
      return true;
    }
    const std::optional<QString> text = askNoteText(this, what, QString(), designParameters(m_host),
                                                    [this] { return templatePropertyNames(); });
    if (!text) {
      return false;
    }
    options.insert(QStringLiteral("text"), *text);
    return true;
  }
  if (tool.id == QStringLiteral("drawing.frame")) {
    const QStringList datums = datumLetters();
    QJsonArray characteristics;
    try {
      characteristics = readModel().queryArray(QStringLiteral("geometric_characteristics"));
    } catch (const std::exception& e) {
      setStatus(mitcad::modelMessage(e.what()), true);
      return false;
    }
    const std::optional<QJsonObject> frame =
        askFeatureControlFrame(this, characteristics, QJsonObject(), datums, what);
    if (!frame) {
      return false;
    }
    options.insert(QStringLiteral("frame"), compact(*frame));
  }
  return true;
}

QStringList DrawingWorkspace::datumLetters() const {
  // The model's datum labels and every drawing's, as the query lists them
  // (mitcad#717: the model's were left out).
  QStringList datums;
  for (const QJsonValue& letter : m_answer.value(QStringLiteral("datum_letters")).toArray()) {
    datums << letter.toString();
  }
  return datums;
}

QStringList DrawingWorkspace::templatePropertyNames() const {
  // The sheet's copy of its template, as the title block editor reads it.
  const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(m_sheet).toObject();
  QStringList names;
  for (const QJsonValue& value :
       sheet.value(QStringLiteral("template")).toObject().value(QStringLiteral("properties")).toArray()) {
    names.append(value.toObject().value(QStringLiteral("name")).toString().trimmed());
  }
  return names;
}

void DrawingWorkspace::annotationMoved(int annotation, QPointF delta) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("annotation"), annotation},
                      {QStringLiteral("move"), QJsonArray{delta.x(), delta.y()}}};
  // A dimension dragged snaps as one placed (mitcad#1173); with Shift or Alt it
  // goes where it is dropped.
  m_snapTimer->stop();
  m_snapPending = false;
  m_loggedSnap.clear();
  const SheetAnnotation* dragged = m_sheetView->annotation(annotation);
  // The drop's time to the screen (mitcad#4659): "Drawing balloon drop
  // shown in <ms> ms".
  m_sheetView->markEdit(QStringLiteral("%1 drop").arg(dragged != nullptr ? dragged->type : QStringLiteral("annotation")));
  if (dragged != nullptr && spacedType(dragged->type)) {
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    QJsonObject placed;
    if (askSnap(command, freely, &placed)) {
      command.insert(QStringLiteral("move"), placed.value(QStringLiteral("move")));
      qDebug().noquote() << QStringLiteral("Drawing dimension moved: %1").arg(placedText(placed, freely));
    }
    // Its text kept in the middle, its line on the grid (mitcad#7441).
    if (m_centersText && !freely && dragged->type == QStringLiteral("linear")) {
      command.insert(QStringLiteral("on_grid"), true);
    }
  } else if (dragged != nullptr && leaderType(dragged->type)) {
    // A note's text, a datum's square or a frame: its leader snaps to
    // 45 degrees (mitcad#1294); with Shift (or Alt) where it is dropped.
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    QJsonObject placed;
    if (askSnap(command, freely, &placed)) {
      command.insert(QStringLiteral("move"), placed.value(QStringLiteral("move")));
      const QJsonArray offset = placed.value(QStringLiteral("text_offset")).toArray();
      QString text = offset.size() == 2 ? QStringLiteral("text_offset %1,%2, ")
                                              .arg(millimetres(offset.at(0).toDouble()),
                                                   millimetres(offset.at(1).toDouble()))
                                        : QString();
      text += placed.value(QStringLiteral("snapped")).toBool()
                  ? QStringLiteral("snapped to %1 degrees")
                        .arg(placed.value(QStringLiteral("angle")).toDouble(), 0, 'f', 0)
                  : (freely ? QStringLiteral("free") : QStringLiteral("not snapped"));
      qDebug().noquote() << QStringLiteral("Drawing leader moved: %1 %2").arg(dragged->type, text);
    }
    if (dragged->type == QStringLiteral("hole_callout")) {
      m_sheetView->setDraggedCallout(placed.value(QStringLiteral("preview")).toObject());
    }
  } else if (dragged != nullptr && tableType(dragged->type)) {
    // A table: flush onto the frame or the title block within reach, the
    // drop keeping its dock (mitcad#5473); else on the grid while it is
    // on; with Shift or Alt where it is dropped. A drop off every snap
    // leaves it free.
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    QJsonObject placed;
    if (askSnap(command, freely, &placed)) {
      command.insert(QStringLiteral("move"), placed.value(QStringLiteral("move")));
      if (placed.contains(QStringLiteral("dock"))) {
        command.insert(QStringLiteral("table"),
                       QJsonObject{{QStringLiteral("dock"), placed.value(QStringLiteral("dock"))}});
      }
      qDebug().noquote() << QStringLiteral("Drawing table moved: %1 %2").arg(dragged->type, placedText(placed, freely));
    }
  } else if (dragged != nullptr && m_snapGrid) {
    // A balloon, a weld symbol, a finish symbol, a table or a text: its
    // place on the grid (mitcad#4137); with Shift or Alt where it is
    // dropped.
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    QJsonObject placed;
    if (askSnap(command, freely, &placed)) {
      command.insert(QStringLiteral("move"), placed.value(QStringLiteral("move")));
      qDebug().noquote() << QStringLiteral("Drawing annotation moved: %1 %2").arg(dragged->type, placedText(placed, freely));
      // A balloon shows where it is dropped until the sheet comes
      // (mitcad#4659), not where the last snap of the drag saw it.
      if (previewedType(dragged->type)) {
        m_sheetView->setDraggedCallout(placed.value(QStringLiteral("preview")).toObject());
      }
    }
  } else if (dragged != nullptr && previewedType(dragged->type)) {
    // A balloon off the grid goes where it is dropped (mitcad#4558); its
    // preview there until the sheet comes (mitcad#4659).
    QJsonObject placed;
    if (askSnap(command, true, &placed)) {
      m_sheetView->setDraggedCallout(placed.value(QStringLiteral("preview")).toObject());
    }
  }
  if (!run(command)) {
    m_sheetView->setDraggedCallout({});
  }
}

void DrawingWorkspace::annotationTipMoved(int annotation, QPointF delta) {
  m_snapTimer->stop();
  m_snapPending = false;
  m_loggedSnap.clear();
  QJsonObject result;
  if (!run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
            {QStringLiteral("drawing"), m_drawing},
            {QStringLiteral("annotation"), annotation},
            {QStringLiteral("slide"), QJsonArray{delta.x(), delta.y()}}},
           &result)) {
    return;
  }
  // A drag that could not move the tip says why as the sheet's hint
  // (mitcad#4333: a point pick, or the end of its edge reached).
  const QString warning = result.value(QStringLiteral("warning")).toString();
  if (!warning.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing annotation %1 tip not moved: %2")
                              .arg(annotation).arg(logname::text(warning));
    m_sheetView->setHint(mitcad::modelMessage(userText(warning)));
  }
}

void DrawingWorkspace::tableColumnResized(int annotation, const QString& column, double width) {
  // To a tenth of a millimetre, as Column Width (mm) shows it.
  const double rounded = std::round(width * 10.0) / 10.0;
  // A custom table's column by its index (mitcad#5430).
  const SheetAnnotation* shown = m_sheetView->annotation(annotation);
  if (shown != nullptr && shown->type == QStringLiteral("custom_table")) {
    run(customTableEdit(m_drawing, annotation,
                        {{QStringLiteral("columns"), QJsonArray{QJsonObject{{QStringLiteral("index"), column.toInt()},
                                                                            {QStringLiteral("width"), rounded}}}}}));
    return;
  }
  run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
       {QStringLiteral("drawing"), m_drawing},
       {QStringLiteral("annotation"), annotation},
       {QStringLiteral("table"),
        QJsonObject{{QStringLiteral("column_formats"),
                     QJsonObject{{column, QJsonObject{{QStringLiteral("width"), rounded}}}}}}}});
}

void DrawingWorkspace::noteWidthDragged(int annotation, double width) {
  // To a tenth of a millimetre, within what a note takes.
  const double rounded = std::clamp(std::round(width * 10.0) / 10.0, kNoteWidthLeast, kNoteWidthMost);
  editAnnotation(
      annotationEdit(m_drawing, annotation, QStringLiteral("text_width"), QString::number(rounded, 'f', 1)));
}

void DrawingWorkspace::deleteAnnotation(int annotation) {
  if (run({{QStringLiteral("cmd"), QStringLiteral("delete_drawing_annotation")},
           {QStringLiteral("drawing"), m_drawing},
           {QStringLiteral("annotation"), annotation}})) {
    m_sheetView->selectAnnotation(0);
  }
}

void DrawingWorkspace::addMissingBalloons(int table) {
  QJsonObject result;
  if (!run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
            {QStringLiteral("drawing"), m_drawing},
            {QStringLiteral("annotation"), table},
            {QStringLiteral("add_missing_balloons"), true}},
           &result)) {
    return;
  }
  QStringList added;
  for (const QJsonValue& id : result.value(QStringLiteral("balloons")).toArray()) {
    added << QString::number(id.toInt());
  }
  // The rows left without one, by why: their item numbers, as the table
  // and its balloons show them.
  QStringList noEdge;
  QStringList otherList;
  QStringList noRoom;
  QStringList unfilled;
  for (const QJsonValue& value : result.value(QStringLiteral("unfilled")).toArray()) {
    const QJsonObject row = value.toObject();
    const QString item = QString::number(row.value(QStringLiteral("item")).toInt());
    const QString reason = row.value(QStringLiteral("reason")).toString();
    unfilled << QStringLiteral("%1 %2").arg(item, reason);
    if (reason == QLatin1String("no_edge")) {
      noEdge << item;
    } else if (reason == QLatin1String("other_list")) {
      otherList << item;
    } else {
      noRoom << item;
    }
  }
  const QString separator = QStringLiteral(", ");
  QStringList said;
  if (!added.isEmpty()) {
    said << tr("Added %n balloon(s).", nullptr, static_cast<int>(added.size()));
  } else if (unfilled.isEmpty()) {
    said << tr("Every item of the Bill of Materials already has a balloon on its view.");
  } else {
    said << tr("No balloons added.");
  }
  if (!noEdge.isEmpty()) {
    said << tr("No balloon for %n item(s) without a straight edge in the view: %1.", nullptr,
               static_cast<int>(noEdge.size()))
                .arg(noEdge.join(separator));
  }
  if (!otherList.isEmpty()) {
    said << tr("No balloon for %n item(s) whose balloon would show the number of another Bill of Materials on "
               "this view: %1.",
               nullptr, static_cast<int>(otherList.size()))
                .arg(otherList.join(separator));
  }
  if (!noRoom.isEmpty()) {
    said << tr("No room for the balloon of %n item(s): %1.", nullptr, static_cast<int>(noRoom.size()))
                .arg(noRoom.join(separator));
  }
  const QString text = said.join(QLatin1Char(' '));
  qDebug().noquote() << QStringLiteral("Drawing missing balloons of %1: added %2; unfilled %3; said: %4")
                            .arg(table)
                            .arg(added.isEmpty() ? QStringLiteral("none") : added.join(QLatin1Char(',')),
                                 unfilled.isEmpty() ? QStringLiteral("none") : unfilled.join(separator), text);
  m_host.showStatus(text, !unfilled.isEmpty() ? NoticeLevel::Warning
                          : added.isEmpty()   ? NoticeLevel::Information
                                              : NoticeLevel::Success);
}

namespace {

// A table's kind as the TABLES group names it (mitcad#5676).
QString tableKindName(const QString& type) {
  if (type == QStringLiteral("hole_table")) {
    return DrawingWorkspace::tr("Hole Table");
  }
  if (type == QStringLiteral("bend_table")) {
    return DrawingWorkspace::tr("Bend Table");
  }
  if (type == QStringLiteral("inspection_table")) {
    return DrawingWorkspace::tr("Inspection Table");
  }
  if (type == QStringLiteral("parameter_table")) {
    return DrawingWorkspace::tr("Parameter Table");
  }
  return DrawingWorkspace::tr("Bill of Materials");
}

} // namespace

QString DrawingWorkspace::noTemplateFormatReason(const QString& type) const {
  const QJsonObject formats = m_answer.value(QStringLiteral("sheets"))
                                  .toArray()
                                  .at(m_sheet)
                                  .toObject()
                                  .value(QStringLiteral("template"))
                                  .toObject()
                                  .value(QStringLiteral("table_formats"))
                                  .toObject();
  if (formats.value(type).isObject()) {
    return {};
  }
  if (type == QStringLiteral("inspection_table")) {
    return tr("This sheet's template keeps no format for an Inspection Table: use Save Format to Template on one first.");
  }
  return tr("This sheet's template keeps no format for a %1: use Save Format to Template on one first.")
      .arg(tableKindName(type));
}

void DrawingWorkspace::saveTableFormat(int table) {
  const SheetAnnotation* shown = m_sheetView->annotation(table);
  const QString type = shown != nullptr ? shown->type : QString();
  if (!run({{QStringLiteral("cmd"), QStringLiteral("save_drawing_table_format")},
            {QStringLiteral("drawing"), m_drawing},
            {QStringLiteral("annotation"), table}})) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing table format saved to template: %1 %2").arg(table).arg(type);
  m_host.showStatus(tr("The format of this %1 is kept in the sheet's template: new ones on the sheet start with "
                       "it. Save as Template… keeps it for other drawings.")
                        .arg(tableKindName(type)),
                    NoticeLevel::Success);
}

void DrawingWorkspace::applyTableFormat(int table) {
  const SheetAnnotation* shown = m_sheetView->annotation(table);
  const QString type = shown != nullptr ? shown->type : QString();
  if (!run({{QStringLiteral("cmd"), QStringLiteral("apply_drawing_table_format")},
            {QStringLiteral("drawing"), m_drawing},
            {QStringLiteral("annotation"), table}})) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing table format applied from template: %1 %2").arg(table).arg(type);
  m_host.showStatus(tr("The %1 has the template's format.").arg(tableKindName(type)), NoticeLevel::Success);
}

QJsonObject DrawingWorkspace::centerTextEdit(int annotation) const {
  return {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
          {QStringLiteral("drawing"), m_drawing},
          {QStringLiteral("annotation"), annotation},
          {QStringLiteral("center_text"), true}};
}

void DrawingWorkspace::editAnnotation(const QJsonObject& command) {
  if (command.isEmpty()) {
    return;
  }
  afterEvent([this, command] { run(command); });
}

namespace {

// Whether a linear dimension's text is moved off the middle between its
// extension lines (mitcad#7441), along its line or across it; one drawn past
// the line's end for want of room has no place of its own.
bool textOffMiddle(const QJsonObject& json) {
  const QJsonArray offset = json.value(QStringLiteral("text_offset")).toArray();
  return offset.size() == 2 &&
         (std::abs(offset.at(0).toDouble()) > 1e-6 || std::abs(offset.at(1).toDouble()) > 1e-6);
}

// The annotations whose Re-attach offers the Dimension tool's Type
// (mitcad#5246): the dimensions that tool makes.
bool reattachRetypes(const QString& type) {
  return type == QStringLiteral("linear") || type == QStringLiteral("angle") || type == QStringLiteral("radius") ||
         type == QStringLiteral("diameter");
}

// The Type Parallel to Edge or Perpendicular to Edge (mitcad#5429): its
// third pick is the edge that sets the direction.
bool reattachByEdge(const QString& choice) {
  return choice == QStringLiteral("parallel_to_edge") || choice == QStringLiteral("perpendicular_to_edge");
}

// The annotation type of a Type chosen (not Auto): Aligned is a linear
// dimension along its picks, Parallel to Edge and Perpendicular to Edge
// along or square to an edge (mitcad#5674); Tangent Near and Tangent Far
// are measured as the Auto measures them (`dimension`: the picks choose).
QString reattachTypeOf(const QString& choice) {
  if (choice == QStringLiteral("aligned") || reattachByEdge(choice)) {
    return QStringLiteral("linear");
  }
  return dimensionTangentSide(choice).isEmpty() ? choice : QStringLiteral("dimension");
}

} // namespace

bool DrawingWorkspace::canReattach(const SheetAnnotation* shown) {
  // On a view and drawn from its picks (mitcad#4574): not a table, nor a
  // line, an arc, a text or a hatch drawn on the sheet.
  if (shown == nullptr || shown->view == 0) {
    return false;
  }
  static const QStringList kNot{QStringLiteral("parts_list"), QStringLiteral("hole_table"),
                                QStringLiteral("bend_table"), QStringLiteral("line"),
                                QStringLiteral("arc"),        QStringLiteral("text"),
                                QStringLiteral("hatch")};
  return !kNot.contains(shown->type) && !shown->json.value(QStringLiteral("picks")).toArray().isEmpty();
}

void DrawingWorkspace::startReattach(int id) {
  const SheetAnnotation* shown = m_sheetView->annotation(id);
  if (!canReattach(shown)) {
    return;
  }
  const QJsonArray picks = shown->json.value(QStringLiteral("picks")).toArray();
  const QString type = shown->type;
  const int view = shown->view;
  // A pick that names geometry a linked design no longer has first
  // (mitcad#3643); of one broken otherwise, the first its view no longer
  // finds (mitcad#4574: its design changed); else the first.
  int first = gonePick(picks);
  for (qsizetype i = 0; first < 0 && shown->broken && i < picks.size(); ++i) {
    if (pickMarks(view, picks.at(i)).isEmpty()) {
      first = static_cast<int>(i);
    }
  }
  first = std::max(first, 0);
  setTool(nullptr);
  m_reattach = id;
  m_reattachFirst = first;
  m_reattachIndex = first;
  m_reattachView = view;
  m_reattachHome = view;
  m_reattachType = type;
  m_reattachPicks = picks;
  m_reattachOwn = picks;
  m_reattachAlong = shown->json.value(QStringLiteral("along")).toString();
  // Its edge that sets the direction (mitcad#5429), kept by Enter when
  // Parallel to Edge or Perpendicular to Edge is chosen (mitcad#5674).
  m_reattachReference = shown->json.value(QStringLiteral("reference"));
  m_reattachFirstAt = QJsonArray();
  m_reattachFirstEdge = QJsonArray();
  m_reattachMade.clear();
  m_reattachPending.clear();
  // A dimension's Type starts at Auto, as a new one's (mitcad#5246).
  m_reattachChoice = reattachRetypes(type) ? QStringLiteral("auto") : QString();
  m_reattachAlone = false;
  m_reattachChanged = false;
  m_sheetView->setPick(SheetPick::Picks, false);
  if (!m_reattachChoice.isEmpty()) {
    fillPanel(); // its Type
  }
  // Its Enter and Esc go to the sheet, not to the panel's button.
  m_sheetView->setFocus(Qt::OtherFocusReason);
  qDebug().noquote() << QStringLiteral("Drawing Re-attach: annotation %1 from pick %2 of %3 on view %4")
                            .arg(id)
                            .arg(first + 1)
                            .arg(picks.size())
                            .arg(view);
  if (!m_reattachChoice.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing Re-attach type: %1").arg(m_reattachChoice);
  }
  askReattachPick();
}

void DrawingWorkspace::reattachWanted(QJsonObject& query) const {
  // What its clicks take (mitcad#5246): a dimension's Type chosen, nothing
  // for Auto (its picks choose, mitcad#1272), else its own type.
  if (m_reattachChoice.isEmpty()) {
    if (!m_reattachType.isEmpty()) {
      query.insert(QStringLiteral("type"), m_reattachType);
    }
    return;
  }
  // Tangent Near and Tangent Far pick as Auto does (mitcad#5674).
  QString type = m_reattachChoice == QStringLiteral("auto") ? QString() : reattachTypeOf(m_reattachChoice);
  if (type == QStringLiteral("dimension")) {
    type.clear();
  }
  if (!type.isEmpty()) {
    query.insert(QStringLiteral("type"), type);
  }
  // Parallel to Edge or Perpendicular to Edge (mitcad#5674): the third
  // pick is a straight edge, whole, as the tool's third click takes it.
  if (reattachAsksReference()) {
    query.insert(QStringLiteral("want"), QStringLiteral("line"));
    return;
  }
  // Auto's or Linear's second pick finds the extreme points of circles and
  // round faces along the line from its first too, as the Dimension
  // tool's (mitcad#1909), when the first was clicked.
  if ((type.isEmpty() || type == QStringLiteral("linear")) && m_reattachIndex != m_reattachFirst &&
      m_reattachFirstAt.size() == 2) {
    query.insert(QStringLiteral("from"), m_reattachFirstAt);
    // Tangent Near and Tangent Far from a straight edge: its normal
    // (mitcad#5674), as the tool's `from_edge`.
    if (!reattachTangentSide().isEmpty() && m_reattachFirstEdge.size() == 2) {
      query.insert(QStringLiteral("from_edge"), m_reattachFirstEdge);
    }
  }
}

QString DrawingWorkspace::reattachTangentSide() const {
  if (m_reattach == 0 || m_reattachIndex == m_reattachFirst) {
    return {};
  }
  return dimensionTangentSide(m_reattachChoice);
}

bool DrawingWorkspace::reattachAsksReference() const {
  return m_reattach != 0 && reattachByEdge(m_reattachChoice) && m_reattachIndex == 2;
}

bool DrawingWorkspace::reattachAsksMeasured() const {
  if (m_reattach == 0 || m_tool != nullptr || m_reattachChoice.isEmpty() || reattachAsksReference()) {
    return false;
  }
  // Auto, Linear, Aligned, Parallel to Edge, Perpendicular to Edge, Tangent
  // Near and Tangent Far; an angle, a radius or a diameter has nothing to
  // choose, as in the tool.
  const QString type = reattachTypeOf(m_reattachChoice);
  return type == QStringLiteral("auto") || type == QStringLiteral("linear") || type == QStringLiteral("dimension");
}

QJsonValue DrawingWorkspace::reattachOther() const {
  // One the view does not show has no place to measure from.
  if (m_reattachMade.size() != 1 || m_reattachMade.contains(m_reattachIndex) ||
      m_reattachMade.constBegin().value().isEmpty()) {
    return {};
  }
  return m_reattachPicks.at(m_reattachMade.constBegin().key());
}

void DrawingWorkspace::addReattachFrom(QJsonObject& query) {
  // Kept with Enter: where its view shows it, as if clicked.
  if (m_reattachFirstAt.size() != 2 && reattachOther().isObject()) {
    noteReattachKept(m_reattachMade.constBegin().key());
  }
  if (m_reattachFirstAt.size() == 2) {
    query.insert(QStringLiteral("from"), m_reattachFirstAt);
  }
  if (m_reattachFirstEdge.size() == 2) {
    query.insert(QStringLiteral("from_edge"), m_reattachFirstEdge);
  }
}

void DrawingWorkspace::noteReattachKept(int index) {
  try {
    noteReattachFirst(readModel().queryObject({{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                                               {QStringLiteral("drawing"), m_drawing},
                                               {QStringLiteral("sheet"), m_sheet},
                                               {QStringLiteral("view"), m_reattachView},
                                               {QStringLiteral("pick"), m_reattachPicks.at(index)}}));
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing pick not shown: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
}

void DrawingWorkspace::noteReattachFirst(const QJsonObject& answer) {
  m_reattachFirstAt = answer.value(QStringLiteral("at")).toArray();
  m_reattachFirstEdge = QJsonArray();
  const QJsonArray line =
      answer.value(QStringLiteral("items")).toArray().at(0).toObject().value(QStringLiteral("line")).toArray();
  if (answer.value(QStringLiteral("seen")).toString() == QStringLiteral("line") &&
      !answer.value(QStringLiteral("center_line")).toBool() && line.size() == 2) {
    m_reattachFirstEdge = line;
  }
}

bool DrawingWorkspace::reattachTangentAnswer(int view, QPointF at, const QString& side, QJsonObject& answer) {
  // A round there: its tangent point against the pick asked first.
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), view},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                    {QStringLiteral("tangent"), side}};
  reattachWanted(query);
  // Beside another round its side is kept (mitcad#7829).
  const QJsonValue asked = m_reattachPicks.at(m_reattachFirst);
  query.insert(QStringLiteral("other"), asked);
  try {
    answer = readModel().queryObject(query);
    if (answer.value(QStringLiteral("pick")).isObject()) {
      qDebug().noquote() << QStringLiteral("Drawing Re-attach: tangent %1 point for pick %2 of annotation %3")
                                .arg(side)
                                .arg(m_reattachIndex + 1)
                                .arg(m_reattach);
      return true;
    }
    // No round there: the plain pick; the round asked first takes its
    // tangent point against it.
    query.remove(QStringLiteral("tangent"));
    answer = readModel().queryObject(query);
    if (!answer.value(QStringLiteral("pick")).isObject()) {
      return true; // nothing there: the caller's hint
    }
    // A side the right-click menu gave the first stays (mitcad#7829): the
    // model finds its tangent point against this pick.
    if (!pickSide(asked).isEmpty()) {
      return true;
    }
    const QJsonObject first = tangentOfPicked(m_reattachView, asked, side, answer);
    if (!first.value(QStringLiteral("pick")).isObject()) {
      qDebug().noquote() << QStringLiteral("Drawing Re-attach: no round for the tangent of annotation %1")
                                .arg(m_reattach);
      m_host.showStatus(
          tr("Tangent Near and Tangent Far measure to a circle, an arc or a rounded face: click one."),
          NoticeLevel::Hint);
      return false;
    }
    m_reattachPicks.replace(m_reattachFirst, first.value(QStringLiteral("pick")));
    m_reattachMade.insert(m_reattachFirst, first.value(QStringLiteral("items")).toArray()); // its mark with it
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: pick %1 of annotation %2 takes its tangent %3 point")
                              .arg(m_reattachFirst + 1)
                              .arg(m_reattach)
                              .arg(side);
    return true;
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: tangent refused: %1").arg(logname::text(e.what()));
    setStatus(mitcad::modelMessage(e.what()), true);
    return false;
  }
}

void DrawingWorkspace::reattachAlone() {
  const QJsonValue first = m_reattachPicks.at(m_reattachFirst);
  const QJsonArray marks = m_reattachMade.value(m_reattachFirst);
  m_reattachPicks = QJsonArray{first};
  m_reattachFirst = 0;
  m_reattachIndex = 0;
  m_reattachMade.clear();
  m_reattachMade.insert(0, marks);
  m_reattachPending.clear(); // the others are dropped
  showReattachMarks();
  qDebug().noquote() << QStringLiteral("Drawing Re-attach: annotation %1 dimensions its first pick alone")
                            .arg(m_reattach);
  afterEvent([this] { finishReattach(); });
}

bool DrawingWorkspace::finishReattachAlone() {
  // Auto's pick asked first clicked on what it dimensions alone, the
  // second waited for (mitcad#5674, GitHub mitcad/Mitcad#1771).
  if (m_reattach == 0 || !m_reattachAlone || m_reattachIndex == m_reattachFirst || !isOpen() ||
      m_host.modelBusy()) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Drawing Re-attach: middle click on annotation %1").arg(m_reattach);
  reattachAlone();
  return true;
}

bool DrawingWorkspace::reattachTakesView(int view) const {
  if (m_reattach == 0 || view <= 0) {
    return false;
  }
  // Its own view, or another until a pick is clicked: the first click
  // there moves it (mitcad#5246).
  return view == m_reattachView || !m_reattachChanged;
}

void DrawingWorkspace::fillReattachPanel() {
  m_panelTitle->setText(tr("Re-attach %1 %2").arg(annotationName(m_reattachType)).arg(m_reattach));
  // The Dimension tool's Type (mitcad#5246): Auto first, the picks choose.
  QList<QPair<QString, QString>> choices;
  if (const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.dimension")); tool != nullptr) {
    for (const ToolOption& option : tool->options) {
      if (option.id == QStringLiteral("type")) {
        choices = option.choices;
      }
    }
  }
  // All of them (mitcad#5674): Parallel to Edge and Perpendicular to Edge
  // take a third pick, the edge that sets the direction; Tangent Near and
  // Tangent Far a round's tangent point.
  QStringList labels;
  for (const auto& choice : std::as_const(choices)) {
    labels << choice.second;
  }
  qDebug().noquote() << QStringLiteral("Drawing Re-attach types: %1").arg(labels.join(QStringLiteral(" | ")));
  QComboBox* type = comboOf(choices, m_reattachChoice);
  type->setObjectName(QStringLiteral("drawingReattachType"));
  type->setToolTip(tr("Auto: the picks choose it, as for a new dimension"));
  connect(type, &QComboBox::currentIndexChanged, this, [this, type] {
    const QString choice = type->currentData().toString();
    afterEvent([this, choice] { setReattachChoice(choice); });
  });
  m_form->addRow(tr("Type"), type);
  qDebug().noquote() << QStringLiteral("Drawing Re-attach panel Type: %1").arg(type->currentText());
}

void DrawingWorkspace::setReattachChoice(const QString& choice) {
  if (m_reattach == 0 || m_reattachChoice.isEmpty() || choice.isEmpty() || choice == m_reattachChoice) {
    return;
  }
  m_reattachChoice = choice;
  qDebug().noquote() << QStringLiteral("Drawing Re-attach type: %1").arg(choice);
  resetReattachPicks();
  // Enter and Esc to the sheet again, not to the Type.
  m_sheetView->setFocus(Qt::OtherFocusReason);
  askReattachPick();
}

void DrawingWorkspace::resetReattachPicks() {
  // Its own picks on its own view, as many as the Type takes; those
  // clicked so far dropped.
  const QString& choice = m_reattachChoice;
  const qsizetype count = choice == QStringLiteral("radius") || choice == QStringLiteral("diameter") ? 1
                          : choice.isEmpty() || choice == QStringLiteral("auto")                    ? m_reattachOwn.size()
                                                                                                     : 2;
  m_reattachView = m_reattachHome;
  m_reattachPicks = m_reattachOwn;
  m_reattachPending.clear();
  fitReattachPicks(count);
  m_reattachMade.clear();
  m_reattachChanged = false;
  m_reattachAlone = false;
  m_reattachFirstAt = QJsonArray();
  m_reattachFirstEdge = QJsonArray();
  m_reattachFirst = 0;
  m_reattachIndex = 0;
}

void DrawingWorkspace::fitReattachPicks(qsizetype count) {
  while (m_reattachPicks.size() > count) {
    m_reattachPicks.removeLast();
  }
  while (m_reattachPicks.size() < count) {
    m_reattachPicks.append(QJsonValue());
  }
  // Parallel to Edge and Perpendicular to Edge (mitcad#5674): the edge
  // that sets the direction third, its own when it has one on this view.
  if (reattachByEdge(m_reattachChoice)) {
    m_reattachPicks.append(m_reattachReference.isObject() && m_reattachView == m_reattachHome ? m_reattachReference
                                                                                              : QJsonValue());
  }
}

void DrawingWorkspace::chooseReattachDirection(const QString& along) {
  if (!reattachAsksMeasured() || !reattachByEdge(along)) {
    return;
  }
  m_reattachChoice = along;
  qDebug().noquote() << QStringLiteral("Drawing Re-attach type: %1").arg(along);
  // The two it measures between, those clicked or kept as they are, then
  // the edge; an angle's third pick and on have no place in it.
  fitReattachPicks(2);
  m_reattachPending.remove(2);
  m_reattachAlone = false;
  for (auto it = m_reattachMade.begin(); it != m_reattachMade.end();) {
    it = it.key() < 2 ? std::next(it) : m_reattachMade.erase(it);
  }
  if (m_reattachFirst >= 2) {
    m_reattachFirst = 0;
    m_reattachFirstAt = QJsonArray();
    m_reattachFirstEdge = QJsonArray();
  }
  if (m_reattachIndex >= 2) {
    m_reattachIndex = !m_reattachMade.contains(0) ? 0 : !m_reattachMade.contains(1) ? 1 : 2;
  }
  fillPanel(); // its Type
  // Enter and Esc to the sheet, as after the panel's Type.
  m_sheetView->setFocus(Qt::OtherFocusReason);
  askReattachPick();
}

void DrawingWorkspace::askReattachPick() {
  if (m_reattach == 0) {
    return;
  }
  const int count = static_cast<int>(m_reattachPicks.size());
  const QString name = annotationName(m_reattachType);
  // Nothing to keep on the view it moved to, or for a pick its Type takes
  // more (mitcad#5246): clicked, not kept.
  const bool keeps = m_reattachPicks.at(m_reattachIndex).isObject();
  // Auto's pick asked first clicked on what it dimensions alone: a click
  // away from the view's geometry dimensions it alone.
  const bool alone = m_reattachAlone && m_reattachIndex != m_reattachFirst;
  if (reattachAsksReference()) {
    // The edge that sets the direction (mitcad#5674), as the tool's third
    // click.
    m_sheetView->setHint(keeps ? tr("Re-attach %1 %2: click the edge that sets the direction (Enter: keep the "
                                    "marked one, Esc: cancel)")
                                     .arg(name)
                                     .arg(m_reattach)
                               : tr("Re-attach %1 %2: click the edge that sets the direction (Esc: cancel)")
                                     .arg(name)
                                     .arg(m_reattach));
  } else if (alone) {
    m_sheetView->setHint(keeps ? tr("Re-attach %1 %2: click a second edge, circle or corner, or away from them to "
                                    "dimension the first alone (Enter: keep the marked one, Esc: cancel)")
                                     .arg(name)
                                     .arg(m_reattach)
                               : tr("Re-attach %1 %2: click a second edge, circle or corner, or away from them to "
                                    "dimension the first alone (Esc: cancel)")
                                     .arg(name)
                                     .arg(m_reattach));
  } else if (count > 1) {
    m_sheetView->setHint(keeps ? tr("Re-attach %1 %2: click the edge, circle or corner for pick %3 of %4 "
                                    "(Enter: keep it, Esc: cancel)")
                                     .arg(name)
                                     .arg(m_reattach)
                                     .arg(m_reattachIndex + 1)
                                     .arg(count)
                               : tr("Re-attach %1 %2: click the edge, circle or corner for pick %3 of %4 (Esc: cancel)")
                                     .arg(name)
                                     .arg(m_reattach)
                                     .arg(m_reattachIndex + 1)
                                     .arg(count));
  } else {
    m_sheetView->setHint(tr("Re-attach %1 %2: click the edge, circle or corner it should use (Esc: cancel)")
                             .arg(name)
                             .arg(m_reattach));
  }
  // The pick asked for and those after it, marked where the view shows them
  // now (mitcad#7753); a broken one has no place to mark. Those made stay
  // marked (mitcad#6962); one asked again (the model refused it) is not
  // made.
  m_reattachMade.remove(m_reattachIndex);
  findReattachPending();
  const QJsonArray items = m_reattachPending.value(m_reattachIndex);
  qDebug().noquote() << QStringLiteral("Drawing Re-attach asks pick %1 of %2 of annotation %3: %4")
                            .arg(m_reattachIndex + 1)
                            .arg(count)
                            .arg(m_reattach)
                            .arg(items.isEmpty() ? QStringLiteral("not shown") : QStringLiteral("marked"));
  showReattachMarks();
}

void DrawingWorkspace::showReattachMarks() {
  QJsonArray items;
  QStringList made;
  for (auto it = m_reattachMade.constBegin(); it != m_reattachMade.constEnd(); ++it) {
    for (const QJsonValue& item : it.value()) {
      items.append(item);
    }
    made << QStringLiteral("%1%2").arg(it.key() + 1).arg(it.value().isEmpty() ? QStringLiteral(" (not shown)")
                                                                             : QString());
  }
  // Those still to be clicked or kept (mitcad#7753), as creation's hover
  // shows them (DrawingSheetView::setPickMarks): the one asked last, over
  // the others. One that waits on geometry confirmed already shows as
  // confirmed; the one asked, wider, shows round it.
  const QJsonArray confirmed = items;
  const auto addPending = [this, &items, &confirmed](int index, bool asked) {
    const QJsonArray marks = m_reattachPending.value(index);
    for (const QJsonValue& value : marks) {
      if (!asked && confirmed.contains(value)) {
        continue;
      }
      QJsonObject item = value.toObject();
      item.insert(QStringLiteral("pending"), true);
      if (asked) {
        item.insert(QStringLiteral("asked"), true);
      }
      items.append(item);
    }
    return !marks.isEmpty();
  };
  QStringList waiting;
  bool direction = false;
  for (auto it = m_reattachPending.constBegin(); it != m_reattachPending.constEnd(); ++it) {
    if (it.key() == m_reattachIndex || !addPending(it.key(), false)) {
      continue;
    }
    if (it.key() == kReattachDirection) {
      direction = true;
    } else {
      waiting << QString::number(it.key() + 1);
    }
  }
  if (direction) {
    waiting << QStringLiteral("direction");
  }
  const bool asks = m_reattachPending.contains(m_reattachIndex) && addPending(m_reattachIndex, true);
  m_sheetView->setPickMarks(items);
  qDebug().noquote() << QStringLiteral("Drawing Re-attach marks: made %1, asked %2")
                            .arg(made.isEmpty() ? QStringLiteral("none") : made.join(QStringLiteral(", ")),
                                 asks ? QString::number(m_reattachIndex + 1) : QStringLiteral("none"));
  qDebug().noquote() << QStringLiteral("Drawing Re-attach marks waiting: %1")
                            .arg(waiting.isEmpty() ? QStringLiteral("none") : waiting.join(QStringLiteral(", ")));
}

bool DrawingWorkspace::reattachKeepsReference() const {
  // As `edit_drawing_annotation` leaves a dimension's direction: another
  // type, another view and Aligned drop it; by Parallel to Edge and
  // Perpendicular to Edge it is their third pick.
  return m_reattachReference.isObject() && m_reattachView == m_reattachHome &&
         (m_reattachChoice == QStringLiteral("auto") || m_reattachChoice == QStringLiteral("linear") ||
          !dimensionTangentSide(m_reattachChoice).isEmpty());
}

void DrawingWorkspace::findReattachPending() {
  const auto keep = [this](int index, const QJsonValue& pick) {
    if (!pick.isObject()) {
      m_reattachPending.remove(index);
    } else if (!m_reattachPending.contains(index)) {
      m_reattachPending.insert(index, pickMarks(m_reattachView, pick));
    }
  };
  for (int i = 0; i < m_reattachPicks.size(); ++i) {
    keep(i, m_reattachMade.contains(i) ? QJsonValue() : m_reattachPicks.at(i));
  }
  keep(kReattachDirection, reattachKeepsReference() ? m_reattachReference : QJsonValue());
}

void DrawingWorkspace::refreshReattach() {
  if (m_reattach == 0 || m_reattachWrites) {
    return;
  }
  const SheetAnnotation* shown = m_sheetView->annotation(m_reattach);
  if (!canReattach(shown) || shown->view != m_reattachHome ||
      shown->json.value(QStringLiteral("picks")).toArray() != m_reattachOwn ||
      shown->json.value(QStringLiteral("reference")) != m_reattachReference) {
    // What it would keep is not the annotation's any more. Its marks go at
    // once, its panel after the event that drew the sheet.
    m_sheetView->setPickMarks(QJsonArray());
    afterEvent([this, id = m_reattach] {
      if (m_reattach == id) {
        endReattach();
      }
    });
    return;
  }
  for (auto it = m_reattachMade.begin(); it != m_reattachMade.end(); ++it) {
    it.value() = pickMarks(m_reattachView, m_reattachPicks.at(it.key()));
  }
  m_reattachPending.clear();
  findReattachPending();
  showReattachMarks();
}

QJsonArray DrawingWorkspace::pickMarks(int view, const QJsonValue& pick) {
  if (!pick.isObject()) {
    return {};
  }
  try {
    const QJsonObject answer =
        readModel().queryObject({{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                                    {QStringLiteral("drawing"), m_drawing},
                                    {QStringLiteral("sheet"), m_sheet},
                                    {QStringLiteral("view"), view},
                                    {QStringLiteral("pick"), pick}});
    return answer.value(QStringLiteral("items")).toArray();
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing pick not shown: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {};
}

void DrawingWorkspace::keepReattachPick() {
  if (m_reattach == 0) {
    return;
  }
  // Nothing there to keep (mitcad#5246): a pick of the view it left, or
  // one more than it had for the Type chosen; the same pick asked again.
  if (!m_reattachPicks.at(m_reattachIndex).isObject()) {
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: pick %1 of annotation %2 has nothing to keep")
                              .arg(m_reattachIndex + 1)
                              .arg(m_reattach);
    m_host.showStatus(tr("There is no pick to keep here: click an edge, a circle or a corner of the view."),
                      NoticeLevel::Hint);
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing Re-attach keeps pick %1 of annotation %2")
                            .arg(m_reattachIndex + 1)
                            .arg(m_reattach);
  // Tangent Near's or Tangent Far's pick asked first kept (mitcad#5674):
  // where its view shows it, for the second's `from` and `from_edge`, as if
  // clicked.
  if (!dimensionTangentSide(m_reattachChoice).isEmpty() && m_reattachIndex == m_reattachFirst) {
    noteReattachKept(m_reattachIndex);
  }
  // Marked on (mitcad#6962), as if clicked.
  m_reattachMade.insert(m_reattachIndex, m_reattachPending.take(m_reattachIndex));
  showReattachMarks();
  nextReattachPick();
}

void DrawingWorkspace::nextReattachPick() {
  if (m_reattach == 0) {
    return;
  }
  // In turn from the one asked first, around to the one before it; the edge
  // that sets the direction after the two it measures between, whichever of
  // them was asked first (mitcad#6962).
  const int count = static_cast<int>(m_reattachPicks.size());
  const bool byEdge = reattachByEdge(m_reattachChoice) && count == 3;
  const int measured = byEdge ? 2 : std::max(count, 1);
  int next = (m_reattachIndex + 1) % measured;
  if (byEdge && m_reattachIndex < measured && next == m_reattachFirst) {
    next = measured;
  } else if (m_reattachIndex >= measured || next == m_reattachFirst) {
    finishReattach();
    return;
  }
  m_reattachIndex = next;
  askReattachPick();
}

void DrawingWorkspace::finishReattach() {
  const int id = m_reattach;
  const QJsonArray picks = m_reattachPicks;
  const bool balloon = m_reattachType == QStringLiteral("balloon");
  const int last = m_reattachIndex;
  // A Type chosen that is not its own (mitcad#5246; Aligned for one that
  // is not), on another view, or a pick fewer (Auto's first alone).
  const QString& choice = m_reattachChoice;
  const bool typed =
      !choice.isEmpty() && choice != QStringLiteral("auto") &&
      (reattachTypeOf(choice) != m_reattachType ||
       (choice == QStringLiteral("aligned") && m_reattachAlong != QStringLiteral("aligned")) ||
       (reattachByEdge(choice) && m_reattachAlong != choice));
  const bool moved = m_reattachView != m_reattachHome;
  // Parallel to Edge and Perpendicular to Edge (mitcad#5674): the two
  // measured, then the edge.
  const bool byEdge = reattachByEdge(choice);
  const qsizetype measured = byEdge ? picks.size() - 1 : picks.size();
  const bool changed = m_reattachChanged || typed || moved || measured != m_reattachOwn.size();
  if (!changed) {
    // Every pick kept: nothing to write, no undo step.
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: annotation %1 unchanged").arg(id);
    endReattach();
    return;
  }
  // Every pick there: one not clicked yet is asked (nothing can be kept
  // of it).
  for (qsizetype i = 0; i < picks.size(); ++i) {
    if (!picks.at(i).isObject()) {
      m_reattachIndex = static_cast<int>(i);
      askReattachPick();
      return;
    }
  }
  qDebug().noquote() << QStringLiteral("Drawing Re-attach: annotation %1 picks %2").arg(id).arg(compact(picks));
  // Its picks alone, one undo step: its format, tolerance, place and texts
  // stay.
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("annotation"), id},
                      {QStringLiteral("picks"), picks}};
  // A dimension's Type (mitcad#5246): Auto, its picks choose it as a new
  // one's; the settings the type has stay.
  if (!choice.isEmpty()) {
    command.insert(QStringLiteral("type"),
                   choice == QStringLiteral("auto") ? QStringLiteral("dimension") : reattachTypeOf(choice));
    if (choice == QStringLiteral("aligned")) {
      command.insert(QStringLiteral("along"), QStringLiteral("aligned"));
    }
    // Along or square to its edge (mitcad#5674), as the tool writes it.
    if (byEdge && picks.size() == 3) {
      command.insert(QStringLiteral("picks"), QJsonArray{picks.at(0), picks.at(1)});
      command.insert(QStringLiteral("along"), choice);
      command.insert(QStringLiteral("reference"), picks.at(2));
    }
  }
  // Moved to the view its picks are on, in the same step.
  if (moved) {
    command.insert(QStringLiteral("view"), m_reattachView);
  }
  // A linear dimension's text in the middle, its line on the grid
  // (mitcad#7441); the model leaves any other as it is.
  if (m_centersText) {
    command.insert(QStringLiteral("on_grid"), true);
  }
  qDebug().noquote() << QStringLiteral("Drawing Re-attach: annotation %1 type %2 on view %3")
                            .arg(id)
                            .arg(choice.isEmpty() ? m_reattachType : choice)
                            .arg(m_reattachView);
  // Set before: the sheet may be drawn again within the command.
  m_reattachBalloon = balloon ? id : 0;
  m_reattachWrites = true;
  const bool written = run(command);
  m_reattachWrites = false;
  if (written) {
    // For UI tests (mitcad#5246): the Re-attach's own completion, after
    // the command is applied and the sheet drawn again, with what the
    // sheet now shows of the annotation. "Drawing annotations drawn" is
    // logged only when its text changes, which a re-attach keeping the
    // value does not.
    const SheetAnnotation* shown = m_sheetView->annotation(id);
    qDebug().noquote()
        << (shown == nullptr
                ? QStringLiteral("Drawing Re-attach done: annotation %1 not drawn").arg(id)
                : QStringLiteral("Drawing Re-attach done: annotation %1 %2 on view %3 = %4%5")
                      .arg(QString::number(id), shown->type, QString::number(shown->view), shown->label,
                           shown->broken ? QStringLiteral(" (broken: %1)").arg(logname::text(shown->error)) : QString()));
    endReattach();
    return;
  }
  m_reattachBalloon = 0;
  // Refused (mitcad#4574): the status bar says why (run); the last pick
  // is asked again, the others as clicked.
  if (m_reattach == id && last >= 0) {
    m_reattachIndex = last;
    askReattachPick();
  }
}

void DrawingWorkspace::sayReattachedBalloon() {
  const int id = m_reattachBalloon;
  if (id == 0) {
    return;
  }
  const SheetAnnotation* shown = m_sheetView->annotation(id);
  if (shown == nullptr) {
    return;
  }
  m_reattachBalloon = 0;
  const QString number = shown->label.trimmed();
  const bool unknown = number.isEmpty() || number == QStringLiteral("?");
  qDebug().noquote() << QStringLiteral("Drawing Re-attach: balloon %1 shows item %2")
                            .arg(id)
                            .arg(unknown ? QStringLiteral("none") : number);
  if (unknown) {
    m_host.showStatus(tr("Balloon %1 is re-attached; no Bill of Materials lists what it points at.").arg(id),
                      NoticeLevel::Warning);
  } else {
    m_host.showStatus(tr("Balloon %1 is re-attached and now shows item %2.").arg(id).arg(number),
                      NoticeLevel::Success);
  }
}

void DrawingWorkspace::endReattach() {
  if (m_reattach == 0) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing Re-attach ended: annotation %1").arg(m_reattach);
  const bool typed = !m_reattachChoice.isEmpty();
  m_reattach = 0;
  m_reattachIndex = -1;
  m_reattachView = 0;
  m_reattachType.clear();
  m_reattachPicks = QJsonArray();
  m_reattachChanged = false;
  m_reattachChoice.clear();
  m_reattachHome = 0;
  m_reattachAlong.clear();
  m_reattachOwn = QJsonArray();
  m_reattachAlone = false;
  m_reattachFirstAt = QJsonArray();
  m_reattachFirstEdge = QJsonArray();
  m_reattachReference = QJsonValue();
  m_reattachMade.clear();
  m_reattachPending.clear();
  // Its hover's marks go with it (mitcad#5246).
  m_hoverTimer->stop();
  m_hoverView = -1;
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  m_sheetView->setPickMarks(QJsonArray());
  m_sheetView->setPick(SheetPick::None, false);
  if (m_sheetView->pickMarks().isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing Re-attach marks: gone");
  }
  showHint();
  // The annotation's own panel again, not its Type.
  if (typed) {
    fillPanel();
  }
}

bool DrawingWorkspace::reattachPick(int view, QPointF at) {
  if (m_reattach == 0) {
    return false;
  }
  // The click is the pick: no hover's question comes after it.
  m_hoverTimer->stop();
  m_hoverView = -1;
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  // Auto's pick asked first dimensioned alone (mitcad#5246), as the
  // Dimension tool's placing click places one pick: the others dropped.
  const bool aloneStep = m_reattachAlone && m_reattachIndex != m_reattachFirst;
  // The edge that sets the direction (mitcad#5674) is one of the view its
  // other picks are on, as the tool's third click.
  const bool reference = reattachAsksReference();
  if (reference && view != m_reattachView) {
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: reference edge on another view refused");
    m_host.showStatus(view <= 0 ? tr("Click on a view.")
                                : tr("The edge that sets the direction is on the dimension's own view: click a "
                                     "straight edge there."),
                      NoticeLevel::Hint);
    return true;
  }
  if (!reattachTakesView(view)) {
    if (view <= 0 && aloneStep) {
      reattachAlone();
      return true;
    }
    // Off every view, or on another once a pick is clicked: its picks are
    // on one view.
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: a click on view %1 refused, its picks are on view %2")
                              .arg(view)
                              .arg(m_reattachView);
    m_host.showStatus(view <= 0 ? tr("Click on a view.") : tr("Click on the view its other picks are on."),
                      NoticeLevel::Hint);
    return true;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), view},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}}};
  reattachWanted(query);
  QJsonObject answer;
  // Tangent Near's or Tangent Far's second pick on the view of the first
  // (mitcad#5674): a round's tangent point, as the tool's.
  const QString side = view == m_reattachView ? reattachTangentSide() : QString();
  if (!side.isEmpty()) {
    if (!reattachTangentAnswer(view, at, side, answer)) {
      return true;
    }
  } else {
    try {
      answer = readModel().queryObject(query);
    } catch (const std::exception& e) {
      setStatus(mitcad::modelMessage(e.what()), true);
      return true;
    }
  }
  const QJsonValue pick = answer.value(QStringLiteral("pick"));
  if (!pick.isObject() && aloneStep && view == m_reattachView) {
    reattachAlone();
    return true;
  }
  // The edge that sets the direction: a straight edge (mitcad#5674), with
  // the tool's words.
  if (reference && (!pick.isObject() || answer.value(QStringLiteral("seen")).toString() != QStringLiteral("line") ||
                    answer.value(QStringLiteral("center_line")).toBool())) {
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: no straight edge for the direction of annotation %1")
                              .arg(m_reattach);
    m_host.showStatus(tr("Only a straight edge sets the direction: click a straight edge of the view."),
                      NoticeLevel::Hint);
    return true;
  }
  if (!pick.isObject()) {
    // Nothing its type takes there (mitcad#4574): what it takes, in words;
    // the same pick is asked again.
    const QString type = query.value(QStringLiteral("type")).toString();
    const QString why =
        type == QStringLiteral("angle")
            ? tr("An angle takes a straight edge or line there: click one of the view.")
        : type == QStringLiteral("radius") || type == QStringLiteral("diameter")
            ? tr("It takes a circle, an arc or a rounded face: click one of the view.")
            : tr("Nothing to pick there: click an edge, a circle or a corner of the view.");
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: nothing for pick %1 of annotation %2 there")
                              .arg(m_reattachIndex + 1)
                              .arg(m_reattach);
    m_host.showStatus(why, NoticeLevel::Hint);
    return true;
  }
  takeReattachPick(answer, view);
  return true;
}

void DrawingWorkspace::takeReattachPick(const QJsonObject& answer, int view) {
  if (m_reattachIndex < 0 || m_reattachIndex >= m_reattachPicks.size()) {
    return;
  }
  const QJsonValue pick = answer.value(QStringLiteral("pick"));
  // A dimension's same pick twice measures nothing (as the Dimension
  // tool's, mitcad#1272); the edge that sets the direction may be one of
  // the two measured (mitcad#5429).
  if (!m_reattachChoice.isEmpty() && !reattachAsksReference()) {
    for (qsizetype i = 0; i < m_reattachPicks.size(); ++i) {
      if (i != m_reattachIndex && hasPick(QJsonArray{m_reattachPicks.at(i)}, pick)) {
        qDebug().noquote() << QStringLiteral("Drawing Re-attach: pick %1 of annotation %2 picked already")
                                  .arg(m_reattachIndex + 1)
                                  .arg(m_reattach);
        m_host.showStatus(tr("Picked already: click another edge, circle or corner."), NoticeLevel::Hint);
        return;
      }
    }
  }
  // The first click on another view moves it there (mitcad#5246): its
  // other picks are clicked on that view, from the one after this.
  if (view != m_reattachView) {
    for (qsizetype i = 0; i < m_reattachPicks.size(); ++i) {
      m_reattachPicks.replace(i, QJsonValue());
    }
    m_reattachFirst = m_reattachIndex;
    m_reattachView = view;
    m_reattachMade.clear(); // those kept and those waiting are on the view it leaves
    m_reattachPending.clear();
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: annotation %1 moves to view %2").arg(m_reattach).arg(view);
  }
  // The asked pick replaced (mitcad#4574); the next one asked, or all
  // written after the last.
  m_reattachPicks.replace(m_reattachIndex, pick);
  m_reattachChanged = true;
  // Marked until Re-attach ends (mitcad#6962), also where it was before;
  // the mark of what it replaces goes (mitcad#7753).
  m_reattachPending.remove(m_reattachIndex);
  m_reattachMade.insert(m_reattachIndex, answer.value(QStringLiteral("items")).toArray());
  qDebug().noquote() << QStringLiteral("Drawing Re-attach pick %1 of annotation %2: %3")
                            .arg(m_reattachIndex + 1)
                            .arg(m_reattach)
                            .arg(compact(pick.toObject()));
  // A dimension's pick asked first: where it is, for its second's `from`.
  if (!m_reattachChoice.isEmpty() && m_reattachIndex == m_reattachFirst) {
    noteReattachFirst(answer); // and its straight edge (mitcad#5674)
  }
  // Auto's pick asked first (mitcad#5246), as the Dimension tool's first:
  // on what it dimensions alone, a click away from the geometry then
  // dimensions it alone; a corner waits for a second pick.
  if (m_reattachChoice == QStringLiteral("auto") && m_reattachIndex == m_reattachFirst) {
    const bool point = answer.value(QStringLiteral("seen")).toString() == QStringLiteral("point");
    m_reattachAlone = answer.value(QStringLiteral("alone")).toBool(!point);
    if (m_reattachPicks.size() == 1 && !m_reattachAlone) {
      m_reattachPicks.append(QJsonValue());
    }
    qDebug().noquote() << QStringLiteral("Drawing Re-attach: pick %1 of annotation %2 %3")
                              .arg(m_reattachIndex + 1)
                              .arg(m_reattach)
                              .arg(m_reattachAlone ? QStringLiteral("dimensions alone")
                                                   : QStringLiteral("needs a second pick"));
  }
  showReattachMarks();
  // After the click's own events: the edit refreshes the sheet.
  afterEvent([this] { nextReattachPick(); });
}

void DrawingWorkspace::reattachTo(int id, int index, const QJsonObject& pick) {
  const SheetAnnotation* shown = m_sheetView->annotation(id);
  if (shown == nullptr) {
    return;
  }
  QJsonArray picks = shown->json.value(QStringLiteral("picks")).toArray();
  if (index < 0 || index >= picks.size()) {
    return;
  }
  picks.replace(index, pick);
  qDebug().noquote() << QStringLiteral("Drawing Re-attach: annotation %1 pick %2 to %3").arg(id).arg(index).arg(compact(pick));
  // Its picks alone: its format, tolerance, place and texts stay.
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("annotation"), id},
                      {QStringLiteral("picks"), picks}};
  if (m_centersText) {
    command.insert(QStringLiteral("on_grid"), true); // as Re-attach's (mitcad#7441)
  }
  editAnnotation(command);
}

void DrawingWorkspace::fillAnnotationPanel(int id) {
  const SheetAnnotation* shown = m_sheetView->annotation(id);
  if (shown == nullptr) {
    return;
  }
  const QJsonObject json = shown->json;
  const QString type = shown->type;
  // An inspection balloon or a fiducial by its item's number, as the sheet
  // shows it (mitcad#6963).
  const bool byItem = type == QStringLiteral("inspection_balloon") || type == QStringLiteral("fiducial");
  m_panelTitle->setText(
      tr("%1 %2").arg(annotationName(type, json)).arg(byItem ? json.value(QStringLiteral("item")).toInt() : id));
  const auto named = [](QWidget* widget, const char* name) {
    widget->setObjectName(QString::fromLatin1(name));
    return widget;
  };
  const auto field = [this, id](const QString& name, const QString& value, const QJsonObject& finish) {
    editAnnotation(annotationEdit(m_drawing, id, name, value, finish));
  };
  if (shown->broken) {
    auto* why = new QLabel(shown->error);
    why->setWordWrap(true);
    setWarningStyleSheet(why); // a broken annotation is a warning (mitcad#852 S1)
    m_form->addRow(why);
  } else if (!shown->label.isEmpty()) {
    QLabel* value = panelValue(shown->label);
    value->setWordWrap(true);
    m_form->addRow(tr("Shows"), named(value, "drawingAnnotationValue"));
    if (type == QStringLiteral("notebook_page")) {
      agent::markPrivateFromAgents(value); // a heading of the page
    }
  }
  // Re-attach (mitcad#3643, mitcad#4574): every annotation on a view drawn
  // from its picks, healthy or broken, takes other picks, its settings
  // kept; for a pick that names geometry a linked design no longer has,
  // the geometry at its place among the linked part's faces is offered
  // when the update proposed it.
  if (canReattach(shown)) {
    auto* reattach = new QPushButton(tr("Re-attach…"));
    reattach->setToolTip(tr("Click the geometry it should use instead; its settings stay"));
    // After the click: starting it fills the panel again.
    connect(reattach, &QPushButton::clicked, this,
            [this, id] {
              // An open drawing sketch would take its clicks (mitcad#6820).
              afterEvent([this, id] {
                afterOpenSketch(QStringLiteral("Re-attach"), [this, id] { startReattach(id); });
              });
            });
    m_form->addRow(named(reattach, "drawingAnnotationReattach"));
    const QJsonArray picks = json.value(QStringLiteral("picks")).toArray();
    const int gone = shown->broken ? gonePick(picks) : -1;
    if (gone >= 0) {
      QJsonValue proposed;
      try {
        proposed = readModel()
                       .queryObject({{QStringLiteral("query"), QStringLiteral("reattach_proposal")},
                                     {QStringLiteral("pick"), picks.at(gone)}})
                       .value(QStringLiteral("pick"));
      } catch (const std::exception&) {
        // Nothing proposed: Re-attach… alone.
      }
      if (proposed.isObject()) {
        auto* use = new QPushButton(tr("Use Proposed"));
        use->setToolTip(tr("Re-attaches it to the geometry at the same place among the linked part's faces"));
        const QJsonObject pick = proposed.toObject();
        connect(use, &QPushButton::clicked, this, [this, id, gone, pick] { reattachTo(id, gone, pick); });
        m_form->addRow(named(use, "drawingAnnotationUseProposed"));
      }
      qDebug().noquote() << QStringLiteral("Drawing panel Re-attach: pick %1 gone, %2")
                                .arg(gone)
                                .arg(proposed.isObject() ? QStringLiteral("proposed %1").arg(compact(proposed.toObject()))
                                                         : QStringLiteral("nothing proposed"));
    }
  }
  // Hidden, or on a hidden view (mitcad#2620): chosen in the Drawings
  // card, it is not on the sheet; Show on Sheet draws it (its view) again.
  if (json.contains(QStringLiteral("shown")) && !json.value(QStringLiteral("shown")).toBool()) {
    const bool own = json.value(QStringLiteral("hidden")).toBool();
    addHiddenRow(own ? tr("Hidden: it is not on the sheet.") : tr("Its view is hidden: it is not on the sheet."),
                 own ? 0 : shown->view, own ? id : 0);
  }
  const QString what = tr("%1 %2").arg(annotationName(type, json)).arg(id);
  const bool dimension = type == QStringLiteral("linear") || type == QStringLiteral("angle") ||
                         type == QStringLiteral("radius") || type == QStringLiteral("diameter") ||
                         type == QStringLiteral("ordinate");
  // A text field that sends its text when it is left changed.
  const auto line = [this, field](const QString& name, const QString& text, const QString& label, const char* object) {
    auto* edit = new QLineEdit(text);
    connect(edit, &QLineEdit::editingFinished, this, [field, edit, name, text] {
      if (edit->text() != text) {
        field(name, edit->text(), QJsonObject());
      }
    });
    edit->setObjectName(QString::fromLatin1(object));
    m_form->addRow(label, edit);
  };
  // A box of lines for a dimension's or a hole callout's own texts
  // (mitcad#2054, mitcad#3664): Enter makes a line break, a line of its
  // own on the sheet; leaving the box, Tab too, sends its text. Text
  // Before and Text After whenever they changed, a line break alone
  // included (mitcad#2212: one at the end of Text Before or the start of
  // Text After puts their lines on lines of their own); Replace Value
  // when its words changed.
  const auto lines = [this, field, &named](const QString& name, const QString& text, const QString& label,
                                           const char* object, const QString& placeholder) {
    auto* box = new LinesEdit(text);
    box->setPlaceholderText(placeholder);
    const bool exact = name != QStringLiteral("replace");
    box->left = [field, name, text, exact](const QString& now) {
      if (exact ? now != text : now.trimmed() != text) {
        field(name, now, QJsonObject());
      }
    };
    m_form->addRow(label, named(box, object));
    return box;
  };
  // A line break logged as \n (mitcad#2212).
  const auto escaped = [](QString text) { return text.replace(QLatin1Char('\n'), QStringLiteral("\\n")); };
  if (type == QStringLiteral("linear") || type == QStringLiteral("ordinate")) {
    QList<QPair<QString, QString>> directions = {{QStringLiteral("horizontal"), tr("Horizontal")},
                                                 {QStringLiteral("vertical"), tr("Vertical")}};
    if (type == QStringLiteral("linear")) {
      directions.append({QStringLiteral("aligned"), tr("Aligned")});
    }
    // Along or square to its reference edge (mitcad#5429), only while it
    // has one: Horizontal, Vertical or Aligned drops the edge; a new one
    // is picked with the Dimension tool's Type.
    if (type == QStringLiteral("linear") && json.value(QStringLiteral("reference")).isObject()) {
      directions.append({QStringLiteral("parallel_to_edge"), tr("Parallel to Edge")});
      directions.append({QStringLiteral("perpendicular_to_edge"), tr("Perpendicular to Edge")});
    }
    QComboBox* along = comboOf(directions, json.value(QStringLiteral("along")).toString());
    connect(along, &QComboBox::currentIndexChanged, this,
            [field, along] { field(QStringLiteral("along"), along->currentData().toString(), QJsonObject()); });
    m_form->addRow(tr("Direction"), named(along, "drawingAnnotationAlong"));
  }
  if (dimension) {
    const QJsonObject format = json.value(QStringLiteral("format")).toObject();
    // Prefix (mitcad#4356, GitHub mitcad/Mitcad#1427): Auto (the kind's
    // own: Ø for a diameter, R for a radius, none for a length), Ø (a
    // length across a round face seen from the side), None, or another
    // typed; sent when chosen or when the typed text is left changed.
    if (type == QStringLiteral("linear") || type == QStringLiteral("radius") ||
        type == QStringLiteral("diameter")) {
      const QList<QPair<QString, QString>> prefixes = annotationPrefixChoices();
      const QString ownPrefix = annotationPrefixShown(format);
      QComboBox* prefix = comboOf(prefixes, ownPrefix);
      prefix->setEditable(true);
      prefix->setInsertPolicy(QComboBox::NoInsert);
      auto sent = std::make_shared<QString>(ownPrefix);
      const auto send = [field, prefixes, sent](const QString& text) {
        const QString value = annotationPrefixValue(text, prefixes);
        if (value == *sent) {
          return;
        }
        *sent = value;
        qDebug().noquote() << QStringLiteral("Drawing panel Prefix: %1")
                                  .arg(value == QStringLiteral("auto") ? value
                                       : value.isEmpty()               ? QStringLiteral("none")
                                                                       : value);
        field(QStringLiteral("prefix"), value, QJsonObject());
      };
      connect(prefix, &QComboBox::textActivated, this, send);
      QLineEdit* typed = prefix->lineEdit();
      connect(typed, &QLineEdit::editingFinished, this, [send, typed] { send(typed->text()); });
      m_form->addRow(tr("Prefix"), named(prefix, "drawingAnnotationPrefix"));
    }
    // #702's tolerance and decimals, in its dialogs.
    const QJsonValue current = json.value(QStringLiteral("tolerance"));
    auto* tolerance = new QPushButton(current.isObject() ? tr("Tolerance…") : tr("Add Tolerance…"));
    const bool angle = type == QStringLiteral("angle");
    connect(tolerance, &QPushButton::clicked, this, [this, id, current, angle, what] {
      // Lengths in the sheet's unit, the design's when it has none, as
      // the sheet writes them (mitcad#3420); kept in mm.
      const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(m_sheet).toObject();
      const QString own = sheet.value(QStringLiteral("units")).toString();
      const QString unit = angle ? QString() : own.isEmpty() ? m_host.model().lengthUnit() : own;
      const std::optional<QJsonValue> chosen = askAnnotationTolerance(this, current, angle, what, unit);
      if (chosen && *chosen != current) {
        editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("annotation"), id},
                        {QStringLiteral("tolerance"), *chosen}});
      }
    });
    m_form->addRow(tr("Tolerance"), named(tolerance, "drawingAnnotationTolerance"));
    // An outline around the value, its tolerance and its own texts
    // (mitcad#7749), whatever the inspection balloons.
    auto* outline = new QCheckBox(tr("Inspection outline"));
    outline->setChecked(json.value(QStringLiteral("inspection_outline")).toBool());
    outline->setToolTip(tr("Draws a rounded outline around the value, its tolerance and its own texts"));
    qDebug().noquote() << QStringLiteral("Drawing panel Inspection outline: %1")
                              .arg(outline->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
    connect(outline, &QCheckBox::toggled, this, [field](bool on) {
      field(QStringLiteral("inspection_outline"), on ? QStringLiteral("true") : QStringLiteral("false"), QJsonObject());
    });
    m_form->addRow(named(outline, "drawingAnnotationInspectionOutline"));
    const QJsonValue decimals = format.value(QStringLiteral("decimals"));
    auto* places = new QPushButton(decimals.isDouble() ? QString::number(decimals.toInt()) : tr("Automatic"));
    connect(places, &QPushButton::clicked, this, [this, id, decimals, what] {
      const std::optional<QJsonValue> chosen = askAnnotationDecimals(this, decimals, what);
      if (chosen && *chosen != decimals) {
        editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("annotation"), id},
                        {QStringLiteral("format"), QJsonObject{{QStringLiteral("decimals"), *chosen}}}});
      }
    });
    m_form->addRow(tr("Decimals"), named(places, "drawingAnnotationDecimals"));
    // A length's own Length Display, Fraction Precision and alternate units
    // (mitcad#5022): Drawing's first, then the three displays and the
    // units; its alternate units written after its own value.
    if (!angle) {
      const QString ownDisplay = format.value(QStringLiteral("length_display")).toString();
      QComboBox* display = comboOf(dimensionDisplayChoices(true), ownDisplay);
      display->setToolTip(tr("This dimension's own length display or unit, over the drawing's"));
      connect(display, &QComboBox::currentIndexChanged, this, [field, display, ownDisplay] {
        const QString chosen = display->currentData().toString();
        if (chosen != ownDisplay) {
          qDebug().noquote() << QStringLiteral("Drawing panel Length Display: %1")
                                    .arg(chosen.isEmpty() ? QStringLiteral("drawing's") : chosen);
          field(QStringLiteral("length_display"), chosen, QJsonObject());
        }
      });
      m_form->addRow(tr("Length Display"), named(display, "drawingAnnotationLengthDisplay"));
      const QString ownAlternate = format.value(QStringLiteral("alternate_units")).toString();
      const QString drawingAlternate = m_answer.value(QStringLiteral("alternate_units")).toString();
      const QString shownAlternate = ownAlternate.isEmpty() ? drawingAlternate : ownAlternate;
      // Fraction Precision only while the dimension writes a fraction (its
      // own display, the drawing's on an inch or foot sheet, or its
      // alternate units, its own or the drawing's): the panel keeps its rows
      // for what the dimension shows.
      const auto isFraction = [](const QString& name) {
        return name == QStringLiteral("fractional_inches") || name == QStringLiteral("feet_inches");
      };
      const QString drawingDisplay = m_answer.value(QStringLiteral("length_display")).toString();
      const bool writesFraction = isFraction(ownDisplay) || isFraction(shownAlternate) ||
                                  (ownDisplay.isEmpty() && imperialSheet() && isFraction(drawingDisplay));
      const QJsonValue ownPrecision = format.value(QStringLiteral("fraction_precision"));
      if (writesFraction || ownPrecision.isDouble()) {
        QList<QPair<QString, QString>> precisions = {{QString(), tr("Drawing's")}};
        precisions.append(fractionPrecisionChoices());
        const QString shownPrecision = ownPrecision.isDouble() ? QString::number(ownPrecision.toInt()) : QString();
        QComboBox* precision = comboOf(precisions, shownPrecision);
        precision->setToolTip(tr("The smallest fraction of an inch this dimension is rounded to"));
        connect(precision, &QComboBox::currentIndexChanged, this, [field, precision, shownPrecision] {
          const QString chosen = precision->currentData().toString();
          if (chosen != shownPrecision) {
            field(QStringLiteral("fraction_precision"), chosen, QJsonObject());
          }
        });
        m_form->addRow(tr("Fraction Precision"), named(precision, "drawingAnnotationFractionPrecision"));
      }
      // Its alternate units (mitcad#5022): Drawing's, which follows the
      // Drawing settings (mitcad#8119), Off, or its own.
      QList<QPair<QString, QString>> alternates;
      for (const auto& choice : dimensionDisplayChoices(false)) {
        if (choice.first == drawingAlternate) {
          alternates.prepend({QString(), tr("Drawing's (%1)").arg(choice.second)});
        }
      }
      if (alternates.isEmpty()) {
        alternates.append({QString(), tr("Drawing's (%1)").arg(tr("Off"))});
      }
      alternates.append({QStringLiteral("off"), tr("Off")});
      alternates.append(dimensionDisplayChoices(false));
      QComboBox* alternate = comboOf(alternates, ownAlternate);
      alternate->setToolTip(tr("Writes the length again in another unit, 12 mm / .47 in; Drawing's follows the "
                               "Drawing settings"));
      connect(alternate, &QComboBox::currentIndexChanged, this, [field, alternate, ownAlternate] {
        const QString chosen = alternate->currentData().toString();
        if (chosen != ownAlternate) {
          qDebug().noquote() << QStringLiteral("Drawing panel Alternate Units: %1")
                                    .arg(chosen.isEmpty() ? QStringLiteral("drawing's") : chosen);
          field(QStringLiteral("alternate_units"), chosen, QJsonObject());
        }
      });
      m_form->addRow(tr("Alternate Units"), named(alternate, "drawingAnnotationAlternateUnits"));
    }
    // Its own texts in boxes of lines, as a hole callout's (mitcad#3664):
    // a line break in one puts what follows on a line of its own on the
    // sheet.
    const QString before = format.value(QStringLiteral("before")).toString();
    const QString after = format.value(QStringLiteral("after")).toString();
    lines(QStringLiteral("before"), before, tr("Text Before"), "drawingAnnotationBefore", QString());
    lines(QStringLiteral("after"), after, tr("Text After"), "drawingAnnotationAfter", QString());
    // Replace Value (mitcad#1292): a text in place of the value and its
    // tolerance, the measured value as the sheet writes it its
    // placeholder; while replaced the measured value stands beside it, so
    // that a text the model has outgrown is seen. Empty: the value again.
    const QJsonValue replaceValue = format.value(QStringLiteral("replace"));
    const QString replaced = replaceValue.isString() ? replaceValue.toString() : QString();
    const QString measured = json.value(QStringLiteral("measured")).toString();
    lines(QStringLiteral("replace"), replaced, tr("Replace Value"), "drawingAnnotationReplace", measured);
    qDebug().noquote() << QStringLiteral("Drawing panel dimension texts: before %1, after %2")
                              .arg(escaped(before), escaped(after));
    if (replaceValue.isString()) {
      if (!measured.isEmpty()) {
        auto* measuredLabel = new QLabel(measured);
        measuredLabel->setWordWrap(true);
        m_form->addRow(tr("Measured"), named(measuredLabel, "drawingAnnotationMeasured"));
      }
      qDebug().noquote() << QStringLiteral("Drawing panel Replace Value: %1, measured %2 beside it")
                                .arg(escaped(replaced), measured);
    } else {
      qDebug().noquote() << QStringLiteral("Drawing panel Replace Value: empty, placeholder %1").arg(measured);
    }
  }
  // A hole callout's own texts (mitcad#2054), as a dimension's: before and
  // after the hole's lines, and in place of them, the hole's lines as they
  // are now its placeholder and, while replaced, beside it. Each a box of
  // lines: a line break makes a line of its own on the sheet.
  if (type == QStringLiteral("hole_callout")) {
    // The circle its holes lie on (mitcad#6706): a line of its own with
    // the circle's diameter, the holes' spacing on it; off, with why, where
    // the holes lie on none or are not evenly spaced.
    const QJsonObject circle = json.value(QStringLiteral("hole_circle")).toObject();
    const auto box = [this, &json, &field, &named](const QString& name, bool possible, const QString& label,
                                                   const QString& tip, const QString& reason, const char* object) {
      auto* check = new QCheckBox(label);
      check->setChecked(possible && json.value(name).toBool());
      check->setEnabled(possible);
      check->setToolTip(possible ? tip : reason);
      connect(check, &QCheckBox::toggled, this, [field, name](bool on) {
        field(name, on ? QStringLiteral("true") : QStringLiteral("false"), QJsonObject());
      });
      m_form->addRow(named(check, object));
      return !possible          ? QStringLiteral("unavailable")
             : check->isChecked() ? QStringLiteral("on")
                                  : QStringLiteral("off");
    };
    const QString pitchCircle = box(QStringLiteral("pitch_circle"), !circle.isEmpty(), tr("Pitch Circle"),
                                    tr("Adds a line with the diameter of the circle the holes are on"),
                                    tr("Needs three or more holes on one circle"), "drawingAnnotationPitchCircle");
    const QString spacing =
        box(QStringLiteral("angular_spacing"), circle.value(QStringLiteral("angle")).isDouble(), tr("Angular Spacing"),
            tr("Adds EQSP for holes evenly spaced all the way round, else the angle between them"),
            tr("Needs three or more holes evenly spaced on one circle"), "drawingAnnotationAngularSpacing");
    const QJsonObject format = json.value(QStringLiteral("format")).toObject();
    const QString measured = json.value(QStringLiteral("measured")).toString();
    lines(QStringLiteral("before"), format.value(QStringLiteral("before")).toString(), tr("Text Before"),
          "drawingAnnotationBefore", QString());
    lines(QStringLiteral("after"), format.value(QStringLiteral("after")).toString(), tr("Text After"),
          "drawingAnnotationAfter", QString());
    const QJsonValue replaceValue = format.value(QStringLiteral("replace"));
    const QString replaced = replaceValue.isString() ? replaceValue.toString() : QString();
    // Its placeholders are filled from the hole on every draw (mitcad#6706).
    lines(QStringLiteral("replace"), replaced, tr("Replace Value"), "drawingAnnotationReplace", measured)
        ->setToolTip(tr("Your own lines; <quantity>, <hole_specification>, <pcd> and <angle> are filled from the holes"));
    // Those left as typed, each named: unknown ones, then those the holes
    // have no value for.
    const auto listed = [&json](const QString& key) {
      QStringList names;
      for (const QJsonValue& name : json.value(key).toArray()) {
        names << name.toString();
      }
      return names.join(QStringLiteral(", "));
    };
    const QString unknown = listed(QStringLiteral("unknown_placeholders"));
    const QString missing = listed(QStringLiteral("missing_placeholders"));
    const auto leftAsTyped = [this, &named](const QString& text, const char* object) {
      auto* why = new QLabel;
      why->setTextFormat(Qt::PlainText);
      why->setText(text);
      why->setWordWrap(true);
      setWarningStyleSheet(why);
      m_form->addRow(named(why, object));
    };
    if (!unknown.isEmpty()) {
      leftAsTyped(tr("Not a placeholder MitCad knows: %1").arg(unknown), "drawingAnnotationUnknownPlaceholders");
    }
    if (!missing.isEmpty()) {
      leftAsTyped(tr("These holes have no value for %1").arg(missing), "drawingAnnotationMissingPlaceholders");
    }
    if (replaceValue.isString() && !measured.isEmpty()) {
      auto* measuredLabel = new QLabel(measured);
      measuredLabel->setWordWrap(true);
      m_form->addRow(tr("Measured"), named(measuredLabel, "drawingAnnotationMeasured"));
    }
    qDebug().noquote() << QStringLiteral("Drawing panel hole callout: before %1, after %2, replace %3, measured %4")
                              .arg(escaped(format.value(QStringLiteral("before")).toString()),
                                   escaped(format.value(QStringLiteral("after")).toString()),
                                   replaceValue.isString() ? replaced : QStringLiteral("none"),
                                   QString(measured).replace(QLatin1Char('\n'), QStringLiteral(" / ")));
    qDebug().noquote() << QStringLiteral("Drawing panel hole circle: Pitch Circle %1, Angular Spacing %2, unknown %3, no value %4")
                              .arg(pitchCircle, spacing, unknown.isEmpty() ? QStringLiteral("none") : unknown,
                                   missing.isEmpty() ? QStringLiteral("none") : missing);
  }
  if (type == QStringLiteral("note") || type == QStringLiteral("text")) {
    auto* change = new QPushButton(tr("Text…"));
    connect(change, &QPushButton::clicked, this, [this, id] { editNoteText(id); });
    m_form->addRow(tr("Text"), named(change, "drawingAnnotationText"));
    // Its Bold, Italic and Underline (mitcad#5430); Normal sends null.
    m_form->addRow(tr("Style"),
                   textStyleChecks(json.value(QStringLiteral("style")).toObject(),
                                   QStringLiteral("drawingAnnotationStyle"), [this, id](const QJsonValue& style) {
                                     qDebug().noquote() << QStringLiteral("Drawing annotation %1 style: %2")
                                                               .arg(id)
                                                               .arg(textStyleWords(style.toObject()));
                                     editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                                                     {QStringLiteral("drawing"), m_drawing},
                                                     {QStringLiteral("annotation"), id},
                                                     {QStringLiteral("style"), style}});
                                   }));
    // A note's Width and Alignment (mitcad#8119): its lines broken between
    // words to a width in the drawing's Paper Units, typed here or dragged
    // on its text's edge (noteWidthDragged), and where they stand in it.
    if (type == QStringLiteral("note")) {
      const QString paper = shownPaperUnit();
      const QJsonValue ownWidth = json.value(QStringLiteral("text_width"));
      const QString shownWidth = ownWidth.isDouble() ? paperLengthText(ownWidth.toDouble(), paper) : QString();
      auto* width = new QLineEdit(shownWidth);
      width->setPlaceholderText(tr("Auto"));
      width->setToolTip(tr("Lines longer than this wrap; empty: as wide as the text. Or drag the selected note's "
                           "outer edge"));
      connect(width, &QLineEdit::editingFinished, this, [this, field, width, shownWidth, paper] {
        const QString text = width->text().trimmed();
        if (text == shownWidth) {
          return;
        }
        QString number;
        if (!text.isEmpty()) {
          const std::optional<double> millimetres = paperLengthMillimetres(text, paper);
          if (!millimetres) {
            setStatus(tr("A width is a length (%1), not %2.").arg(paper, text), true);
            width->setText(shownWidth);
            return;
          }
          number = paperMillimetreValue(paperLengthWithin(*millimetres, kNoteWidthLeast, kNoteWidthMost, paper));
          if (annotationEdit(m_drawing, 0, QStringLiteral("text_width"), number).isEmpty()) {
            setStatus(tr("A note's width is %1 to %2.")
                          .arg(paperLengthCaption(kNoteWidthLeast, paper), paperLengthCaption(kNoteWidthMost, paper)),
                      true);
            width->setText(shownWidth);
            return;
          }
        }
        field(QStringLiteral("text_width"), number, QJsonObject());
      });
      m_form->addRow(tr("Width (%1)").arg(paper), named(width, "drawingAnnotationTextWidth"));
      const QString ownAlign = json.value(QStringLiteral("text_align")).toString();
      QComboBox* align = comboOf({{QString(), tr("Auto")},
                                  {QStringLiteral("left"), tr("Left")},
                                  {QStringLiteral("center"), tr("Center")},
                                  {QStringLiteral("right"), tr("Right")}},
                                 ownAlign);
      align->setToolTip(tr("Where the lines stand in the note's width; Auto is the side of the leader"));
      connect(align, &QComboBox::currentIndexChanged, this, [field, align, ownAlign] {
        const QString chosen = align->currentData().toString();
        if (chosen != ownAlign) {
          field(QStringLiteral("text_align"), chosen, QJsonObject());
        }
      });
      m_form->addRow(tr("Alignment"), named(align, "drawingAnnotationTextAlign"));
      qDebug().noquote() << QStringLiteral("Drawing panel note: width %1, alignment %2")
                                .arg(shownWidth.isEmpty() ? QStringLiteral("auto") : shownWidth,
                                     ownAlign.isEmpty() ? QStringLiteral("auto") : ownAlign);
    }
  }
  if (type == QStringLiteral("custom_table")) {
    fillCustomTablePanel(id, json);
  }
  if (type == QStringLiteral("notebook_page")) {
    fillNotebookPagePanel(id, json);
  }
  if (type == QStringLiteral("datum")) {
    line(QStringLiteral("letter"), json.value(QStringLiteral("letter")).toString(), tr("Letter"),
         "drawingAnnotationLetter");
    // Its terminator (mitcad#1296): its own, else a dot on a face picked
    // face on and a triangle on an edge.
    const QJsonObject firstPick = json.value(QStringLiteral("picks")).toArray().at(0).toObject();
    const QString byPick =
        firstPick.contains(QStringLiteral("on_face")) ? QStringLiteral("dot") : QStringLiteral("triangle");
    QComboBox* terminator = comboOf({{QStringLiteral("triangle"), tr("Triangle")}, {QStringLiteral("dot"), tr("Dot")}},
                                    json.value(QStringLiteral("terminator")).toString(byPick));
    connect(terminator, &QComboBox::currentIndexChanged, this, [field, terminator] {
      field(QStringLiteral("terminator"), terminator->currentData().toString(), QJsonObject());
    });
    m_form->addRow(tr("Terminator"), named(terminator, "drawingAnnotationTerminator"));
  }
  if (type == QStringLiteral("frame")) {
    const QJsonObject current = json.value(QStringLiteral("frame")).toObject();
    auto* change = new QPushButton(tr("Tolerance…"));
    connect(change, &QPushButton::clicked, this, [this, id, current, what] {
      QJsonArray characteristics;
      try {
        characteristics = readModel().queryArray(QStringLiteral("geometric_characteristics"));
      } catch (const std::exception& e) {
        setStatus(mitcad::modelMessage(e.what()), true);
        return;
      }
      const std::optional<QJsonObject> chosen =
          askFeatureControlFrame(this, characteristics, current, datumLetters(), what);
      if (chosen && *chosen != current) {
        editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("annotation"), id},
                        {QStringLiteral("frame"), *chosen}});
      }
    });
    m_form->addRow(tr("Tolerance"), named(change, "drawingAnnotationFrame"));
  }
  if (type == QStringLiteral("finish")) {
    const QJsonObject finish = json.value(QStringLiteral("finish")).toObject();
    QComboBox* process = comboOf({{QStringLiteral("any"), tr("Any Process")},
                                  {QStringLiteral("removal"), tr("Material Removed")},
                                  {QStringLiteral("no_removal"), tr("No Material Removed")}},
                                 finish.value(QStringLiteral("process")).toString(QStringLiteral("any")));
    connect(process, &QComboBox::currentIndexChanged, this, [field, process, finish] {
      field(QStringLiteral("process"), process->currentData().toString(), finish);
    });
    m_form->addRow(tr("Surface"), named(process, "drawingAnnotationProcess"));
    const QString requirement = finish.value(QStringLiteral("text")).toString();
    auto* text = new QLineEdit(requirement);
    connect(text, &QLineEdit::editingFinished, this, [field, text, requirement, finish] {
      if (text->text() != requirement) {
        field(QStringLiteral("finish_text"), text->text(), finish);
      }
    });
    m_form->addRow(tr("Requirement"), named(text, "drawingAnnotationRequirement"));
    // Its turn in degrees (mitcad#4170): empty is Auto, square to its edge
    // on the side away from the material (upright on the sheet).
    const QJsonValue turn = finish.value(QStringLiteral("rotation"));
    const QString rotation = turn.isDouble() ? QString::number(turn.toDouble(), 'g', 10) : QString();
    auto* degrees = new QLineEdit(rotation);
    degrees->setPlaceholderText(tr("Auto"));
    connect(degrees, &QLineEdit::editingFinished, this, [this, field, degrees, rotation, finish] {
      if (degrees->text().trimmed() == rotation) {
        return;
      }
      const QJsonObject command = annotationEdit(m_drawing, 0, QStringLiteral("finish_rotation"), degrees->text(), finish);
      if (command.isEmpty()) {
        setStatus(tr("A rotation is a number of degrees, at most 360 either way."), true);
        return;
      }
      field(QStringLiteral("finish_rotation"), degrees->text(), finish);
    });
    m_form->addRow(tr("Rotation (°)"), named(degrees, "drawingAnnotationRotation"));
    qDebug().noquote() << QStringLiteral("Drawing panel surface finish: rotation %1, stands %2")
                              .arg(rotation.isEmpty() ? QStringLiteral("auto") : rotation,
                                   finish.value(QStringLiteral("stand")).toString(QStringLiteral("upright")));
  }
  if (type == QStringLiteral("weld")) {
    // Its welds by the Weld Symbol tool's fields (mitcad#2350): the symbols
    // from icons first, then their values; each change sent as the whole
    // symbol, a proposal's joint kept with it.
    const QJsonObject weld = json.value(QStringLiteral("weld")).toObject();
    const QHash<QString, QString> shownFields = weldFields(weld);
    qDebug().noquote() << QStringLiteral("Drawing panel weld symbol: arrow side %1, size %2, other side %3, tail %4")
                              .arg(shownFields.value(QStringLiteral("arrow_symbol")),
                                   shownFields.value(QStringLiteral("size")),
                                   shownFields.value(QStringLiteral("other_symbol")),
                                   shownFields.value(QStringLiteral("tail")));
    const auto send = [this, id, weld](const QString& name, const QString& value) {
      const QJsonObject changed = weldEdit(weld, name, value);
      if (changed.isEmpty()) {
        setStatus(tr("A weld's size, length, pitch or count is a number more than 0, not %1.").arg(value), true);
        return;
      }
      if (changed != weld) {
        editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("annotation"), id},
                        {QStringLiteral("weld"), changed}});
      }
    };
    if (const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.weld"))) {
      for (const ToolOption& option : tool->options) {
        const QString optionId = option.id;
        const QString value = shownFields.value(optionId);
        QWidget* widget = nullptr;
        switch (option.kind) {
        case ToolOption::Kind::Choice: {
          QComboBox* combo = comboOf(option.choices, value);
          connect(combo, &QComboBox::currentIndexChanged, this,
                  [send, combo, optionId] { send(optionId, combo->currentData().toString()); });
          widget = combo;
          break;
        }
        case ToolOption::Kind::Check: {
          auto* check = new QCheckBox;
          check->setChecked(value == QStringLiteral("true"));
          connect(check, &QCheckBox::toggled, this, [send, optionId](bool on) {
            send(optionId, on ? QStringLiteral("true") : QStringLiteral("false"));
          });
          widget = check;
          break;
        }
        case ToolOption::Kind::Text: {
          auto* edit = new QLineEdit(value);
          connect(edit, &QLineEdit::editingFinished, this, [send, edit, optionId, value] {
            if (edit->text() != value) {
              send(optionId, edit->text());
            }
          });
          widget = edit;
          break;
        }
        case ToolOption::Kind::Icons:
          widget = iconChoices(option, value, [send, optionId](const QString& chosen) { send(optionId, chosen); });
          break;
        }
        widget->setObjectName(QStringLiteral("drawingAnnotationWeld_") + optionId);
        addOptionRow(m_form, option.label, widget);
      }
    }
  }
  if (type == QStringLiteral("edge_break")) {
    // Its type of edge and sizes by the Edge Break Symbol tool's fields
    // (mitcad#3793); each change sent as the whole requirement.
    const QJsonObject edge = json.value(QStringLiteral("edge_break")).toObject();
    const QHash<QString, QString> shownFields = edgeBreakFields(edge);
    qDebug().noquote() << QStringLiteral("Drawing panel edge break symbol: %1, size %2, second size %3")
                              .arg(shownFields.value(QStringLiteral("deviation")),
                                   shownFields.value(QStringLiteral("size")),
                                   shownFields.value(QStringLiteral("second_size")));
    const auto send = [this, id, edge](const QString& name, const QString& value) {
      const QJsonObject changed = edgeBreakEdit(edge, name, value);
      if (changed.isEmpty()) {
        setStatus(tr("An edge break symbol's size is a number more than 0."), true);
        return;
      }
      if (changed != edge) {
        editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("annotation"), id},
                        {QStringLiteral("edge_break"), changed}});
      }
    };
    if (const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.edge_break"))) {
      for (const ToolOption& option : tool->options) {
        const QString optionId = option.id;
        const QString value = shownFields.value(optionId);
        QWidget* widget = nullptr;
        if (option.kind == ToolOption::Kind::Choice) {
          QComboBox* combo = comboOf(option.choices, value);
          connect(combo, &QComboBox::currentIndexChanged, this,
                  [send, combo, optionId] { send(optionId, combo->currentData().toString()); });
          widget = combo;
        } else {
          auto* edit = new QLineEdit(value);
          connect(edit, &QLineEdit::editingFinished, this, [send, edit, optionId, value] {
            if (edit->text() != value) {
              send(optionId, edit->text());
            }
          });
          widget = edit;
        }
        widget->setObjectName(QStringLiteral("drawingAnnotationEdgeBreak_") + optionId);
        m_form->addRow(option.label, widget);
      }
    }
  }
  if (tableType(type)) {
    fillTablePanel(id, json);
  }
  if (type == QStringLiteral("inspection_balloon")) {
    fillInspectionBalloonPanel(id, json);
  }
  // A line's or an arc's width and pattern (mitcad#1447; one Line pen
  // since mitcad#729): the query gives both for every line and arc.
  if (type == QStringLiteral("line") || type == QStringLiteral("arc")) {
    const QString shownWidth = json.value(QStringLiteral("width")).toString(QStringLiteral("thin"));
    const QString shownPattern = json.value(QStringLiteral("pattern")).toString(QStringLiteral("continuous"));
    qDebug().noquote() << QStringLiteral("Drawing panel Width: %1, Pattern: %2").arg(shownWidth, shownPattern);
    QComboBox* width = comboOf(widthChoices(), shownWidth);
    connect(width, &QComboBox::currentIndexChanged, this,
            [field, width] { field(QStringLiteral("width"), width->currentData().toString(), QJsonObject()); });
    m_form->addRow(tr("Width"), named(width, "drawingAnnotationWidth"));
    QComboBox* pattern = comboOf(patternChoices(), shownPattern);
    connect(pattern, &QComboBox::currentIndexChanged, this, [field, pattern] {
      field(QStringLiteral("pattern"), pattern->currentData().toString(), QJsonObject());
    });
    m_form->addRow(tr("Pattern"), named(pattern, "drawingAnnotationPattern"));
  }
  // A hatch's angle and spacing (mitcad#3323), as the Hatch tool sets them.
  if (type == QStringLiteral("hatch")) {
    const QString shownAngle = QString::number(json.value(QStringLiteral("angle")).toInt(45));
    QComboBox* angle = comboOf(hatchAngleChoices(), shownAngle);
    connect(angle, &QComboBox::currentIndexChanged, this,
            [field, angle] { field(QStringLiteral("angle"), angle->currentData().toString(), QJsonObject()); });
    m_form->addRow(tr("Angle"), named(angle, "drawingAnnotationAngle"));
    const QJsonValue spacing = json.value(QStringLiteral("spacing"));
    line(QStringLiteral("spacing"), spacing.isDouble() ? QString::number(spacing.toDouble(), 'g', 6) : QString(),
         tr("Spacing (mm)"), "drawingAnnotationSpacing");
  }
  // An edge extension of one edge: how far it runs on (mitcad#729).
  if (type == QStringLiteral("edge_extension") && json.value(QStringLiteral("picks")).toArray().size() == 1) {
    const QJsonValue reach = json.value(QStringLiteral("line_offset"));
    line(QStringLiteral("length"), reach.isDouble() ? QString::number(reach.toDouble(), 'g', 6) : QString(),
         tr("Length (mm)"), "drawingAnnotationLength");
  }
  // A linear's, a diameter's or an angle's arrows (mitcad#4120): Auto
  // (outside, pointing in, where they have no room inside), Inside or
  // Outside; Auto sends null.
  if (type == QStringLiteral("linear") || type == QStringLiteral("diameter") || type == QStringLiteral("angle")) {
    const QString shownArrows = json.value(QStringLiteral("arrows")).toString();
    qDebug().noquote() << QStringLiteral("Drawing panel Arrows: %1")
                              .arg(shownArrows.isEmpty() ? QStringLiteral("auto") : shownArrows);
    QComboBox* arrows = comboOf({{QString(), tr("Auto")},
                                 {QStringLiteral("inside"), tr("Inside")},
                                 {QStringLiteral("outside"), tr("Outside")}},
                                shownArrows);
    arrows->setToolTip(tr("Auto puts the arrows outside where they have no room inside"));
    connect(arrows, &QComboBox::currentIndexChanged, this, [this, id, arrows, shownArrows] {
      const QString chosen = arrows->currentData().toString();
      if (chosen != shownArrows) {
        editAnnotation(
            {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
             {QStringLiteral("drawing"), m_drawing},
             {QStringLiteral("annotation"), id},
             {QStringLiteral("arrows"), chosen.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen)}});
      }
    });
    m_form->addRow(tr("Arrows"), named(arrows, "drawingAnnotationArrows"));
  }
  // A linear's, a diameter's or a side-on radius's Ends (mitcad#5481):
  // Both, or the one end drawn, named by where it lies on the sheet; the
  // other's arrow and extension line hidden. Both sends null.
  const QList<QPair<QString, QString>> ends = endChoices(json);
  if (!ends.isEmpty()) {
    const QString hidden = json.value(QStringLiteral("hide_end")).toString();
    QString shownLabel = ends.first().second;
    for (const auto& [value, label] : ends) {
      if (value == hidden) {
        shownLabel = label;
      }
    }
    qDebug().noquote() << QStringLiteral("Drawing panel Ends: %1").arg(shownLabel);
    QComboBox* endsBox = comboOf(ends, hidden);
    endsBox->setToolTip(tr("Which ends have an arrow and an extension line"));
    connect(endsBox, &QComboBox::currentIndexChanged, this, [this, id, endsBox, hidden] {
      const QString chosen = endsBox->currentData().toString();
      if (chosen != hidden) {
        setHiddenEnd(id, chosen);
      }
    });
    m_form->addRow(tr("Ends"), named(endsBox, "drawingAnnotationEnds"));
  }
  // Center Text (mitcad#7441): a linear dimension's text back in the middle
  // between its extension lines, its line on the grid while Center Dimension
  // Text is on; one undo step.
  if (type == QStringLiteral("linear")) {
    const bool off = textOffMiddle(json);
    auto* center = new QPushButton(tr("Center Text"));
    center->setEnabled(off);
    center->setToolTip(off ? tr("Puts the text back in the middle between the extension lines")
                           : tr("The text is already in the middle"));
    qDebug().noquote() << QStringLiteral("Drawing panel Center Text: %1")
                              .arg(off ? QStringLiteral("enabled") : QStringLiteral("disabled"));
    connect(center, &QPushButton::clicked, this, [this, id] { editAnnotation(centerTextEdit(id)); });
    m_form->addRow(named(center, "drawingAnnotationCenterText"));
  }
  // Its own letters' height over the drawing's (mitcad#729): what writes.
  const bool writes =type != QStringLiteral("line") && type != QStringLiteral("arc") &&
                      type != QStringLiteral("hatch") && type != QStringLiteral("center_mark") &&
                      type != QStringLiteral("centerline") && type != QStringLiteral("center_pattern") &&
                      type != QStringLiteral("edge_extension");
  if (writes) {
    const QJsonValue own = json.value(QStringLiteral("height"));
    const QString shownHeight = own.isDouble() ? QString::number(own.toDouble(), 'g', 6) : QString();
    auto* height = new QLineEdit(shownHeight);
    const double drawingHeight = m_answer.value(QStringLiteral("text_height")).toDouble(3.5);
    height->setPlaceholderText(tr("Drawing's (%1)").arg(QString::number(drawingHeight, 'g', 6)));
    height->setToolTip(tr("Its own letters' height; empty follows Text Height in the Drawing settings"));
    connect(height, &QLineEdit::editingFinished, this, [this, field, height, shownHeight] {
      const QString text = height->text().trimmed();
      if (text == shownHeight) {
        return;
      }
      QString number;
      if (!text.isEmpty() && !parsePlainNumber(text, &number)) {
        setStatus(tr("A text height is a size in millimeters, not %1.").arg(text), true);
        height->setText(shownHeight);
        return;
      }
      field(QStringLiteral("height"), number, QJsonObject());
    });
    m_form->addRow(tr("Text Height (mm)"), named(height, "drawingAnnotationHeight"));
  }
  // Its own color (mitcad#3188): Auto, the sheet's ink, or a drafting color
  // for its lines, arrows and texts on the sheet and in the files; texts,
  // symbols, balloons and tables too (mitcad#5680), as the model says.
  if (takesColor(json)) {
    const QString shownColor = json.value(QStringLiteral("color")).toString();
    qDebug().noquote() << QStringLiteral("Drawing panel Color: %1")
                              .arg(shownColor.isEmpty() ? QStringLiteral("auto") : shownColor);
    QComboBox* color = colorCombo(m_sheetView->annotationColors(), shownColor, false);
    connect(color, &QComboBox::currentIndexChanged, this, [this, id, color, shownColor] {
      const QString chosen = color->currentData().toString();
      if (chosen != shownColor) {
        editAnnotation(colorEdit(m_drawing, id, chosen));
      }
    });
    m_form->addRow(tr("Color"), named(color, "drawingAnnotationColor"));
  }
  // Its texts' color apart from its lines (mitcad#5680): Same as Color (the
  // default), Auto (the sheet's ink) or a drafting color; a table's cells'
  // texts, its grid in Color.
  if (takesTextColor(json)) {
    const QString shownText = json.value(QStringLiteral("text_color")).toString();
    qDebug().noquote() << QStringLiteral("Drawing panel Text Color: %1")
                              .arg(shownText.isEmpty() ? QStringLiteral("same") : shownText);
    QComboBox* textColor = colorCombo(m_sheetView->annotationColors(), shownText, false, true);
    connect(textColor, &QComboBox::currentIndexChanged, this, [this, id, textColor, shownText] {
      const QString chosen = textColor->currentData().toString();
      if (chosen != shownText) {
        editAnnotation(colorEdit(m_drawing, id, chosen, QStringLiteral("text_color")));
      }
    });
    m_form->addRow(tr("Text Color"), named(textColor, "drawingAnnotationTextColor"));
  }
  // A center mark's or a centerline's ends and pattern (mitcad#3466).
  if (type == QStringLiteral("center_mark") || type == QStringLiteral("centerline")) {
    fillCenterLinePanel(id, json, type == QStringLiteral("center_mark") && shown->lines.size() >= 4);
  }
  auto* remove = new QPushButton(tr("Delete"));
  connect(remove, &QPushButton::clicked, this,
          [this, id] { afterEvent([this, id] { deleteAnnotation(id); }); });
  m_form->addRow(QString(), named(remove, "drawingAnnotationDelete"));
}

void DrawingWorkspace::fillCenterLinePanel(int id, const QJsonObject& json, bool cross) {
  // Each end's offset from where it would end, paper mm, signed: a cross's
  // four arms on the sheet's axes, a line's or an arc's two ends; Link
  // Ends moves the opposite end with it; Pattern Auto is the drawing's.
  const QJsonObject reach = json.value(QStringLiteral("reach")).toObject();
  const QString pattern = json.value(QStringLiteral("pattern")).toString();
  const auto edit = [this, id](const QString& field, const QJsonValue& value) {
    editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("annotation"), id},
                    {field, value}});
  };
  struct End {
    const char* key;
    const char* label;
    const char* object;
  };
  static const End kCross[] = {
      {"left", QT_TR_NOOP("Left Offset (mm)"), "drawingAnnotationLeftOffset"},
      {"right", QT_TR_NOOP("Right Offset (mm)"), "drawingAnnotationRightOffset"},
      {"top", QT_TR_NOOP("Top Offset (mm)"), "drawingAnnotationTopOffset"},
      {"bottom", QT_TR_NOOP("Bottom Offset (mm)"), "drawingAnnotationBottomOffset"}};
  static const End kLine[] = {{"start", QT_TR_NOOP("Start Offset (mm)"), "drawingAnnotationStartOffset"},
                              {"end", QT_TR_NOOP("End Offset (mm)"), "drawingAnnotationEndOffset"}};
  const auto addEnd = [this, &reach, &edit](const End& end) {
    const QString key = QString::fromLatin1(end.key);
    const QString shownValue = QString::number(reach.value(key).toDouble(), 'g', 6);
    auto* offset = new QLineEdit(shownValue);
    offset->setObjectName(QString::fromLatin1(end.object));
    offset->setToolTip(tr("How far this end runs on beyond its default end, or stops short of it when negative"));
    connect(offset, &QLineEdit::editingFinished, this, [this, edit, offset, key, shownValue] {
      const QString text = offset->text().trimmed();
      if (text == shownValue) {
        return;
      }
      // Empty: where it would end.
      double value = 0.0;
      if (!text.isEmpty()) {
        const std::optional<double> parsed = parsePlainNumber(text);
        if (!parsed) {
          setStatus(tr("An offset is a length in millimeters, not %1.").arg(text), true);
          offset->setText(shownValue);
          return;
        }
        value = *parsed;
      }
      edit(QStringLiteral("reach"), QJsonObject{{key, value}});
    });
    m_form->addRow(tr(end.label), offset);
  };
  if (cross) {
    for (const End& end : kCross) {
      addEnd(end);
    }
  } else {
    for (const End& end : kLine) {
      addEnd(end);
    }
  }
  // A switch with its own label, on a row of its own (mitcad#5885).
  auto* linked = new QCheckBox(tr("Link Ends"));
  linked->setObjectName(QStringLiteral("drawingAnnotationLinkEnds"));
  linked->setChecked(reach.value(QStringLiteral("linked")).toBool());
  linked->setToolTip(tr("An edit of one end moves the opposite end by as much"));
  connect(linked, &QCheckBox::toggled, this,
          [edit](bool on) { edit(QStringLiteral("reach"), QJsonObject{{QStringLiteral("linked"), on}}); });
  m_form->addRow(linked);
  QList<QPair<QString, QString>> patterns{{QString(), tr("Auto")}};
  patterns.append(patternChoices());
  QComboBox* patternBox = comboOf(patterns, pattern);
  patternBox->setObjectName(QStringLiteral("drawingAnnotationPattern"));
  connect(patternBox, &QComboBox::currentIndexChanged, this, [edit, patternBox, pattern] {
    const QString chosen = patternBox->currentData().toString();
    if (chosen != pattern) {
      edit(QStringLiteral("pattern"), chosen.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen));
    }
  });
  m_form->addRow(tr("Pattern"), patternBox);
  // Back to the drawing's settings: every end where it always ended and
  // Pattern Auto, in one undo step.
  auto* defaults = new QPushButton(tr("Use Drawing Settings"));
  defaults->setObjectName(QStringLiteral("drawingAnnotationCenterDefaults"));
  defaults->setEnabled(!reach.isEmpty() || !pattern.isEmpty());
  defaults->setToolTip(defaults->isEnabled() ? tr("Set every end and the pattern back to the drawing's")
                                             : tr("It already follows the drawing's settings"));
  connect(defaults, &QPushButton::clicked, this, [this, id] {
    editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("annotation"), id},
                    {QStringLiteral("reach"), QJsonValue(QJsonValue::Null)},
                    {QStringLiteral("pattern"), QJsonValue(QJsonValue::Null)}});
  });
  m_form->addRow(QString(), defaults);
}

void DrawingWorkspace::fillTablePanel(int id, const QJsonObject& json) {
  const bool holes = json.value(QStringLiteral("type")).toString() == QStringLiteral("hole_table");
  // A bend table (mitcad#3124): its columns, sort and title only.
  const bool bends = json.value(QStringLiteral("type")).toString() == QStringLiteral("bend_table");
  // An inspection table (mitcad#6963): its own columns and its sign-off row
  // too.
  const bool inspection = json.value(QStringLiteral("type")).toString() == QStringLiteral("inspection_table");
  // A Parameter Table (mitcad#8220): which parameters it lists, first.
  const bool parameters = json.value(QStringLiteral("type")).toString() == QStringLiteral("parameter_table");
  const bool parts = !holes && !bends && !inspection && !parameters;
  if (parameters) {
    fillParameterTableRows(id, json);
  }
  const QJsonObject table = json.value(QStringLiteral("table")).toObject();
  const auto field = [this, id](const QString& name, const QString& value) {
    editAnnotation(annotationEdit(m_drawing, id, name, value));
  };
  QStringList shown;
  for (const QJsonValue& column : json.value(QStringLiteral("columns")).toArray()) {
    shown << column.toString();
  }
  // What it can show: its type's own columns (and a parts list's property
  // columns), each a check box, in that order.
  QList<QPair<QString, QString>> available;
  for (const QJsonValue& value : json.value(QStringLiteral("available")).toArray()) {
    const QJsonObject column = value.toObject();
    available.append({column.value(QStringLiteral("column")).toString(), column.value(QStringLiteral("header")).toString()});
  }
  // Where a parts list's Part Number and Description come from
  // (mitcad#2138): the component's own rows of Property Sets.
  const QString identityHint = tr("Set Part number and Description in a component's Property Sets… (its Browser menu).");
  bool first = true;
  for (const QPair<QString, QString>& entry : std::as_const(available)) {
    auto* box = new QCheckBox(entry.second);
    box->setObjectName(QStringLiteral("drawingTableColumn_") + entry.first);
    box->setChecked(shown.contains(entry.first));
    if (parts && (entry.first == QStringLiteral("part_number") || entry.first == QStringLiteral("description"))) {
      box->setToolTip(identityHint);
    }
    const QString key = entry.first;
    connect(box, &QCheckBox::toggled, this, [this, id, shown, key, box](bool on) {
      // The shown columns keep their order; one shown again goes last
      // (mitcad#4704).
      QStringList next = shown;
      next.removeAll(key);
      if (on) {
        next << key;
      }
      if (next.isEmpty()) {
        const QSignalBlocker block(box);
        box->setChecked(true);
        setStatus(tr("A table shows one column at least."), true);
        return;
      }
      editAnnotation(tableColumnsEdit(m_drawing, id, next));
    });
    m_form->addRow(first ? tr("Columns") : QString(), box);
    first = false;
  }
  if (parts) {
    // The hint while a shown Part Number or Description cell is empty;
    // none once every one is filled.
    QStringList empty;
    for (const QJsonValue& column : json.value(QStringLiteral("empty_columns")).toArray()) {
      empty << column.toString();
    }
    if (!empty.isEmpty()) {
      auto* hint = new QLabel(identityHint);
      hint->setObjectName(QStringLiteral("drawingTableIdentityHint"));
      hint->setWordWrap(true);
      setRoleStyleSheet(hint, ColorRole::InfoText);
      m_form->addRow(QString(), hint);
    }
    qDebug().noquote() << QStringLiteral("Drawing table hint: %1")
                              .arg(empty.isEmpty() ? QStringLiteral("none")
                                                   : logname::text(QStringLiteral("%1 (empty %2)")
                                                         .arg(identityHint, empty.join(QStringLiteral(", ")))));
  }
  if (parts) {
    // Property columns of the components (`Key` or `Set/Key`): the
    // columns that are not the list's own.
    const QStringList listOwn = {QStringLiteral("item"),        QStringLiteral("quantity"),
                                 QStringLiteral("name"),        QStringLiteral("part_number"),
                                 QStringLiteral("description"), QStringLiteral("material")};
    QStringList properties;
    for (const QString& column : std::as_const(shown)) {
      if (!listOwn.contains(column)) {
        properties << column;
      }
    }
    auto* more = new QLineEdit(properties.join(QStringLiteral(", ")));
    more->setObjectName(QStringLiteral("drawingTableMoreColumns"));
    more->setPlaceholderText(tr("Property names"));
    const QString before = more->text();
    connect(more, &QLineEdit::editingFinished, this, [field, more, shown, listOwn, before] {
      if (more->text() == before) {
        return;
      }
      QStringList typed;
      for (const QString& key : more->text().split(QLatin1Char(','), Qt::SkipEmptyParts)) {
        if (!key.trimmed().isEmpty() && !typed.contains(key.trimmed())) {
          typed << key.trimmed();
        }
      }
      // The columns that stay keep their order (mitcad#4704: the list's
      // own and the property columns mixed as Column Order left them); a
      // property column typed anew goes last.
      QStringList next;
      for (const QString& column : shown) {
        if (listOwn.contains(column) || typed.contains(column)) {
          next << column;
        }
      }
      for (const QString& key : std::as_const(typed)) {
        if (!next.contains(key)) {
          next << key;
        }
      }
      field(QStringLiteral("columns"), next.join(QLatin1Char(',')));
    });
    m_form->addRow(tr("More Columns"), more);
  }
  if (inspection) {
    fillInspectionTableRows(id, json);
  }
  fillTableColumnsPanel(id, json, shown);
  // The sort: by a column, either way.
  QComboBox* sort = comboOf(available, json.value(QStringLiteral("sort")).toString());
  sort->setObjectName(QStringLiteral("drawingTableSort"));
  connect(sort, &QComboBox::currentIndexChanged, this,
          [field, sort] { field(QStringLiteral("sort"), sort->currentData().toString()); });
  m_form->addRow(tr("Sort By"), sort);
  // The table's switches carry their own labels (mitcad#5885).
  auto* descending = new QCheckBox(tr("Descending"));
  descending->setObjectName(QStringLiteral("drawingTableDescending"));
  descending->setChecked(table.value(QStringLiteral("descending")).toBool());
  connect(descending, &QCheckBox::toggled, this, [field](bool on) {
    field(QStringLiteral("descending"), on ? QStringLiteral("true") : QStringLiteral("false"));
  });
  m_form->addRow(descending);
  if (holes) {
    // Its origin: a point of the model it was given, or one of its own.
    const bool hasPick = !json.value(QStringLiteral("picks")).toArray().isEmpty();
    QList<QPair<QString, QString>> origins = {{QStringLiteral("corner"), tr("Lower Left Corner")},
                                              {QStringLiteral("model"), tr("Component Origin")}};
    if (hasPick) {
      origins.append({QStringLiteral("pick"), tr("A Point of the Design")});
    }
    QComboBox* origin = comboOf(origins, hasPick ? QStringLiteral("pick")
                                                 : table.value(QStringLiteral("origin")).toString(QStringLiteral("corner")));
    origin->setObjectName(QStringLiteral("drawingTableOrigin"));
    connect(origin, &QComboBox::currentIndexChanged, this, [this, id, origin] {
      const QString value = origin->currentData().toString();
      if (value == QStringLiteral("pick")) {
        return;
      }
      // Its own origin: the point given goes.
      editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("annotation"), id},
                      {QStringLiteral("picks"), QJsonArray()},
                      {QStringLiteral("table"), QJsonObject{{QStringLiteral("origin"), value}}}});
    });
    m_form->addRow(tr("Origin"), origin);
    QComboBox* tags =
        comboOf({{QStringLiteral("by_size"), tr("By Size")}, {QStringLiteral("numbers"), tr("Numbers")}},
                table.value(QStringLiteral("tags")).toString(QStringLiteral("by_size")));
    tags->setObjectName(QStringLiteral("drawingTableTags"));
    connect(tags, &QComboBox::currentIndexChanged, this,
            [field, tags] { field(QStringLiteral("tags"), tags->currentData().toString()); });
    m_form->addRow(tr("Tags"), tags);
  } else if (parts) {
    QComboBox* levels =
        comboOf({{QStringLiteral("top"), tr("First Level")}, {QStringLiteral("parts"), tr("Components Only")}},
                table.value(QStringLiteral("levels")).toString(QStringLiteral("top")));
    levels->setObjectName(QStringLiteral("drawingTableLevels"));
    connect(levels, &QComboBox::currentIndexChanged, this,
            [field, levels] { field(QStringLiteral("levels"), levels->currentData().toString()); });
    m_form->addRow(tr("Rows"), levels);
    auto* group = new QCheckBox(tr("Group identical parts"));
    group->setObjectName(QStringLiteral("drawingTableGroupIdentical"));
    group->setChecked(table.value(QStringLiteral("group_identical")).toBool());
    connect(group, &QCheckBox::toggled, this, [field](bool checked) {
      field(QStringLiteral("group_identical"), checked ? QStringLiteral("true") : QStringLiteral("false"));
    });
    m_form->addRow(group);
  }
  // The title as the sheet shows it, its type's own included (mitcad#5427):
  // what the field holds is what the sheet shows, and a cleared field
  // leaves the table without a title (`""`, so it needs no placeholder).
  // Its own title typed again is left out (`null`), so that it follows the
  // drawing's unit again.
  const QString title =
      json.value(QStringLiteral("shown_title")).toString(table.value(QStringLiteral("title")).toString());
  const QString ownTitle = json.value(QStringLiteral("default_title")).toString();
  auto* heading = new QLineEdit(title);
  heading->setObjectName(QStringLiteral("drawingTableTitle"));
  connect(heading, &QLineEdit::editingFinished, this, [this, id, heading, title, ownTitle] {
    const QString text = heading->text().trimmed();
    if (text == title) {
      return;
    }
    const bool own = !ownTitle.isEmpty() && text == ownTitle;
    qDebug().noquote() << QStringLiteral("Drawing table %1 title %2")
                              .arg(QString::number(id), text.isEmpty() ? QStringLiteral("none")
                                                        : own          ? QStringLiteral("its own")
                                                                       : text);
    editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("annotation"), id},
                    {QStringLiteral("table"),
                     QJsonObject{{QStringLiteral("title"), own ? QJsonValue(QJsonValue::Null) : QJsonValue(text)}}}});
  });
  m_form->addRow(tr("Title"), heading);
  fillTableHeaderPanel(id, table);
}

void DrawingWorkspace::fillTableHeaderPanel(int id, const QJsonObject& table) {
  // Where the header row lies (mitcad#5247): Top, the table hanging from
  // its place, or Bottom, the table growing upward from it (on a title
  // block); the model keeps the grid's lower left corner where it is.
  const QString side = table.value(QStringLiteral("header_row")).toString(QStringLiteral("top"));
  QComboBox* headerRow =
      comboOf({{QStringLiteral("top"), tr("Top")}, {QStringLiteral("bottom"), tr("Bottom")}}, side);
  headerRow->setObjectName(QStringLiteral("drawingTableHeaderRow"));
  headerRow->setToolTip(tr("Bottom: the header under the rows, the table growing upward"));
  connect(headerRow, &QComboBox::currentIndexChanged, this, [this, id, headerRow, side] {
    const QString chosen = headerRow->currentData().toString();
    if (chosen == side) {
      return;
    }
    qDebug().noquote() << QStringLiteral("Drawing table %1 header row %2").arg(id).arg(chosen);
    editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("annotation"), id},
                    {QStringLiteral("table"), QJsonObject{{QStringLiteral("header_row"), chosen}}}});
  });
  m_form->addRow(tr("Header Row"), headerRow);
  // How every column header is lettered (mitcad#5247): three check boxes
  // under the label, as the Columns' check boxes, so that they fit a
  // narrow panel; each change one step.
  const QJsonObject style = table.value(QStringLiteral("header_style")).toObject();
  const QList<QPair<QString, QString>> letters = {{QStringLiteral("bold"), tr("Bold")},
                                                  {QStringLiteral("italic"), tr("Italic")},
                                                  {QStringLiteral("underline"), tr("Underline")}};
  bool firstLetter = true;
  for (const QPair<QString, QString>& letter : letters) {
    auto* box = new QCheckBox(letter.second);
    const QString key = letter.first;
    box->setObjectName(QStringLiteral("drawingTableHeader_") + key);
    box->setChecked(style.value(key).toBool());
    connect(box, &QCheckBox::toggled, this, [this, id, key](bool on) {
      qDebug().noquote() << QStringLiteral("Drawing table %1 header %2 %3")
                                .arg(QString::number(id), key, on ? QStringLiteral("on") : QStringLiteral("off"));
      editAnnotation(
          {{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
           {QStringLiteral("drawing"), m_drawing},
           {QStringLiteral("annotation"), id},
           {QStringLiteral("table"), QJsonObject{{QStringLiteral("header_style"), QJsonObject{{key, on}}}}}});
    });
    m_form->addRow(firstLetter ? tr("Header Style") : QString(), box);
    firstLetter = false;
  }
  fillTableSplitPanel(id, table);
}

void DrawingWorkspace::fillTableSplitPanel(int id, const QJsonObject& table) {
  // A long table split into blocks side by side (mitcad#5522): Split After
  // Rows (blank: one block), and while it is set Repeat Header, Split
  // Direction and Split Gap (mm); each change one step.
  const auto send = [this, id](const QString& key, const QJsonValue& value, const QString& logged) {
    qDebug().noquote() << QStringLiteral("Drawing table %1 %2 %3").arg(QString::number(id), key, logged);
    editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("annotation"), id},
                    {QStringLiteral("table"), QJsonObject{{key, value}}}});
  };
  const QJsonValue ownRows = table.value(QStringLiteral("split_rows"));
  const bool split = ownRows.isDouble();
  const QString shownRows = split ? QString::number(ownRows.toInteger()) : QString();
  auto* splitRows = new QLineEdit(shownRows);
  splitRows->setObjectName(QStringLiteral("drawingTableSplitRows"));
  splitRows->setPlaceholderText(tr("None"));
  splitRows->setToolTip(tr("Blank: one block; else a new block beside the last after that many rows"));
  connect(splitRows, &QLineEdit::editingFinished, this, [this, send, splitRows, shownRows] {
    const QString text = splitRows->text().trimmed();
    if (text == shownRows) {
      return;
    }
    QJsonValue value(QJsonValue::Null);
    if (!text.isEmpty()) {
      const std::optional<double> rows = parsePlainNumber(text);
      if (!rows || !(*rows >= 1.0) || *rows > 1000000.0 || std::floor(*rows) != *rows) {
        setStatus(tr("Split After Rows is a whole number of rows, 1 or more, not %1.").arg(text), true);
        splitRows->setText(shownRows);
        return;
      }
      value = static_cast<qint64>(*rows);
    }
    send(QStringLiteral("split_rows"), value, text.isEmpty() ? QStringLiteral("none") : text);
  });
  m_form->addRow(tr("Split After Rows"), splitRows);
  if (!split) {
    return;
  }
  auto* repeat = new QCheckBox(tr("Repeat Header"));
  repeat->setObjectName(QStringLiteral("drawingTableRepeatHeader"));
  repeat->setChecked(table.value(QStringLiteral("repeat_header")).toBool(true));
  repeat->setToolTip(tr("Off: only the first block has the header row"));
  connect(repeat, &QCheckBox::toggled, this, [send](bool on) {
    send(QStringLiteral("repeat_header"), on, on ? QStringLiteral("on") : QStringLiteral("off"));
  });
  m_form->addRow(repeat);
  const QString side = table.value(QStringLiteral("split_side")).toString(QStringLiteral("left"));
  QComboBox* direction = comboOf({{QStringLiteral("left"), tr("Left")}, {QStringLiteral("right"), tr("Right")}}, side);
  direction->setObjectName(QStringLiteral("drawingTableSplitSide"));
  direction->setToolTip(tr("The side each next block goes, from the block before it"));
  connect(direction, &QComboBox::currentIndexChanged, this, [send, direction, side] {
    const QString chosen = direction->currentData().toString();
    if (chosen != side) {
      send(QStringLiteral("split_side"), chosen, chosen);
    }
  });
  m_form->addRow(tr("Split Direction"), direction);
  // Blank: no gap, the blocks sharing their border line.
  const double ownGap = table.value(QStringLiteral("split_gap")).toDouble(0.0);
  const QString shownGap = ownGap > 0.0 ? QString::number(ownGap, 'g', 6) : QString();
  auto* gap = new QLineEdit(shownGap);
  gap->setObjectName(QStringLiteral("drawingTableSplitGap"));
  gap->setPlaceholderText(QStringLiteral("0"));
  gap->setToolTip(tr("Blank or 0: the blocks share their border line"));
  connect(gap, &QLineEdit::editingFinished, this, [this, send, gap, shownGap] {
    const QString text = gap->text().trimmed();
    if (text == shownGap) {
      return;
    }
    QJsonValue value(QJsonValue::Null);
    if (!text.isEmpty()) {
      const std::optional<double> mm = parsePlainNumber(text);
      if (!mm || !(*mm >= 0.0)) {
        setStatus(tr("A gap between blocks is a size in millimeters, not %1.").arg(text), true);
        gap->setText(shownGap);
        return;
      }
      value = *mm;
    }
    send(QStringLiteral("split_gap"), value, text.isEmpty() ? QStringLiteral("0") : text);
  });
  m_form->addRow(tr("Split Gap (mm)"), gap);
}

void DrawingWorkspace::fillTableColumnsPanel(int id, const QJsonObject& json, const QStringList& shown) {
  const QJsonObject table = json.value(QStringLiteral("table")).toObject();
  const QJsonObject formats = table.value(QStringLiteral("column_formats")).toObject();
  // Each column's header as the sheet shows it and its own.
  QHash<QString, QString> headers;
  QHash<QString, QString> ownHeaders;
  for (const QJsonValue& value : json.value(QStringLiteral("available")).toArray()) {
    const QJsonObject column = value.toObject();
    const QString key = column.value(QStringLiteral("column")).toString();
    headers.insert(key, column.value(QStringLiteral("header")).toString());
    ownHeaders.insert(key, column.value(QStringLiteral("default_header")).toString(headers.value(key)));
  }
  // The column selected stays selected while the panel is filled again
  // after an edit; the first one for another table.
  if (m_tableColumnAnnotation != id || !shown.contains(m_tableColumn)) {
    m_tableColumnAnnotation = id;
    m_tableColumn = shown.isEmpty() ? QString() : shown.first();
  }
  m_sheetView->setTableColumn(id, m_tableColumn);

  // Column Order: the shown columns, Move Up and Move Down stacked beside
  // them (docs/ui-conventions.md "A parameter form": an order list).
  auto* order = new RowsList(static_cast<int>(std::min<qsizetype>(std::max<qsizetype>(shown.size(), 1), 6)));
  order->setObjectName(QStringLiteral("drawingTableColumnOrder"));
  order->setToolTip(tr("The shown columns in their order on the sheet"));
  for (const QString& key : shown) {
    auto* item = new QListWidgetItem(headers.value(key, key), order);
    item->setData(Qt::UserRole, key);
    item->setToolTip(ownHeaders.value(key, key));
  }
  auto* up = new QPushButton(tr("Move Up"));
  up->setObjectName(QStringLiteral("drawingTableColumnUp"));
  auto* down = new QPushButton(tr("Move Down"));
  down->setObjectName(QStringLiteral("drawingTableColumnDown"));
  auto* orderRow = new QWidget;
  // Named, so that the panel logs the places of its rows and buttons
  // (mitcad#4758).
  orderRow->setObjectName(QStringLiteral("drawingTableColumnOrderRow"));
  // As high as its list and never higher: the stretch under Move Down made
  // the row grow with the room the panel's page has (291 px high, its list
  // in its middle and its buttons at its top, mitcad#4758).
  orderRow->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
  auto* orderLayout = new QHBoxLayout(orderRow);
  orderLayout->setContentsMargins(0, 0, 0, 0);
  orderLayout->setSpacing(8);
  // The row never lower than the list and its buttons need (its least size
  // set on the row itself, which the panel's form keeps).
  orderLayout->setSizeConstraint(QLayout::SetMinimumSize);
  orderLayout->addWidget(order, 1, Qt::AlignTop);
  auto* moves = new QVBoxLayout;
  moves->setContentsMargins(0, 0, 0, 0);
  moves->setSpacing(4);
  for (QPushButton* button : {up, down}) {
    // A click leaves the keyboard in the list whose row it moves.
    button->setFocusPolicy(Qt::TabFocus);
    button->setAutoDefault(false);
    moves->addWidget(button);
  }
  orderLayout->addLayout(moves);
  orderLayout->setAlignment(moves, Qt::AlignTop);
  // Its label above it and the list with its buttons across the panel: in
  // the narrow panel the list beside a label and the buttons was narrower
  // than its rows' text (mitcad#4758).
  m_form->addRow(new QLabel(tr("Column Order")));
  m_form->addRow(orderRow);
  const auto move = [this, id, shown](int by) {
    const qsizetype at = shown.indexOf(m_tableColumn);
    const qsizetype to = at + by;
    if (at < 0 || to < 0 || to >= shown.size()) {
      return;
    }
    QStringList next = shown;
    next.swapItemsAt(at, to);
    qDebug().noquote() << QStringLiteral("Drawing table %1 column %2 moved to %3").arg(id).arg(m_tableColumn).arg(to + 1);
    editAnnotation(tableColumnsEdit(m_drawing, id, next));
  };
  connect(up, &QPushButton::clicked, this, [move] { move(-1); });
  connect(down, &QPushButton::clicked, this, [move] { move(1); });

  // The selected column's own fields, under the list so that they fit a
  // narrow panel.
  auto* columnHeader = new QLineEdit;
  columnHeader->setObjectName(QStringLiteral("drawingTableColumnHeader"));
  columnHeader->setToolTip(tr("Empty: the column's own header"));
  m_form->addRow(tr("Column Header"), columnHeader);
  auto* columnWidth = new QLineEdit;
  columnWidth->setObjectName(QStringLiteral("drawingTableColumnWidth"));
  columnWidth->setPlaceholderText(tr("Auto"));
  columnWidth->setToolTip(tr("Auto: as wide as its widest text; with a width its texts wrap"));
  m_form->addRow(tr("Column Width (mm)"), columnWidth);
  QComboBox* align = comboOf({{QStringLiteral("left"), tr("Left")},
                              {QStringLiteral("center"), tr("Center")},
                              {QStringLiteral("right"), tr("Right")}},
                             QStringLiteral("left"));
  align->setObjectName(QStringLiteral("drawingTableColumnAlignment"));
  align->setToolTip(tr("Where the column's header and cells sit in their cells"));
  m_form->addRow(tr("Alignment"), align);
  const auto showColumn = [formats, ownHeaders, columnHeader, columnWidth, align, up, down, shown](const QString& key) {
    const QJsonObject own = formats.value(key).toObject();
    const QSignalBlocker blockHeader(columnHeader);
    const QSignalBlocker blockWidth(columnWidth);
    const QSignalBlocker blockAlign(align);
    columnHeader->setText(own.value(QStringLiteral("header")).toString());
    columnHeader->setPlaceholderText(ownHeaders.value(key, key));
    const QJsonValue width = own.value(QStringLiteral("width"));
    columnWidth->setText(width.isDouble() ? QString::number(width.toDouble(), 'g', 6) : QString());
    align->setCurrentIndex(std::max(0, align->findData(own.value(QStringLiteral("align")).toString(QStringLiteral("left")))));
    const qsizetype at = shown.indexOf(key);
    for (QWidget* field : {static_cast<QWidget*>(columnHeader), static_cast<QWidget*>(columnWidth),
                           static_cast<QWidget*>(align)}) {
      field->setEnabled(at >= 0);
    }
    up->setEnabled(at > 0);
    down->setEnabled(at >= 0 && at + 1 < shown.size());
  };
  showColumn(m_tableColumn);
  {
    const QSignalBlocker block(order);
    order->setCurrentRow(static_cast<int>(shown.indexOf(m_tableColumn)));
  }
  connect(order, &QListWidget::currentRowChanged, this, [this, id, order, showColumn](int row) {
    const QListWidgetItem* item = order->item(row);
    if (item == nullptr) {
      return;
    }
    m_tableColumn = item->data(Qt::UserRole).toString();
    m_sheetView->setTableColumn(id, m_tableColumn);
    qDebug().noquote() << QStringLiteral("Drawing table %1 column %2 selected").arg(id).arg(m_tableColumn);
    showColumn(m_tableColumn);
  });
  // An edit of the selected column's formatting, by its key.
  const auto formatEdit = [this, id](const QString& name, const QJsonValue& value) {
    if (m_tableColumn.isEmpty()) {
      return;
    }
    editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("annotation"), id},
                    {QStringLiteral("table"),
                     QJsonObject{{QStringLiteral("column_formats"),
                                  QJsonObject{{m_tableColumn, QJsonObject{{name, value}}}}}}}});
  };
  connect(columnHeader, &QLineEdit::editingFinished, this, [this, formats, columnHeader, formatEdit] {
    const QString before =
        formats.value(m_tableColumn).toObject().value(QStringLiteral("header")).toString();
    // As typed, its case and accents kept; empty: the column's own.
    const QString text = columnHeader->text().trimmed();
    if (text == before) {
      return;
    }
    formatEdit(QStringLiteral("header"), text.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(text));
  });
  connect(columnWidth, &QLineEdit::editingFinished, this, [this, formats, columnWidth, formatEdit] {
    const QJsonValue own = formats.value(m_tableColumn).toObject().value(QStringLiteral("width"));
    const QString before = own.isDouble() ? QString::number(own.toDouble(), 'g', 6) : QString();
    const QString text = columnWidth->text().trimmed();
    if (text == before) {
      return;
    }
    if (text.isEmpty()) {
      formatEdit(QStringLiteral("width"), QJsonValue(QJsonValue::Null));
      return;
    }
    const std::optional<double> width = parsePlainNumber(text);
    if (!width || !(*width > 0.0)) {
      setStatus(tr("A column width is a size in millimeters, not %1.").arg(text), true);
      columnWidth->setText(before);
      return;
    }
    formatEdit(QStringLiteral("width"), *width);
  });
  connect(align, &QComboBox::currentIndexChanged, this, [this, formats, align, formatEdit] {
    const QString before =
        formats.value(m_tableColumn).toObject().value(QStringLiteral("align")).toString(QStringLiteral("left"));
    const QString chosen = align->currentData().toString();
    if (chosen != before) {
      formatEdit(QStringLiteral("align"), chosen);
    }
  });

  // The body rows' least height, the table's (blank: Auto).
  const QJsonValue ownRow = table.value(QStringLiteral("row_height"));
  const QString shownRow = ownRow.isDouble() ? QString::number(ownRow.toDouble(), 'g', 6) : QString();
  auto* rowHeight = new QLineEdit(shownRow);
  rowHeight->setObjectName(QStringLiteral("drawingTableRowHeight"));
  rowHeight->setPlaceholderText(tr("Auto"));
  rowHeight->setToolTip(tr("Auto: as high as its texts; a row of more lines is taller"));
  connect(rowHeight, &QLineEdit::editingFinished, this, [this, id, rowHeight, shownRow] {
    const QString text = rowHeight->text().trimmed();
    if (text == shownRow) {
      return;
    }
    QJsonValue value(QJsonValue::Null);
    if (!text.isEmpty()) {
      const std::optional<double> height = parsePlainNumber(text);
      if (!height || !(*height > 0.0)) {
        setStatus(tr("A row height is a size in millimeters, not %1.").arg(text), true);
        rowHeight->setText(shownRow);
        return;
      }
      value = *height;
    }
    editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("annotation"), id},
                    {QStringLiteral("table"), QJsonObject{{QStringLiteral("row_height"), value}}}});
  });
  m_form->addRow(tr("Row Height (mm)"), rowHeight);
}

void DrawingWorkspace::viewMoved(int view, QPointF delta) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("view"), view},
                      {QStringLiteral("move"), QJsonArray{delta.x(), delta.y()}}};
  // Its place on the sheet's grid while Snap to Grid is on (mitcad#4137);
  // with Shift or Alt where it is dropped.
  if (m_snapGrid) {
    m_snapTimer->stop();
    m_snapPending = false;
    m_loggedSnap.clear();
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    QJsonObject placed;
    if (askSnap(command, freely, &placed)) {
      command.insert(QStringLiteral("move"), placed.value(QStringLiteral("move")));
      // Where its place goes, for the log: on the grid unless free.
      const QJsonArray move = placed.value(QStringLiteral("move")).toArray();
      const SheetView* shown = m_sheetView->view(view);
      const QJsonArray place =
          shown != nullptr ? shown->json.value(QStringLiteral("place")).toArray() : QJsonArray{0.0, 0.0};
      qDebug().noquote() << QStringLiteral("Drawing view %1 moved to %2,%3: %4")
                                .arg(view)
                                .arg(millimetres(place.at(0).toDouble() + move.at(0).toDouble()),
                                     millimetres(place.at(1).toDouble() + move.at(1).toDouble()),
                                     placedText(placed, freely));
    }
  }
  // A model space viewport (mitcad#5584) moves with its VIEWPORT, as
  // drafting_edit_viewport's place moves it (a locked one too).
  if (const std::optional<ModelSpaceViewport> viewport = modelSpaceViewport(view)) {
    const QJsonArray move = command.value(QStringLiteral("move")).toArray();
    const QPointF to = viewport->placement.place + QPointF(move.at(0).toDouble(), move.at(1).toDouble());
    editViewport(view, QJsonObject{{QStringLiteral("place"), QJsonArray{to.x(), to.y()}}});
    return;
  }
  run(command);
}

void DrawingWorkspace::deleteView(int view) {
  QList<int> here;
  for (const SheetView& shown : m_sheetView->views()) {
    if (!shown.callout) {
      here << shown.id;
    }
  }
  if (!here.contains(view)) {
    here << view;
  }
  QJsonObject result;
  if (run({{QStringLiteral("cmd"), QStringLiteral("delete_drawing_view")},
           {QStringLiteral("drawing"), m_drawing},
           {QStringLiteral("view"), view}},
          &result)) {
    m_sheetView->selectView(0);
    // The views made from it on other sheets go too (mitcad#6961): said, as
    // this sheet does not show it.
    int elsewhere = 0;
    for (const QJsonValue& gone : result.value(QStringLiteral("deleted")).toArray()) {
      elsewhere += here.contains(gone.toInt()) ? 0 : 1;
    }
    if (elsewhere > 0) {
      setStatus(tr("%n view(s) made from it on other sheets deleted too", nullptr, elsewhere), false);
    }
  }
}

void DrawingWorkspace::moveViewsToSheet(const QString& drawing, const QList<int>& views, int sheet) {
  if (drawing.isEmpty() || views.isEmpty() || sheet < 0) {
    return;
  }
  const auto move = [this, drawing, views, sheet] {
    QJsonArray ids;
    for (const int view : views) {
      ids.append(view);
    }
    QJsonObject result;
    if (!run({{QStringLiteral("cmd"), QStringLiteral("move_drawing_views")},
              {QStringLiteral("drawing"), drawing},
              {QStringLiteral("views"), ids},
              {QStringLiteral("sheet"), sheet}},
             &result)) {
      return;
    }
    const QJsonArray gone = result.value(QStringLiteral("views")).toArray();
    const int links = result.value(QStringLiteral("links_removed")).toInt();
    QStringList moved;
    for (const QJsonValue& view : gone) {
      moved << QString::number(view.toInt());
    }
    qDebug().noquote() << QStringLiteral("Drawing views %1 moved to sheet %2, %3 links removed")
                              .arg(moved.isEmpty() ? QStringLiteral("none") : moved.join(QStringLiteral(", ")))
                              .arg(sheet + 1)
                              .arg(links);
    if (moved.isEmpty()) {
      return;
    }
    QString said = tr("%n view(s) moved to another sheet", nullptr, static_cast<int>(moved.size()));
    if (links > 0) {
      said += QStringLiteral("; ") + tr("%n leader(s) and offset(s) to views left behind removed", nullptr, links);
    }
    setStatus(said, false);
  };
  if (drawing == m_drawing && isOpen()) {
    afterOpenSketch(QStringLiteral("Move to Sheet"), move);
  } else {
    move();
  }
}

QString DrawingWorkspace::addMoveToSheetEntry(QMenu& menu, const QList<int>& views) {
  QStringList sheets;
  for (const QJsonValue& sheet : m_answer.value(QStringLiteral("sheets")).toArray()) {
    sheets << sheet.toObject().value(QStringLiteral("name")).toString();
  }
  // Each view's sheet: this one, or its own of one that only has its line
  // or its circle here.
  QList<int> on;
  for (const int id : views) {
    const SheetView* view = m_sheetView->view(id);
    on << (view != nullptr && view->callout ? view->json.value(QStringLiteral("sheet")).toInt(m_sheet) : m_sheet);
  }
  const QString drawing = m_drawing;
  return addMoveToSheet(menu, sheets, on, [this, drawing, views](int sheet) {
    // After the menu, as its other entries.
    afterEvent([this, drawing, views, sheet] { moveViewsToSheet(drawing, views, sheet); });
  });
}

void DrawingWorkspace::startLocalEdit(int view, int index, bool depthOnly) {
  const DrawingToolDef* section = drawingTool(QStringLiteral("drawing.section_view"));
  if (section == nullptr) {
    return;
  }
  // An open drawing sketch is finished first, as by the tool itself
  // (mitcad#6819).
  afterOpenSketch(section->name, [this, section, view, index, depthOnly] {
    setTool(section);
    // Section View's Local Section on, for this local section only.
    m_options[section->id].insert(QStringLiteral("local"), QStringLiteral("true"));
    m_localView = view;
    m_localIndex = index;
    m_localDepthOnly = depthOnly;
    m_sheetView->setPick(depthOnly ? SheetPick::Point : localSectionPick(m_options.value(section->id)), false);
    qDebug().noquote() << QStringLiteral("Drawing local section %1 of view %2: %3")
                              .arg(index + 1)
                              .arg(view)
                              .arg(depthOnly ? QStringLiteral("depth picked")
                                             : QStringLiteral("boundary drawn again"));
    fillPanel();
    showHint();
  });
}

void DrawingWorkspace::editNoteText(int id) {
  const SheetAnnotation* shown = m_sheetView->annotation(id);
  if (shown == nullptr || (shown->type != QStringLiteral("note") && shown->type != QStringLiteral("text"))) {
    return;
  }
  const QString text = shown->json.value(QStringLiteral("text")).toString();
  const std::optional<QString> chosen =
      askNoteText(this, tr("%1 %2").arg(annotationName(shown->type)).arg(id), text, designParameters(m_host),
                  [this] { return templatePropertyNames(); });
  if (chosen && *chosen != text) {
    editAnnotation(annotationEdit(m_drawing, id, QStringLiteral("text"), *chosen));
  }
}

bool DrawingWorkspace::switchSheet(int index) {
  if (!isOpen() || index < 0 || index >= m_tabs->count() - kFirstSheetTab) {
    return true;
  }
  // The title block edited on the sheet left is kept, as with Done
  // (mitcad#6418); refused, its sheet stays shown, its tab current.
  if (index != m_sheet && !keepTitleBlock()) {
    const bool updating = m_updatingTabs;
    m_updatingTabs = true;
    m_tabs->setCurrentIndex(m_modelShown ? kModelTab : m_sheet + kFirstSheetTab);
    m_updatingTabs = updating;
    return false;
  }
  // Plot to Sheet running (mitcad#5593): the sheet chosen by its tab is the
  // one the view goes on, the whole drawing when no area is picked yet;
  // after the sheet is shown.
  if (m_plot.active && !m_plot.fromSheet) {
    afterEvent([this] { plotSheetShown(); });
  }
  // The sheet shown already: only the model space left for it (its tab
  // chosen while the Model tab was, mitcad#4737).
  if (index == m_sheet) {
    showModelSpace(false);
    return true;
  }
  leaveOpenSketch(QStringLiteral("another sheet"));
  endConvertPick(); // its parent is on the sheet left (mitcad#6966)
  m_sheet = index;
  // The sheet shown, not the model space (mitcad#4737).
  showModelSpace(false);
  // An annotation tool's picks, a half-drawn line or circle and a placing
  // click awaited were on the sheet left (mitcad#759); the tool stays.
  dropPicks();
  qDebug().noquote() << QStringLiteral("Drawing sheet %1 shown").arg(index + 1);
  refresh();
  emit sheetShown(index);
  return true;
}

bool DrawingWorkspace::isModelShortcut(const QKeyEvent* key) const {
  const int code = key->key();
  if (!m_modelShortcut || code == 0 || code == Qt::Key_unknown || code == Qt::Key_Shift ||
      code == Qt::Key_Control || code == Qt::Key_Alt || code == Qt::Key_Meta || isDeleteKey(code) ||
      code == Qt::Key_Escape) {
    return false;
  }
  Qt::KeyboardModifiers modifiers = key->modifiers();
  modifiers.setFlag(Qt::KeypadModifier, false);
  return m_modelShortcut(QKeySequence(QKeyCombination(modifiers, static_cast<Qt::Key>(code))));
}

void DrawingWorkspace::fillSelectionPanel() {
  const QList<int> views = m_sheetView->selectedViews();
  const QList<int> notes = m_sheetView->selectedAnnotations();
  m_panelTitle->setText(tr("%1 Items Selected").arg(views.size() + notes.size()));
  QStringList names;
  for (const int view : views) {
    // A model space view by its number (mitcad#6105), as its panel names it.
    const SheetView* shown = m_sheetView->view(view);
    names << viewName(shown != nullptr ? shown->json : QJsonObject(), view);
  }
  for (const int note : notes) {
    const SheetAnnotation* shown = m_sheetView->annotation(note);
    names << tr("%1 %2").arg(shown != nullptr ? annotationName(shown->type) : tr("Annotation")).arg(note);
  }
  auto* list = new QLabel(names.join(QStringLiteral(", ")));
  list->setWordWrap(true);
  m_form->addRow(list);
  // The rows they share (mitcad#5471), above Color.
  fillSelectionRows(views, notes);
  // The selected annotations' Color (mitcad#3188): set for every one that
  // takes one, or set back to Auto, as one step; shown chosen when they
  // share it.
  QStringList shownColors;
  QStringList shownTextColors;
  for (const int note : notes) {
    const SheetAnnotation* shown = m_sheetView->annotation(note);
    if (shown != nullptr && takesColor(shown->json)) {
      shownColors << shown->json.value(QStringLiteral("color")).toString();
    }
    if (shown != nullptr && takesTextColor(shown->json)) {
      shownTextColors << shown->json.value(QStringLiteral("text_color")).toString();
    }
  }
  if (!shownColors.isEmpty()) {
    shownColors.removeDuplicates();
    const bool mixed = shownColors.size() > 1;
    qDebug().noquote() << QStringLiteral("Drawing panel selection Color: %1")
                              .arg(mixed                          ? QStringLiteral("mixed")
                                   : shownColors.first().isEmpty() ? QStringLiteral("auto")
                                                                   : shownColors.first());
    QComboBox* color = colorCombo(m_sheetView->annotationColors(), mixed ? QString() : shownColors.first(), mixed);
    color->setObjectName(QStringLiteral("drawingSelectionColor"));
    connect(color, &QComboBox::currentIndexChanged, this, [this, color] {
      const QString chosen = color->currentData().toString();
      afterEvent([this, chosen] { colorSelection(chosen); });
    });
    m_form->addRow(tr("Color"), color);
  }
  // Their Text Color (mitcad#5680, docs/ui-conventions.md "2. Text style"
  // rule 16): the shared value, blank when they differ; set for every one
  // that writes a text, as one step.
  if (!shownTextColors.isEmpty()) {
    shownTextColors.removeDuplicates();
    const bool mixed = shownTextColors.size() > 1;
    qDebug().noquote() << QStringLiteral("Drawing panel selection Text Color: %1")
                              .arg(mixed                              ? QStringLiteral("mixed")
                                   : shownTextColors.first().isEmpty() ? QStringLiteral("same")
                                                                       : shownTextColors.first());
    QComboBox* textColor =
        colorCombo(m_sheetView->annotationColors(), mixed ? QString() : shownTextColors.first(), mixed, true);
    textColor->setObjectName(QStringLiteral("drawingSelectionTextColor"));
    connect(textColor, &QComboBox::currentIndexChanged, this, [this, textColor] {
      const QString chosen = textColor->currentData().toString();
      afterEvent([this, chosen] { colorSelection(chosen, true); });
    });
    m_form->addRow(tr("Text Color"), textColor);
  }
  auto* remove = new QPushButton(tr("Delete"));
  remove->setObjectName(QStringLiteral("drawingSelectionDelete"));
  connect(remove, &QPushButton::clicked, this, [this] { afterEvent([this] { deleteSelection(); }); });
  m_form->addRow(QString(), remove);
}

void DrawingWorkspace::colorSelection(const QString& color, bool text) {
  // Every selected annotation that takes a color (mitcad#3188), or a text
  // color (`text`, mitcad#5680), one command each, run as one undo step.
  const QString key = text ? QStringLiteral("text_color") : QStringLiteral("color");
  QJsonArray commands;
  for (const int note : m_sheetView->selectedAnnotations()) {
    const SheetAnnotation* shown = m_sheetView->annotation(note);
    if (shown != nullptr && (text ? takesTextColor(shown->json) : takesColor(shown->json)) &&
        shown->json.value(key).toString() != color) {
      commands.append(colorEdit(m_drawing, note, color, key));
    }
  }
  if (commands.isEmpty()) {
    return;
  }
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing command: %1")
                            .arg(QString::fromUtf8(QJsonDocument(commands).toJson(QJsonDocument::Compact)));
  const QString label = text ? tr("Set the text color of the selected annotations of %1").arg(m_name)
                             : tr("Set the color of the selected annotations of %1").arg(m_name);
  if (!m_host.runModelCommands(commands, label) && !m_host.lastCancelled()) {
    qDebug().noquote() << QStringLiteral("Drawing command refused: %1").arg(logname::text(m_host.lastError()));
    setStatus(mitcad::modelMessage(m_host.lastError()), true);
  }
}

// --- Several selected items' shared rows (mitcad#5471) ---------------------

namespace {

// The value several items share, or none when they differ.
std::optional<QString> sharedText(QStringList values) {
  values.removeDuplicates();
  return values.size() == 1 ? std::optional<QString>(values.first()) : std::nullopt;
}

std::optional<QJsonValue> sharedJson(const QList<QJsonValue>& values) {
  if (values.isEmpty()) {
    return std::nullopt;
  }
  for (const QJsonValue& value : values) {
    if (value != values.first()) {
      return std::nullopt;
    }
  }
  return values.first();
}

// A value that is no object or number as null: a tolerance or decimals
// left out and one set back to none are the same.
QJsonValue orNull(const QJsonValue& value) {
  return value.isObject() || value.isDouble() ? value : QJsonValue(QJsonValue::Null);
}

// A drop-down of several items: their shared value chosen, nothing when
// they differ.
QComboBox* selectionCombo(const QList<QPair<QString, QString>>& choices, const std::optional<QString>& shared) {
  QComboBox* combo = comboOf(choices, shared.value_or(QString()));
  if (!shared) {
    combo->setCurrentIndex(-1);
  }
  return combo;
}

// A field of several items: their shared text, else empty with Varies
// (docs/ui-conventions.md, several selected items).
QLineEdit* selectionField(const std::optional<QString>& shared, const QString& placeholder = QString()) {
  auto* field = new QLineEdit(shared.value_or(QString()));
  field->setPlaceholderText(shared ? placeholder : DrawingWorkspace::tr("Varies"));
  return field;
}

// A check box of several items: on, off, or partly checked when they
// differ; a click on a partly checked box checks it.
QCheckBox* selectionCheck(int on, int of) {
  auto* check = new QCheckBox;
  if (on > 0 && on < of) {
    check->setTristate(true);
    check->setCheckState(Qt::PartiallyChecked);
  } else {
    check->setChecked(of > 0 && on == of);
  }
  return check;
}

QString loggedValue(const std::optional<QString>& shared) {
  return !shared ? QStringLiteral("mixed") : shared->isEmpty() ? QStringLiteral("none") : *shared;
}

} // namespace

QList<int> DrawingWorkspace::selectionViewTakers(const QList<int>& views, const QString& field) const {
  QList<int> takers;
  for (const int id : views) {
    const SheetView* view = m_sheetView->view(id);
    if (view == nullptr || !selectionRowTakes(field, view->type, true)) {
      continue;
    }
    // A section draws no hidden edges whatever its style (mitcad#2447).
    if (field == QStringLiteral("hidden_lines") && !noHiddenLinesReason(view->json).isEmpty()) {
      continue;
    }
    takers << id;
  }
  return takers;
}

bool DrawingWorkspace::viewFlag(int view, const QString& field) const {
  const SheetView* shown = m_sheetView->view(view);
  if (shown == nullptr) {
    return false;
  }
  if (field == QStringLiteral("center_marks")) {
    return shown->json.value(field).toBool();
  }
  return shown->json.value(QStringLiteral("style")).toObject().value(field).toBool();
}

void DrawingWorkspace::setSelectedViewsFlag(const QList<int>& views, const QString& field, bool on) {
  const QList<int> takers = selectionViewTakers(views, field);
  editSelectedViews([this, takers, field, on](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
    if (!takers.contains(id) || viewFlag(id, field) == on) {
      return std::nullopt;
    }
    return viewEdit(m_drawing, id, field, on ? QStringLiteral("true") : QStringLiteral("false"),
                    json.value(QStringLiteral("style")).toObject());
  });
}

void DrawingWorkspace::editSelectedViews(
    const std::function<std::optional<QJsonObject>(int, const QJsonObject&)>& edit, const QString& refusal) {
  QJsonArray commands;
  int skipped = 0;
  for (const int id : m_sheetView->selectedViews()) {
    const SheetView* view = m_sheetView->view(id);
    if (view == nullptr) {
      continue;
    }
    const std::optional<QJsonObject> command = edit(id, view->json);
    if (!command) {
      continue;
    }
    if (command->isEmpty()) {
      ++skipped;
    } else {
      commands.append(*command);
    }
  }
  // After the signal that asked: the panel is built again.
  afterEvent([this, commands, skipped, refusal] { editSelection(commands, skipped, refusal); });
}

void DrawingWorkspace::editSelectedAnnotations(
    const std::function<std::optional<QJsonObject>(int, const QJsonObject&)>& edit, const QString& refusal) {
  QJsonArray commands;
  int skipped = 0;
  for (const int id : m_sheetView->selectedAnnotations()) {
    const SheetAnnotation* shown = m_sheetView->annotation(id);
    if (shown == nullptr) {
      continue;
    }
    const std::optional<QJsonObject> command = edit(id, shown->json);
    if (!command) {
      continue;
    }
    if (command->isEmpty()) {
      ++skipped;
    } else {
      commands.append(*command);
    }
  }
  afterEvent([this, commands, skipped, refusal] { editSelection(commands, skipped, refusal); });
}

void DrawingWorkspace::editSelection(const QJsonArray& commands, int skipped, const QString& why) {
  const auto sayLeft = [this](int left, const QString& reason) {
    qDebug().noquote() << QStringLiteral("Drawing selection edit: %1 not changed: %2")
                              .arg(left).arg(logname::text(reason));
    setStatus(tr("%n selected item(s) not changed: %1", nullptr, left).arg(reason), true);
  };
  if (commands.isEmpty()) {
    if (skipped > 0) {
      sayLeft(skipped, why);
    }
    return;
  }
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing command: %1").arg(compact(commands));
  const QString label = tr("Edit %n item(s) of %1", nullptr, static_cast<int>(commands.size())).arg(m_name);
  QList<int> refused;
  if (!m_host.runEachModelCommand(commands, label, &refused)) {
    if (!m_host.lastCancelled()) {
      qDebug().noquote() << QStringLiteral("Drawing command refused: %1").arg(logname::text(m_host.lastError()));
      setStatus(mitcad::modelMessage(m_host.lastError()), true);
    }
    m_sheetView->clearEdit();
    return;
  }
  if (!refused.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Drawing command refused: %1").arg(logname::text(m_host.lastError()));
  }
  const int left = skipped + static_cast<int>(refused.size());
  if (left > 0) {
    sayLeft(left, refused.isEmpty() ? why : mitcad::modelMessage(m_host.lastError()));
  }
}

void DrawingWorkspace::fillSelectionRows(const QList<int>& views, const QList<int>& notes) {
  QStringList viewTypes;
  for (const int id : views) {
    const SheetView* view = m_sheetView->view(id);
    viewTypes << (view != nullptr ? view->type : QString());
  }
  QStringList noteTypes;
  for (const int id : notes) {
    const SheetAnnotation* shown = m_sheetView->annotation(id);
    noteTypes << (shown != nullptr ? shown->type : QString());
  }
  const QStringList rows = selectionRows(viewTypes, noteTypes);
  if (rows.isEmpty()) {
    return;
  }
  // What each row shows, for the log: its value, "mixed" or "none".
  QStringList logged;
  const auto named = [](QWidget* widget, const QString& name) {
    widget->setObjectName(QStringLiteral("drawingSelection") + name);
    return widget;
  };
  // --- The views' rows.
  if (!views.isEmpty()) {
    if (rows.contains(QStringLiteral("scale"))) {
      // As the single panel's: a base view's own ratio, another's own or
      // its parent's.
      // The sheet's (mitcad#6965) where every one of them can take it.
      const auto scaleOf = [](const QJsonObject& json, bool base) {
        return json.value(QStringLiteral("sheet_scale")).toBool() ? QStringLiteral("sheet")
               : json.value(QStringLiteral("own_scale")).toBool() || base
                   ? json.value(QStringLiteral("scale_text")).toString()
                   : QStringLiteral("auto");
      };
      QStringList values;
      int bases = 0;
      QString sheetScale;
      bool atSheet = true;
      for (const int id : views) {
        const SheetView* view = m_sheetView->view(id);
        const bool base = view->type == QStringLiteral("base");
        bases += base ? 1 : 0;
        values << scaleOf(view->json, base);
        sheetScale = view->json.value(QStringLiteral("sheet_scale_text")).toString();
        atSheet = atSheet && !sheetScale.isEmpty();
      }
      const std::optional<QString> shared = sharedText(values);
      const bool allBase = bases == static_cast<int>(views.size());
      QList<QPair<QString, QString>> choices =
          scaleChoices(allBase, imperialSheet(), atSheet ? sheetScale : QString());
      // Neither Fit the Sheet nor Its Parent's is every view's.
      if (bases > 0 && !allBase) {
        choices.removeFirst();
      }
      QComboBox* scales = selectionCombo(choices, shared);
      watchScale(scales, [this, scaleOf](const QString& chosen) {
        editSelectedViews([this, scaleOf, chosen](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
          const SheetView* view = m_sheetView->view(id);
          const bool base = view != nullptr && view->type == QStringLiteral("base");
          if (scaleOf(json, base) == chosen) {
            return std::nullopt;
          }
          return viewEdit(m_drawing, id, QStringLiteral("scale"), chosen, json.value(QStringLiteral("style")).toObject());
        });
      });
      if (!shared) {
        scales->lineEdit()->setPlaceholderText(tr("Varies"));
      }
      m_form->addRow(tr("Scale"), named(scales, QStringLiteral("Scale")));
      logged << QStringLiteral("Scale %1").arg(loggedValue(shared));
    }
    if (rows.contains(QStringLiteral("rotation"))) {
      QStringList values;
      for (const int id : views) {
        values << QString::number(m_sheetView->view(id)->json.value(QStringLiteral("rotation")).toDouble(), 'g', 6);
      }
      const std::optional<QString> shared = sharedText(values);
      QLineEdit* rotation = selectionField(shared);
      rotation->setToolTip(tr("How far the views are turned on the sheet, degrees counter-clockwise"));
      connect(rotation, &QLineEdit::editingFinished, this, [this, rotation, shared] {
        const QString text = rotation->text().trimmed();
        if (shared ? text == *shared : text.isEmpty()) {
          return;
        }
        QString number;
        const std::optional<double> degrees = parsePlainNumber(text, &number);
        if (!degrees) {
          setStatus(tr("A rotation is a number of degrees, not %1.").arg(text), true);
          rotation->setText(shared.value_or(QString()));
          return;
        }
        editSelectedViews([this, number, degrees](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
          if (std::abs(json.value(QStringLiteral("rotation")).toDouble() - *degrees) < 1e-9) {
            return std::nullopt;
          }
          return viewEdit(m_drawing, id, QStringLiteral("rotation"), number, json.value(QStringLiteral("style")).toObject());
        });
      });
      m_form->addRow(tr("Rotation (°)"), named(rotation, QStringLiteral("Rotation")));
      logged << QStringLiteral("Rotation %1").arg(loggedValue(shared));
    }
    for (const auto& [field, label] : {std::pair{"hidden_lines", QT_TR_NOOP("Hidden Edges")},
                                       std::pair{"tangent_edges", QT_TR_NOOP("Tangent Edges")},
                                       std::pair{"shaded", QT_TR_NOOP("Shaded")},
                                       std::pair{"center_marks", QT_TR_NOOP("Center Marks")}}) {
      const QString name = QString::fromLatin1(field);
      if (!rows.contains(name)) {
        continue;
      }
      const QList<int> takers = selectionViewTakers(views, name);
      int on = 0;
      for (const int id : takers) {
        on += viewFlag(id, name) ? 1 : 0;
      }
      QCheckBox* check = selectionCheck(on, static_cast<int>(takers.size()));
      if (takers.isEmpty()) {
        // Sections only (mitcad#2447): none draws hidden edges.
        check->setEnabled(false);
        check->setToolTip(noHiddenLinesReason(m_sheetView->view(views.first())->json));
      }
      connect(check, &QCheckBox::clicked, this, [this, check, takers, name] {
        // A partly checked box is checked by the click.
        const bool turnOn = check->checkState() != Qt::Unchecked;
        check->setTristate(false);
        setSelectedViewsFlag(takers, name, turnOn);
      });
      const QString object = name == QStringLiteral("center_marks") ? QStringLiteral("CenterMarks")
                                                                     : QStringLiteral("Style_") + name;
      addOptionRow(m_form, tr(label), named(check, object));
      logged << QStringLiteral("%1 %2").arg(QString::fromLatin1(label),
                                            on == 0                                     ? QStringLiteral("off")
                                            : on == static_cast<int>(takers.size()) ? QStringLiteral("on")
                                                                                        : QStringLiteral("mixed"));
    }
  }
  // --- The annotations' rows.
  const auto annotationJson = [this](int id) {
    const SheetAnnotation* shown = m_sheetView->annotation(id);
    return shown != nullptr ? shown->json : QJsonObject();
  };
  const auto formatOf = [](const QJsonObject& json) { return json.value(QStringLiteral("format")).toObject(); };
  const QString what = tr("%n selected item(s)", nullptr, static_cast<int>(notes.size()));
  if (!notes.isEmpty() && rows.contains(QStringLiteral("prefix"))) {
    QStringList values;
    for (const int id : notes) {
      values << annotationPrefixShown(formatOf(annotationJson(id)));
    }
    const std::optional<QString> shared = sharedText(values);
    const QList<QPair<QString, QString>> prefixes = annotationPrefixChoices();
    QComboBox* prefix = selectionCombo(prefixes, shared);
    prefix->setEditable(true);
    prefix->setInsertPolicy(QComboBox::NoInsert);
    QLineEdit* typed = prefix->lineEdit();
    if (!shared) {
      prefix->setEditText(QString());
      typed->setPlaceholderText(tr("Varies"));
    }
    auto sent = std::make_shared<std::optional<QString>>(shared);
    // A choice picked sends its value; a text typed when it is left, but a
    // blank one of prefixes that differ changes nothing.
    const auto send = [this, prefixes, sent](const QString& text, bool picked) {
      if (!picked && !sent->has_value() && text.trimmed().isEmpty()) {
        return;
      }
      const QString value = annotationPrefixValue(text, prefixes);
      if (*sent == value) {
        return;
      }
      *sent = value;
      qDebug().noquote() << QStringLiteral("Drawing panel selection Prefix: %1")
                                .arg(value == QStringLiteral("auto") ? value
                                     : value.isEmpty()               ? QStringLiteral("none")
                                                                     : value);
      editSelectedAnnotations([this, value](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        if (annotationPrefixShown(json.value(QStringLiteral("format")).toObject()) == value) {
          return std::nullopt;
        }
        return annotationEdit(m_drawing, id, QStringLiteral("prefix"), value);
      });
    };
    connect(prefix, &QComboBox::textActivated, this, [send](const QString& text) { send(text, true); });
    connect(typed, &QLineEdit::editingFinished, this, [send, typed] { send(typed->text(), false); });
    m_form->addRow(tr("Prefix"), named(prefix, QStringLiteral("Prefix")));
    logged << QStringLiteral("Prefix %1").arg(loggedValue(shared));
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("tolerance"))) {
    QList<QJsonValue> values;
    for (const int id : notes) {
      values << orNull(annotationJson(id).value(QStringLiteral("tolerance")));
    }
    const std::optional<QJsonValue> shared = sharedJson(values);
    // All angles or none (selectionRows).
    const bool angle = m_sheetView->annotation(notes.first())->type == QStringLiteral("angle");
    auto* tolerance =
        new QPushButton(shared && !shared->isObject() ? tr("Add Tolerance…") : tr("Tolerance…"));
    connect(tolerance, &QPushButton::clicked, this, [this, shared, angle, what] {
      // Lengths in the sheet's unit, the design's when it has none, as the
      // single panel's (mitcad#3420).
      const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(m_sheet).toObject();
      const QString own = sheet.value(QStringLiteral("units")).toString();
      const QString unit = angle ? QString() : own.isEmpty() ? m_host.model().lengthUnit() : own;
      const QJsonValue current = shared.value_or(QJsonValue(QJsonValue::Null));
      const std::optional<QJsonValue> chosen = askAnnotationTolerance(this, current, angle, what, unit);
      if (!chosen || (shared && orNull(*chosen) == *shared)) {
        return;
      }
      const QJsonValue value = orNull(*chosen);
      editSelectedAnnotations([this, value](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        if (orNull(json.value(QStringLiteral("tolerance"))) == value) {
          return std::nullopt;
        }
        return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                           {QStringLiteral("drawing"), m_drawing},
                           {QStringLiteral("annotation"), id},
                           {QStringLiteral("tolerance"), value}};
      });
    });
    m_form->addRow(tr("Tolerance"), named(tolerance, QStringLiteral("Tolerance")));
    logged << QStringLiteral("Tolerance %1")
                  .arg(!shared              ? QStringLiteral("mixed")
                       : shared->isObject() ? compact(shared->toObject())
                                            : QStringLiteral("none"));
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("inspection_outline"))) {
    // The outline around each one's value (mitcad#7749), as the single
    // panel's.
    const auto outlined = [](const QJsonObject& json) {
      return json.value(QStringLiteral("inspection_outline")).toBool();
    };
    const auto on = std::count_if(notes.begin(), notes.end(),
                                  [&](int id) { return outlined(annotationJson(id)); });
    QCheckBox* check = selectionCheck(static_cast<int>(on), static_cast<int>(notes.size()));
    check->setToolTip(tr("Draws a rounded outline around the value, its tolerance and its own texts"));
    connect(check, &QCheckBox::clicked, this, [this, check, outlined] {
      // A partly checked box is checked by the click.
      const bool turnOn = check->checkState() != Qt::Unchecked;
      check->setTristate(false);
      editSelectedAnnotations([this, turnOn, outlined](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        if (outlined(json) == turnOn) {
          return std::nullopt;
        }
        return annotationEdit(m_drawing, id, QStringLiteral("inspection_outline"),
                              turnOn ? QStringLiteral("true") : QStringLiteral("false"));
      });
    });
    addOptionRow(m_form, tr("Inspection outline"), named(check, QStringLiteral("InspectionOutline")));
    logged << QStringLiteral("Inspection outline %1").arg(on == 0              ? QStringLiteral("off")
                                                          : on == notes.size() ? QStringLiteral("on")
                                                                               : QStringLiteral("mixed"));
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("decimals"))) {
    QList<QJsonValue> values;
    for (const int id : notes) {
      values << orNull(formatOf(annotationJson(id)).value(QStringLiteral("decimals")));
    }
    const std::optional<QJsonValue> shared = sharedJson(values);
    const QString shownPlaces = !shared               ? tr("Varies")
                                : shared->isDouble() ? QString::number(shared->toInt())
                                                     : tr("Automatic");
    auto* places = new QPushButton(shownPlaces);
    connect(places, &QPushButton::clicked, this, [this, shared, what] {
      const std::optional<QJsonValue> chosen =
          askAnnotationDecimals(this, shared.value_or(QJsonValue(QJsonValue::Null)), what);
      if (!chosen || (shared && orNull(*chosen) == *shared)) {
        return;
      }
      const QJsonValue value = orNull(*chosen);
      editSelectedAnnotations([this, value](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        if (orNull(json.value(QStringLiteral("format")).toObject().value(QStringLiteral("decimals"))) == value) {
          return std::nullopt;
        }
        return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                           {QStringLiteral("drawing"), m_drawing},
                           {QStringLiteral("annotation"), id},
                           {QStringLiteral("format"), QJsonObject{{QStringLiteral("decimals"), value}}}};
      });
    });
    m_form->addRow(tr("Decimals"), named(places, QStringLiteral("Decimals")));
    logged << QStringLiteral("Decimals %1")
                  .arg(!shared ? QStringLiteral("mixed")
                       : shared->isDouble() ? QString::number(shared->toInt())
                                            : QStringLiteral("automatic"));
  }
  // Text Before and Text After in boxes of lines, as the single panel's.
  for (const auto& [field, label, object] :
       {std::tuple{"before", QT_TR_NOOP("Text Before"), "Before"}, std::tuple{"after", QT_TR_NOOP("Text After"), "After"}}) {
    const QString name = QString::fromLatin1(field);
    if (notes.isEmpty() || !rows.contains(name)) {
      continue;
    }
    QStringList values;
    for (const int id : notes) {
      values << formatOf(annotationJson(id)).value(name).toString();
    }
    const std::optional<QString> shared = sharedText(values);
    auto* box = new LinesEdit(shared.value_or(QString()));
    if (!shared) {
      box->setPlaceholderText(tr("Varies"));
    }
    box->left = [this, name, shared](const QString& now) {
      if (shared ? now == *shared : now.isEmpty()) {
        return;
      }
      editSelectedAnnotations([this, name, now](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        if (json.value(QStringLiteral("format")).toObject().value(name).toString() == now) {
          return std::nullopt;
        }
        return annotationEdit(m_drawing, id, name, now);
      });
    };
    m_form->addRow(tr(label), named(box, QString::fromLatin1(object)));
    logged << QStringLiteral("%1 %2").arg(QString::fromLatin1(label), loggedValue(shared).replace(QLatin1Char('\n'), QStringLiteral("\\n")));
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("terminator"))) {
    // A datum's own terminator, else a dot on a face picked face on and a
    // triangle on an edge (mitcad#1296), as the single panel's.
    const auto terminatorOf = [](const QJsonObject& json) {
      const QJsonObject firstPick = json.value(QStringLiteral("picks")).toArray().at(0).toObject();
      const QString byPick =
          firstPick.contains(QStringLiteral("on_face")) ? QStringLiteral("dot") : QStringLiteral("triangle");
      return json.value(QStringLiteral("terminator")).toString(byPick);
    };
    QStringList values;
    for (const int id : notes) {
      values << terminatorOf(annotationJson(id));
    }
    const std::optional<QString> shared = sharedText(values);
    QComboBox* terminator = selectionCombo(
        {{QStringLiteral("triangle"), tr("Triangle")}, {QStringLiteral("dot"), tr("Dot")}}, shared);
    connect(terminator, &QComboBox::currentIndexChanged, this, [this, terminator, terminatorOf] {
      const QString chosen = terminator->currentData().toString();
      if (chosen.isEmpty()) {
        return;
      }
      editSelectedAnnotations([this, chosen, terminatorOf](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        if (terminatorOf(json) == chosen) {
          return std::nullopt;
        }
        return annotationEdit(m_drawing, id, QStringLiteral("terminator"), chosen);
      });
    });
    m_form->addRow(tr("Terminator"), named(terminator, QStringLiteral("Terminator")));
    logged << QStringLiteral("Terminator %1").arg(loggedValue(shared));
  }
  // A surface finish's Surface, Requirement and Rotation, each sent within
  // the symbol's own `finish`, its other fields kept.
  const auto finishOf = [](const QJsonObject& json) { return json.value(QStringLiteral("finish")).toObject(); };
  if (!notes.isEmpty() && rows.contains(QStringLiteral("process"))) {
    QStringList values;
    for (const int id : notes) {
      values << finishOf(annotationJson(id)).value(QStringLiteral("process")).toString(QStringLiteral("any"));
    }
    const std::optional<QString> shared = sharedText(values);
    QComboBox* process = selectionCombo({{QStringLiteral("any"), tr("Any Process")},
                                         {QStringLiteral("removal"), tr("Material Removed")},
                                         {QStringLiteral("no_removal"), tr("No Material Removed")}},
                                        shared);
    connect(process, &QComboBox::currentIndexChanged, this, [this, process, finishOf] {
      const QString chosen = process->currentData().toString();
      if (chosen.isEmpty()) {
        return;
      }
      editSelectedAnnotations([this, chosen, finishOf](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        const QJsonObject finish = finishOf(json);
        if (finish.value(QStringLiteral("process")).toString(QStringLiteral("any")) == chosen) {
          return std::nullopt;
        }
        return annotationEdit(m_drawing, id, QStringLiteral("process"), chosen, finish);
      });
    });
    m_form->addRow(tr("Surface"), named(process, QStringLiteral("Process")));
    logged << QStringLiteral("Surface %1").arg(loggedValue(shared));
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("finish_text"))) {
    QStringList values;
    for (const int id : notes) {
      values << finishOf(annotationJson(id)).value(QStringLiteral("text")).toString();
    }
    const std::optional<QString> shared = sharedText(values);
    QLineEdit* text = selectionField(shared);
    connect(text, &QLineEdit::editingFinished, this, [this, text, shared, finishOf] {
      const QString now = text->text();
      if (shared ? now == *shared : now.isEmpty()) {
        return;
      }
      editSelectedAnnotations([this, now, finishOf](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        const QJsonObject finish = finishOf(json);
        if (finish.value(QStringLiteral("text")).toString() == now) {
          return std::nullopt;
        }
        return annotationEdit(m_drawing, id, QStringLiteral("finish_text"), now, finish);
      });
    });
    m_form->addRow(tr("Requirement"), named(text, QStringLiteral("Requirement")));
    logged << QStringLiteral("Requirement %1").arg(loggedValue(shared));
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("finish_rotation"))) {
    // Empty is Auto (mitcad#4170), as in the single panel.
    const auto rotationOf = [finishOf](const QJsonObject& json) {
      const QJsonValue turn = finishOf(json).value(QStringLiteral("rotation"));
      return turn.isDouble() ? QString::number(turn.toDouble(), 'g', 10) : QString();
    };
    QStringList values;
    for (const int id : notes) {
      values << rotationOf(annotationJson(id));
    }
    const std::optional<QString> shared = sharedText(values);
    QLineEdit* degrees = selectionField(shared, tr("Auto"));
    connect(degrees, &QLineEdit::editingFinished, this, [this, degrees, shared, rotationOf, finishOf] {
      const QString now = degrees->text().trimmed();
      if (shared ? now == *shared : now.isEmpty()) {
        return;
      }
      if (annotationEdit(m_drawing, 0, QStringLiteral("finish_rotation"), now, QJsonObject()).isEmpty()) {
        setStatus(tr("A rotation is a number of degrees, at most 360 either way."), true);
        return;
      }
      editSelectedAnnotations(
          [this, now, rotationOf, finishOf](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
            if (rotationOf(json) == now) {
              return std::nullopt;
            }
            return annotationEdit(m_drawing, id, QStringLiteral("finish_rotation"), now, finishOf(json));
          });
    });
    m_form->addRow(tr("Rotation (°)"), named(degrees, QStringLiteral("FinishRotation")));
    logged << QStringLiteral("Rotation %1").arg(!shared ? QStringLiteral("mixed")
                                                : shared->isEmpty() ? QStringLiteral("auto")
                                                                    : *shared);
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("weld"))) {
    // The Weld Symbol tool's fields (mitcad#2350), as the single panel's: a
    // field changed is written into each symbol, its other fields kept.
    QList<QHash<QString, QString>> fields;
    for (const int id : notes) {
      fields << weldFields(annotationJson(id).value(QStringLiteral("weld")).toObject());
    }
    const auto send = [this](const QString& optionId, const QString& value) {
      int differ = 0;
      int cannot = 0;
      QJsonArray commands;
      for (const int id : m_sheetView->selectedAnnotations()) {
        const SheetAnnotation* shown = m_sheetView->annotation(id);
        if (shown == nullptr) {
          continue;
        }
        const QJsonObject weld = shown->json.value(QStringLiteral("weld")).toObject();
        if (weldFields(weld).value(optionId) == value) {
          continue;
        }
        ++differ;
        const QJsonObject changed = weldEdit(weld, optionId, value);
        if (changed.isEmpty()) {
          ++cannot;
        } else if (changed != weld) {
          commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                                      {QStringLiteral("drawing"), m_drawing},
                                      {QStringLiteral("annotation"), id},
                                      {QStringLiteral("weld"), changed}});
        }
      }
      // No symbol takes it: a number where none is (the single panel's
      // message); some do: the others have no weld on that side.
      if (differ > 0 && cannot == differ) {
        setStatus(tr("A weld's size, length, pitch or count is a number more than 0, not %1.").arg(value), true);
        return;
      }
      afterEvent([this, commands, cannot] {
        editSelection(commands, cannot, tr("it has no weld on that side."));
      });
    };
    QStringList weldLog;
    if (const DrawingToolDef* tool = drawingTool(QStringLiteral("drawing.weld"))) {
      for (const ToolOption& option : tool->options) {
        const QString optionId = option.id;
        QStringList values;
        for (const QHash<QString, QString>& own : std::as_const(fields)) {
          values << own.value(optionId);
        }
        const std::optional<QString> shared = sharedText(values);
        QWidget* widget = nullptr;
        switch (option.kind) {
        case ToolOption::Kind::Choice: {
          QComboBox* combo = selectionCombo(option.choices, shared);
          connect(combo, &QComboBox::currentIndexChanged, this, [send, combo, optionId] {
            if (combo->currentIndex() >= 0) {
              send(optionId, combo->currentData().toString());
            }
          });
          widget = combo;
          break;
        }
        case ToolOption::Kind::Check: {
          const int on = static_cast<int>(values.count(QStringLiteral("true")));
          QCheckBox* check = selectionCheck(on, static_cast<int>(values.size()));
          connect(check, &QCheckBox::clicked, this, [send, check, optionId] {
            const bool turnOn = check->checkState() != Qt::Unchecked;
            check->setTristate(false);
            send(optionId, turnOn ? QStringLiteral("true") : QStringLiteral("false"));
          });
          widget = check;
          break;
        }
        case ToolOption::Kind::Text: {
          QLineEdit* edit = selectionField(shared);
          connect(edit, &QLineEdit::editingFinished, this, [send, edit, optionId, shared] {
            const QString now = edit->text();
            if (shared ? now == *shared : now.isEmpty()) {
              return;
            }
            send(optionId, now);
          });
          widget = edit;
          break;
        }
        case ToolOption::Kind::Icons:
          // Differing: no icon checked.
          widget = iconChoices(option, shared.value_or(QString()),
                               [send, optionId](const QString& chosen) { send(optionId, chosen); });
          break;
        }
        widget->setObjectName(QStringLiteral("drawingSelectionWeld_") + optionId);
        addOptionRow(m_form, option.label, widget);
        weldLog << QStringLiteral("%1 %2").arg(optionId, loggedValue(shared));
      }
    }
    logged << QStringLiteral("Weld [%1]").arg(weldLog.join(QStringLiteral(", ")));
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("arrows"))) {
    QStringList values;
    for (const int id : notes) {
      values << annotationJson(id).value(QStringLiteral("arrows")).toString();
    }
    const std::optional<QString> shared = sharedText(values);
    QComboBox* arrows = selectionCombo({{QString(), tr("Auto")},
                                        {QStringLiteral("inside"), tr("Inside")},
                                        {QStringLiteral("outside"), tr("Outside")}},
                                       shared);
    arrows->setToolTip(tr("Auto puts the arrows outside where they have no room inside"));
    connect(arrows, &QComboBox::currentIndexChanged, this, [this, arrows] {
      if (arrows->currentIndex() < 0) {
        return;
      }
      const QString chosen = arrows->currentData().toString();
      editSelectedAnnotations([this, chosen](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        if (json.value(QStringLiteral("arrows")).toString() == chosen) {
          return std::nullopt;
        }
        return QJsonObject{
            {QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
            {QStringLiteral("drawing"), m_drawing},
            {QStringLiteral("annotation"), id},
            {QStringLiteral("arrows"), chosen.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen)}};
      });
    });
    m_form->addRow(tr("Arrows"), named(arrows, QStringLiteral("Arrows")));
    logged << QStringLiteral("Arrows %1").arg(!shared ? QStringLiteral("mixed")
                                              : shared->isEmpty() ? QStringLiteral("auto")
                                                                  : *shared);
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("height"))) {
    // Its own letters' height over the drawing's (mitcad#729); empty is
    // the drawing's.
    const auto heightOf = [](const QJsonObject& json) {
      const QJsonValue own = json.value(QStringLiteral("height"));
      return own.isDouble() ? QString::number(own.toDouble(), 'g', 6) : QString();
    };
    QStringList values;
    for (const int id : notes) {
      values << heightOf(annotationJson(id));
    }
    const std::optional<QString> shared = sharedText(values);
    QLineEdit* height = selectionField(shared, tr("The drawing's"));
    connect(height, &QLineEdit::editingFinished, this, [this, height, shared, heightOf] {
      const QString text = height->text().trimmed();
      if (shared ? text == *shared : text.isEmpty()) {
        return;
      }
      QString number;
      std::optional<double> value;
      if (!text.isEmpty()) {
        value = parsePlainNumber(text, &number);
        if (!value) {
          setStatus(tr("A text height is a size in millimeters, not %1.").arg(text), true);
          height->setText(shared.value_or(QString()));
          return;
        }
      }
      const QString shown = value ? QString::number(*value, 'g', 6) : QString();
      editSelectedAnnotations([this, number, shown, heightOf](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        if (heightOf(json) == shown) {
          return std::nullopt;
        }
        return annotationEdit(m_drawing, id, QStringLiteral("height"), number);
      });
    });
    m_form->addRow(tr("Text Height (mm)"), named(height, QStringLiteral("Height")));
    logged << QStringLiteral("Text Height %1").arg(loggedValue(shared));
  }
  if (!notes.isEmpty() && rows.contains(QStringLiteral("center_text"))) {
    // Center Text (mitcad#7441) for every one whose text is off the middle.
    const bool off = std::any_of(notes.begin(), notes.end(),
                                 [&annotationJson](int id) { return textOffMiddle(annotationJson(id)); });
    auto* center = new QPushButton(tr("Center Text"));
    center->setEnabled(off);
    center->setToolTip(off ? tr("Puts their texts back in the middle between the extension lines")
                           : tr("Their texts are already in the middle"));
    connect(center, &QPushButton::clicked, this, [this] {
      editSelectedAnnotations([this](int id, const QJsonObject& json) -> std::optional<QJsonObject> {
        return textOffMiddle(json) ? std::optional<QJsonObject>(centerTextEdit(id)) : std::nullopt;
      });
    });
    m_form->addRow(named(center, QStringLiteral("CenterText")));
    qDebug().noquote() << QStringLiteral("Drawing panel selection Center Text: %1")
                              .arg(off ? QStringLiteral("enabled") : QStringLiteral("disabled"));
  }
  qDebug().noquote() << QStringLiteral("Drawing panel selection rows: %1").arg(logged.join(QStringLiteral(" | ")));
}

void DrawingWorkspace::deleteSelection() {
  const QList<int> notes = m_sheetView->selectedAnnotations();
  QList<int> views = m_sheetView->selectedViews();
  if (notes.isEmpty() && views.isEmpty()) {
    return;
  }
  const qsizetype count = notes.size() + views.size();
  // A view from another one selected goes with it.
  const QList<int> chosen = views;
  views.removeIf([this, &chosen](int view) {
    for (const SheetView* v = m_sheetView->view(view); v != nullptr && v->parent != 0; v = m_sheetView->view(v->parent)) {
      if (chosen.contains(v->parent)) {
        return true;
      }
    }
    return false;
  });
  if (runDelete(m_drawing, m_name, notes, views, count)) {
    m_sheetView->clearSelection();
  }
}

bool DrawingWorkspace::runDelete(const QString& drawing, const QString& name, const QList<int>& annotations,
                                 QList<int> views, qsizetype count,
                                 const QList<std::pair<int, int>>& sketches) {
  // The annotations and the sketches first, then the views, the later ones
  // first: a view takes its sketches, the views from it and their
  // annotations along, which have later ids, so nothing is deleted twice.
  QJsonArray commands;
  if (!annotations.isEmpty()) {
    QJsonArray ids;
    for (const int note : annotations) {
      ids.append(note);
    }
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("delete_drawing_annotation")},
                                {QStringLiteral("drawing"), drawing},
                                {QStringLiteral("annotations"), ids}});
  }
  for (const auto& [view, sketch] : sketches) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("delete_drawing_sketch")},
                                {QStringLiteral("drawing"), drawing},
                                {QStringLiteral("view"), view},
                                {QStringLiteral("sketch"), sketch}});
  }
  std::sort(views.begin(), views.end(), std::greater<int>());
  for (const int view : std::as_const(views)) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("delete_drawing_view")},
                                {QStringLiteral("drawing"), drawing},
                                {QStringLiteral("view"), view}});
  }
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    return false;
  }
  qDebug().noquote() << QStringLiteral("Drawing command: %1")
                            .arg(QString::fromUtf8(QJsonDocument(commands).toJson(QJsonDocument::Compact)));
  if (m_host.runModelCommands(commands, tr("Delete %1 items of %2").arg(count).arg(name))) {
    return true;
  }
  if (!m_host.lastCancelled()) {
    qDebug().noquote() << QStringLiteral("Drawing command refused: %1").arg(logname::text(m_host.lastError()));
    setStatus(mitcad::modelMessage(m_host.lastError()), true);
  }
  return false;
}

void DrawingWorkspace::selectionMoved(QPointF delta, int grabbedView, int grabbedAnnotation) {
  // Snap to Grid (mitcad#4137): all by the snap of the one the drag was
  // started on; with Shift or Alt as dropped. The linear dimensions among
  // them then keep their text in the middle (mitcad#7441).
  const bool centersText = m_centersText && !DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
  if (m_snapGrid) {
    m_snapTimer->stop();
    m_snapPending = false;
    m_snapSelection = false;
    m_loggedSnap.clear();
    const bool freely = DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers());
    QJsonObject answer;
    if (askSnap(selectionSnapCommand(grabbedView, grabbedAnnotation, delta), freely, &answer, true)) {
      const QJsonArray move = answer.value(QStringLiteral("move")).toArray();
      const bool snapped = answer.value(QStringLiteral("snapped")).toBool() && answer.contains(QStringLiteral("grid"));
      if (snapped && move.size() == 2) {
        delta = QPointF(move.at(0).toDouble(), move.at(1).toDouble());
      }
      qDebug().noquote() << QStringLiteral("Drawing selection moved by %1,%2: %3")
                                .arg(millimetres(delta.x()), millimetres(delta.y()),
                                     snapped ? QStringLiteral("on the %1 mm grid")
                                                   .arg(millimetres(answer.value(QStringLiteral("grid")).toDouble()))
                                     : freely ? QStringLiteral("free")
                                              : QStringLiteral("not snapped"));
    }
  }
  const QList<int> views = m_sheetView->selectedViews();
  // A view moves the views from it and its annotations along: those are
  // not moved again.
  const auto movedAlong = [this, &views](int view) {
    for (const SheetView* v = m_sheetView->view(view); v != nullptr; v = m_sheetView->view(v->parent)) {
      if (views.contains(v->id)) {
        return true;
      }
      if (v->parent == 0) {
        break;
      }
    }
    return false;
  };
  QJsonArray commands;
  for (const int view : views) {
    const SheetView* v = m_sheetView->view(view);
    if (v != nullptr && v->parent != 0 && movedAlong(v->parent)) {
      continue;
    }
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                                {QStringLiteral("drawing"), m_drawing},
                                {QStringLiteral("view"), view},
                                {QStringLiteral("move"), QJsonArray{delta.x(), delta.y()}}});
  }
  for (const int note : m_sheetView->selectedAnnotations()) {
    const SheetAnnotation* a = m_sheetView->annotation(note);
    // A dimension, a leader or a symbol is placed from its picks and goes
    // with its view; a hole table or a parts list stands on the sheet
    // whatever its view's place, and is moved itself (mitcad#752).
    const bool table = a != nullptr && (a->type == QStringLiteral("hole_table") || a->type == QStringLiteral("parts_list") ||
                                        a->type == QStringLiteral("bend_table"));
    if (a != nullptr && !table && a->view != 0 && movedAlong(a->view)) {
      continue;
    }
    // A fiducial goes with the view it is on, an inspection balloon with
    // the annotation it numbers (mitcad#6963).
    if (a != nullptr && a->type == QStringLiteral("fiducial") &&
        movedAlong(a->json.value(QStringLiteral("on_view")).toInt())) {
      continue;
    }
    if (a != nullptr && a->type == QStringLiteral("inspection_balloon")) {
      const int of = a->json.value(QStringLiteral("of")).toInt();
      const SheetAnnotation* numbered = m_sheetView->annotation(of);
      if (numbered != nullptr &&
          (m_sheetView->selectedAnnotations().contains(of) ||
           (numbered->view != 0 && !tableType(numbered->type) && movedAlong(numbered->view)))) {
        continue;
      }
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("annotation"), note},
                        {QStringLiteral("move"), QJsonArray{delta.x(), delta.y()}}};
    if (centersText && a != nullptr && a->type == QStringLiteral("linear")) {
      command.insert(QStringLiteral("on_grid"), true);
    }
    commands.append(command);
  }
  if (commands.isEmpty()) {
    return;
  }
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing command: %1")
                            .arg(QString::fromUtf8(QJsonDocument(commands).toJson(QJsonDocument::Compact)));
  if (!m_host.runModelCommands(commands, tr("Move %1 items of %2").arg(commands.size()).arg(m_name)) &&
      !m_host.lastCancelled()) {
    qDebug().noquote() << QStringLiteral("Drawing command refused: %1").arg(logname::text(m_host.lastError()));
    setStatus(mitcad::modelMessage(m_host.lastError()), true);
  }
}

QList<QPair<QString, QString>> DrawingWorkspace::endChoices(const QJsonObject& json) const {
  const QJsonArray names = json.value(QStringLiteral("end_names")).toArray();
  if (names.size() != 2) {
    return {};
  }
  const auto label = [](const QString& key) {
    if (key == QLatin1String("top")) {
      return tr("Top");
    }
    if (key == QLatin1String("bottom")) {
      return tr("Bottom");
    }
    if (key == QLatin1String("left")) {
      return tr("Left");
    }
    if (key == QLatin1String("right")) {
      return tr("Right");
    }
    if (key == QLatin1String("second")) {
      return tr("Second");
    }
    return tr("First");
  };
  // The first end drawn alone hides the second, and the other way round.
  return {{QString(), tr("Both")},
          {QStringLiteral("second"), label(names.at(0).toString())},
          {QStringLiteral("first"), label(names.at(1).toString())}};
}

void DrawingWorkspace::setHiddenEnd(int annotation, const QString& hideEnd) {
  editAnnotation({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                  {QStringLiteral("drawing"), m_drawing},
                  {QStringLiteral("annotation"), annotation},
                  {QStringLiteral("hide_end"), hideEnd.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(hideEnd)}});
}

void DrawingWorkspace::contextMenu(QPointF at, const QPoint& global) {
  QMenu menu(this);
  QStringList entries;
  const auto add = [this, &menu, &entries](const QString& text, std::function<void()> act) {
    entries << text;
    return menu.addAction(text, this, std::move(act));
  };
  const auto later = [this](std::function<void()> act) {
    // After the menu: a dialog or a tool has the events to itself.
    return [this, act] { afterEvent(act); };
  };
  const int count = m_sheetView->selectionSize();
  const int viewId = m_sheetView->selectedView();
  const int note = m_sheetView->selectedAnnotation();
  // A cut sheet's parts (mitcad#853): turned a quarter, copied, deleted.
  if (m_cutSheet) {
    if (m_sawPlan) {
      add(tr("Edit Saw Plan…"), later([this] { editSawPlan(); }));
      add(tr("Compute Again"), later([this] { computeSawPlan(); }));
      add(tr("Find Savings…"), later([this] { findSawSavings(); }));
      menu.addSeparator();
      add(tr("Export PDF…"), later([this] { exportDrawing(QStringLiteral("pdf")); }));
    } else if (count > 1) {
      add(tr("Delete"), later([this] { deleteSelection(); }));
    } else if (viewId != 0) {
      add(tr("Rotate 90° Left"),
          later([this, viewId] { editPart(viewId, {{QStringLiteral("turn"), 90.0}}); }));
      add(tr("Rotate 90° Right"),
          later([this, viewId] { editPart(viewId, {{QStringLiteral("turn"), -90.0}}); }));
      add(tr("Add Copy"), later([this, viewId] { addCopy(viewId); }));
      menu.addSeparator();
      add(tr("Delete Component"), later([this, viewId] { deleteView(viewId); }));
    } else {
      add(tr("Add Components…"), later([this] { addParts(); }));
      add(tr("Material…"), later([this] { editCutSheet(); }));
    }
    qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
    execMenu(&menu, global);
    return;
  }
  // What is drawn on the sheet and selected, as a symbol (mitcad#6225).
  const qsizetype symbolEntries = entries.size();
  addSymbolActions(menu, entries);
  if (entries.size() > symbolEntries) {
    menu.addSeparator();
  }
  // Opened on the paper space's drafting selection, a placed symbol
  // (mitcad#7453): it is erased, as with the Delete key.
  if (std::exchange(m_menuOnDraft, false)) {
    add(tr("Delete"), later([this] { eraseDraftSelection(); }));
    qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
    execMenu(&menu, global);
    return;
  }
  if (count > 1) {
    // A view's on/off entries on one of several selected views (mitcad#5471):
    // for every selected view that takes it; checked when it is on in all
    // of them, so that a click turns it on in all where any is off.
    const QList<int> views = m_sheetView->selectedViews();
    const int clicked = m_sheetView->annotationAt(at) == 0 ? m_sheetView->viewAt(at) : 0;
    const SheetView* clickedView = m_sheetView->view(clicked);
    if (clickedView != nullptr && views.contains(clicked) &&
        selectionRowTakes(QStringLiteral("shaded"), clickedView->type, true)) {
      for (const auto& [field, text] : {std::pair{"hidden_lines", QT_TR_NOOP("Hidden Edges")},
                                        std::pair{"tangent_edges", QT_TR_NOOP("Tangent Edges")},
                                        std::pair{"shaded", QT_TR_NOOP("Shaded")},
                                        std::pair{"center_marks", QT_TR_NOOP("Center Marks")}}) {
        const QString name = QString::fromLatin1(field);
        const QList<int> takers = selectionViewTakers(views, name);
        const bool allOn = !takers.isEmpty() && std::all_of(takers.begin(), takers.end(),
                                                            [this, &name](int v) { return viewFlag(v, name); });
        QAction* action = add(tr(text), later([this, takers, name, allOn] { setSelectedViewsFlag(takers, name, !allOn); }));
        action->setCheckable(true);
        action->setChecked(allOn);
        action->setEnabled(!takers.isEmpty());
      }
      menu.addSeparator();
    }
    // The selected views to another sheet together (mitcad#6961).
    if (clickedView != nullptr && views.contains(clicked)) {
      if (const QString text = addMoveToSheetEntry(menu, views); !text.isEmpty()) {
        entries << text;
      }
    }
    add(tr("Delete"), later([this] { deleteSelection(); }));
  } else if (note != 0) {
    const SheetAnnotation* shown = m_sheetView->annotation(note);
    const QString type = shown != nullptr ? shown->type : QString();
    if (type == QStringLiteral("note") || type == QStringLiteral("text")) {
      add(tr("Edit Text…"), later([this, note] { editNoteText(note); }));
    }
    if (type == QStringLiteral("notebook_page")) {
      add(tr("Open Page"), later([this, note] { openShownPage(note); }));
    }
    const bool dimension = type == QStringLiteral("linear") || type == QStringLiteral("angle") ||
                           type == QStringLiteral("radius") || type == QStringLiteral("diameter") ||
                           type == QStringLiteral("ordinate");
    if (dimension || type == QStringLiteral("frame")) {
      // The panel's Tolerance… button.
      add(tr("Tolerance…"), later([this, type] {
            QPushButton* button = m_panel->findChild<QPushButton*>(
                type == QStringLiteral("frame") ? QStringLiteral("drawingAnnotationFrame")
                                                : QStringLiteral("drawingAnnotationTolerance"));
            if (button != nullptr) {
              button->click();
            }
          }));
    }
    // Other picks for it, its settings kept (mitcad#4574): the panel's
    // Re-attach… button.
    if (canReattach(shown)) {
      add(tr("Re-attach…"), later([this, note] {
            afterOpenSketch(QStringLiteral("Re-attach"), [this, note] { startReattach(note); });
          }));
    }
    // An angle measures the corner beside it, 180° less (mitcad#4500): one
    // ray reversed, the one whose sector lies nearer its value; one undo
    // step, again to flip back.
    if (type == QStringLiteral("angle")) {
      add(tr("Flip to Supplementary Angle"), later([this, note] {
            run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation")},
                 {QStringLiteral("drawing"), m_drawing},
                 {QStringLiteral("annotation"), note},
                 {QStringLiteral("supplementary"), true}});
          }));
    }
    // Ends (mitcad#5481), as the panel's row: Both, or the one end drawn,
    // the one in force checked; one undo step.
    const QList<QPair<QString, QString>> ends =
        shown != nullptr ? endChoices(shown->json) : QList<QPair<QString, QString>>();
    if (!ends.isEmpty()) {
      QMenu* endsMenu = menu.addMenu(tr("Ends"));
      entries << tr("Ends");
      const QString hidden = shown->json.value(QStringLiteral("hide_end")).toString();
      for (const auto& choice : ends) {
        const QString value = choice.first;
        QAction* action =
            endsMenu->addAction(choice.second, this, later([this, note, value] { setHiddenEnd(note, value); }));
        action->setCheckable(true);
        action->setChecked(value == hidden);
      }
    }
    // A table's format kept in the sheet's template for new tables of its
    // kind, and the template's format given to it (mitcad#5676); Apply
    // disabled, its tooltip saying why, while the template keeps none.
    if (tableType(type)) {
      add(tr("Save Format to Template"), later([this, note] { saveTableFormat(note); }));
      const QString noFormat = noTemplateFormatReason(type);
      QAction* apply = menu.addAction(tr("Apply Template Format"), this, later([this, note] { applyTableFormat(note); }));
      if (!noFormat.isEmpty()) {
        apply->setEnabled(false);
        apply->setToolTip(noFormat);
        menu.setToolTipsVisible(true);
      }
      entries << (apply->isEnabled() ? apply->text() : QStringLiteral("%1 (disabled)").arg(apply->text()));
    }
    // A Bill of Materials' rows without a balloon on its view get one
    // (mitcad#3646): on request only, never when the design changes.
    if (type == QStringLiteral("parts_list")) {
      add(tr("Add Missing Balloons"), later([this, note] { addMissingBalloons(note); }));
    }
    // The items numbered again without gaps (mitcad#6963).
    if (type == QStringLiteral("inspection_balloon") || type == QStringLiteral("inspection_table")) {
      add(tr("Renumber Inspection Balloons"), later([this] { renumberInspection(); }));
    }
    // An annotation on a view goes off the sheet, kept (mitcad#2620).
    if (shown != nullptr && shown->view != 0 && type != QStringLiteral("line") && type != QStringLiteral("arc") &&
        type != QStringLiteral("text") && type != QStringLiteral("hatch")) {
      add(tr("Hide"), later([this, note] { setItemHidden(m_drawing, 0, note, true); }));
    }
    add(tr("Delete"), later([this, note] { deleteAnnotation(note); }));
  } else if (viewId != 0 && m_sheetView->view(viewId) != nullptr &&
             m_sheetView->view(viewId)->type == QStringLiteral("linked")) {
    // A view of a linked design's drawing (mitcad#3661): edited in its own
    // drawing; here it is moved, hidden or deleted.
    add(tr("Edit in Source Drawing"), later([this, viewId] { openLinkedSource(viewId); }));
    menu.addSeparator();
    add(tr("Hide View"), later([this, viewId] { setItemHidden(m_drawing, viewId, 0, true); }));
    if (const QString text = addMoveToSheetEntry(menu, {viewId}); !text.isEmpty()) {
      entries << text;
    }
    add(tr("Delete View"), later([this, viewId] { deleteView(viewId); }));
  } else if (viewId != 0) {
    const SheetView* shown = m_sheetView->view(viewId);
    // The projected edge under the pointer (mitcad#1546): its line's width
    // and pattern in this view, its body's or its component's.
    const QJsonObject edgePick = edgeAt(viewId, at);
    if (!edgePick.isEmpty()) {
      add(tr("Edit Line…"), later([this, viewId, edgePick] { editLine(viewId, edgePick); }));
      // Left out of this view alone, with the edges picked with Ctrl+click
      // when it is one of them (mitcad#6952); Show Edge… in the view's panel
      // brings each back.
      QList<QJsonObject> edges = pickedLineEdges(viewId, edgePick);
      if (edges.isEmpty()) {
        edges.append(edgePick);
      }
      const int count = static_cast<int>(edges.size());
      add(count > 1 ? tr("Hide Edges (%n)", nullptr, count) : tr("Hide Edge"), later([this, viewId, edges] {
            const QJsonObject command = edgesShown(m_drawing, viewId, edges, false);
            clearLineEdges();
            if (!command.isEmpty()) {
              run(command);
            }
          }));
    }
    // An automatic centre mark or centreline under the pointer
    // (mitcad#5933): Hide, as an added one has; Show All Center Marks in
    // the view's panel brings it back.
    const QJsonObject markHere = centerMarkAt(viewId, at);
    if (!markHere.isEmpty()) {
      add(tr("Hide"), later([this, viewId, markHere] {
            const QJsonObject command = centerMarkHide(m_drawing, viewId, markHere);
            if (!command.isEmpty()) {
              run(command);
            }
          }));
    }
    // A section's or a detail's body under the pointer (mitcad#3135): its
    // hatching on the sheet, or not sectioned.
    bool hatching = false;
    if (shown != nullptr && (shown->type == QStringLiteral("section") || shown->type == QStringLiteral("detail"))) {
      const QJsonObject found = hatchAt(viewId, at);
      if (!found.isEmpty()) {
        add(tr("Edit Hatching…"), later([this, viewId, found] { editHatch(viewId, found); }));
        hatching = true;
      }
    }
    // The body there and its component, hidden in views, and what the view
    // hides shown again (mitcad#6258).
    const bool hiding = addHiding(menu, entries, viewId, at);
    if (!edgePick.isEmpty() || !markHere.isEmpty() || hatching || hiding) {
      menu.addSeparator();
    }
    // The views made from it: their tools, from this view; an open drawing
    // sketch is finished first (mitcad#6819).
    const auto choose = [this, later](const QString& id, int parent = 0) {
      return later([this, id, parent] {
        const DrawingToolDef* tool = drawingTool(id);
        if (tool == nullptr) {
          return;
        }
        afterOpenSketch(tool->name, [this, tool, parent] {
          setTool(tool);
          if (parent != 0 && !parentRefused(parent)) {
            m_sheetView->setParentView(parent);
          }
        });
      });
    };
    add(tr("Projected View"), choose(QStringLiteral("drawing.projected_view"), viewId));
    add(tr("Auxiliary View"), choose(QStringLiteral("drawing.auxiliary_view")));
    add(tr("Section View"), choose(QStringLiteral("drawing.section_view")));
    add(tr("Detail View"), choose(QStringLiteral("drawing.detail_view")));
    add(tr("Break"), choose(QStringLiteral("drawing.break")));
    // A quarter turn either way (mitcad#729); a detail turns with its
    // parent.
    if (shown != nullptr && shown->type != QStringLiteral("detail")) {
      const double turned = shown->json.value(QStringLiteral("rotation")).toDouble();
      for (const auto& [text, by] :
           {std::pair{QT_TR_NOOP("Rotate 90° Left"), 90.0}, std::pair{QT_TR_NOOP("Rotate 90° Right"), -90.0}}) {
        const QString degrees = QString::number(turned + by, 'g', 10);
        add(tr(text), later([this, viewId, degrees] { editView(viewId, QStringLiteral("rotation"), degrees); }));
      }
    }
    // A section's letter dragged away, the menu opened on it (mitcad#3466):
    // back behind its arrow, the other letter staying.
    const int letter = m_sheetView->menuLetter();
    if (shown != nullptr && letter >= 0) {
      const QJsonArray offset =
          shown->json.value(QStringLiteral("letter_offsets")).toArray().at(letter).toArray();
      if (offset.size() == 2 && (offset.at(0).toDouble() != 0.0 || offset.at(1).toDouble() != 0.0)) {
        add(tr("Reset Label Position"), later([this, viewId, letter] {
              run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                   {QStringLiteral("drawing"), m_drawing},
                   {QStringLiteral("view"), viewId},
                   {QStringLiteral("letter_reset"), letter}});
            }));
      }
    }
    // A label dragged away (mitcad#1909): back under the view.
    if (shown != nullptr && letter < 0 && shown->json.value(QStringLiteral("label_offset")).isArray()) {
      add(tr("Reset Label Position"), later([this, viewId] {
            run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_view")},
                 {QStringLiteral("drawing"), m_drawing},
                 {QStringLiteral("view"), viewId},
                 {QStringLiteral("label_offset"), QJsonArray{0.0, 0.0}}});
          }));
    }
    menu.addSeparator();
    // The panel's check boxes, as checkable entries.
    const QJsonObject json = shown != nullptr ? shown->json : QJsonObject();
    const QJsonObject style = json.value(QStringLiteral("style")).toObject();
    const auto toggle = [this, viewId, &add](const QString& text, const QString& field, bool on) {
      QAction* action = add(text, [this, viewId, field, on] {
        const SheetView* v = m_sheetView->view(viewId);
        const QJsonObject command =
            viewEdit(m_drawing, viewId, field, on ? QStringLiteral("false") : QStringLiteral("true"),
                     v != nullptr ? v->json.value(QStringLiteral("style")).toObject() : QJsonObject());
        afterEvent([this, command] { run(command); });
      });
      action->setCheckable(true);
      action->setChecked(on);
      return action;
    };
    // As in the panel (mitcad#2447): off and disabled where the view
    // draws no hidden edges, its tooltip saying why.
    const QString noHidden = noHiddenLinesReason(json);
    QAction* hidden = toggle(tr("Hidden Edges"), QStringLiteral("hidden_lines"),
                             noHidden.isEmpty() && style.value(QStringLiteral("hidden_lines")).toBool());
    if (!noHidden.isEmpty()) {
      hidden->setEnabled(false);
      hidden->setToolTip(noHidden);
      menu.setToolTipsVisible(true);
    }
    toggle(tr("Tangent Edges"), QStringLiteral("tangent_edges"), style.value(QStringLiteral("tangent_edges")).toBool());
    toggle(tr("Shaded"), QStringLiteral("shaded"), style.value(QStringLiteral("shaded")).toBool());
    // Edges (mitcad#4621), as in the panel: offered where the view is
    // shaded.
    if (style.value(QStringLiteral("shaded")).toBool()) {
      toggle(tr("Edges"), QStringLiteral("edges"), style.value(QStringLiteral("edges")).toBool(true));
    }
    // Thread Symbols (mitcad#4690), as in the panel: only of a view that
    // sees a thread.
    if (json.value(QStringLiteral("threaded")).toBool()) {
      toggle(tr("Thread Symbols"), QStringLiteral("thread_symbols"),
             json.value(QStringLiteral("thread_symbols")).toBool(true));
    }
    toggle(tr("Center Marks"), QStringLiteral("center_marks"), json.value(QStringLiteral("center_marks")).toBool());
    if (shown != nullptr && shown->type == QStringLiteral("section")) {
      toggle(tr("Hatching"), QStringLiteral("hatch"), json.value(QStringLiteral("hatch")).toBool(true));
    }
    // Show Zone in Label (mitcad#6959), as in the panel.
    if (shown != nullptr &&
        (shown->type == QStringLiteral("section") || shown->type == QStringLiteral("detail"))) {
      toggle(tr("Show Zone in Label"), QStringLiteral("show_zone"), json.value(QStringLiteral("show_zone")).toBool());
    }
    menu.addSeparator();
    addConversion(menu, entries, viewId); // mitcad#6966
    // Off the sheet, kept with its annotations (mitcad#2620); its eye in
    // the Drawings card shows it again.
    add(tr("Hide View"), later([this, viewId] { setItemHidden(m_drawing, viewId, 0, true); }));
    // To another sheet of the drawing, with everything on it (mitcad#6961).
    if (const QString text = addMoveToSheetEntry(menu, {viewId}); !text.isEmpty()) {
      entries << text;
    }
    add(tr("Delete View"), later([this, viewId] { deleteView(viewId); }));
  } else {
    add(tr("Sheet…"), later([this] { editSheet(); }));
    // An open drawing sketch would take its clicks (mitcad#6820).
    add(tr("Edit Title Block"), later([this] {
          afterOpenSketch(QStringLiteral("Edit Title Block"), [this] { editTitleBlock(m_sheet); });
        }));
    add(tr("Add Revision…"), later([this] { addRevision(); }));
    add(tr("Add Sheet…"), later([this] { addSheet(); }));
    // Snap to Grid, the drawing's (mitcad#4137), at hand while working.
    if (!m_cutSheet) {
      menu.addSeparator();
      const bool on = m_snapGrid;
      QAction* grid = add(tr("Snap to Grid"), later([this, on] { setSnapGrid(!on); }));
      grid->setCheckable(true);
      grid->setChecked(on);
    }
  }
  // Copy and Paste (mitcad#3651), last: what is selected to the clipboard,
  // a copy pasted where the menu was opened on the blank sheet.
  menu.addSeparator();
  if (count > 0) {
    add(tr("Copy"), later([this] { copySelection(); }));
  } else {
    QAction* paste = menu.addAction(tr("Paste"), this, later([this, at] { pasteItems(at); }));
    paste->setEnabled(canPaste());
    entries << (paste->isEnabled() ? paste->text() : QStringLiteral("%1 (disabled)").arg(paste->text()));
  }
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(entries.join(QStringLiteral(" | ")));
  execMenu(&menu, global);
}

QJsonObject DrawingWorkspace::edgeAt(int view, QPointF at) {
  // A job computes the model: no question now, so no entry.
  if (m_cutSheet || m_host.modelBusy()) {
    return {};
  }
  const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                          {QStringLiteral("drawing"), m_drawing},
                          {QStringLiteral("sheet"), m_sheet},
                          {QStringLiteral("view"), view},
                          {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                          {QStringLiteral("want"), QStringLiteral("edge")}};
  try {
    const QJsonObject pick = readModel().queryObject(query).value(QStringLiteral("pick")).toObject();
    if (!pick.value(QStringLiteral("edge")).toString().isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drawing edge under the pointer: %1").arg(compact(pick));
      return pick;
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing edge not found: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {};
}

void DrawingWorkspace::editLine(int view, const QJsonObject& pick) {
  const SheetView* shown = m_sheetView->view(view);
  const QJsonArray lines = shown != nullptr ? shown->json.value(QStringLiteral("lines")).toArray() : QJsonArray();
  QDialog dialog(this);
  dialog.setWindowTitle(tr("Edit Line"));
  auto* form = new QFormLayout(&dialog);
  // The edges of this view picked with Ctrl+click, this one among them
  // (mitcad#5933): Picked Edges first.
  const QList<QJsonObject> picked = pickedLineEdges(view, pick);
  // The edge, its body, or the component that places the body.
  QList<QPair<QString, QString>> targets;
  if (!picked.isEmpty()) {
    targets.append(qMakePair(QStringLiteral("edges"), tr("Picked Edges (%1)").arg(picked.size())));
  }
  targets.append(qMakePair(QStringLiteral("edge"), tr("This Edge")));
  targets.append(qMakePair(QStringLiteral("body"), tr("Its Body")));
  if (!pick.value(QStringLiteral("occurrence")).toString().isEmpty()) {
    targets.append(qMakePair(QStringLiteral("component"), tr("Its Component")));
  }
  QComboBox* target = comboOf(targets, picked.isEmpty() ? QStringLiteral("edge") : QStringLiteral("edges"));
  target->setObjectName(QStringLiteral("drawingLineTarget"));
  form->addRow(tr("Applies To"), target);
  QComboBox* widthBox = comboOf(widthChoices(), QStringLiteral("thick"));
  widthBox->setObjectName(QStringLiteral("drawingLineWidth"));
  form->addRow(tr("Width"), widthBox);
  QComboBox* patternBox = comboOf(patternChoices(), QStringLiteral("continuous"));
  patternBox->setObjectName(QStringLiteral("drawingLinePattern"));
  form->addRow(tr("Pattern"), patternBox);
  // Its color (mitcad#5933): Auto, the sheet's ink, or a drafting color.
  QComboBox* colorBox = colorCombo(m_sheetView->annotationColors(), QString(), false);
  colorBox->setObjectName(QStringLiteral("drawingLineColor"));
  form->addRow(tr("Color"), colorBox);
  // Cleared, the lines are left out of the view (mitcad#5933).
  auto* shownBox = new QCheckBox(tr("Show line"));
  shownBox->setObjectName(QStringLiteral("drawingLineShown"));
  shownBox->setToolTip(tr("Cleared, these lines are left out of the view, its prints and its exports"));
  form->addRow(shownBox);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* resetButton = buttons->addButton(tr("Reset to View Style"), QDialogButtonBox::ResetRole);
  resetButton->setObjectName(QStringLiteral("drawingLineReset"));
  resetButton->setToolTip(tr("Draws these lines as the view draws its other lines again"));
  bool resetChosen = false;
  // The view's choice for what it applies to, else its own visible lines
  // (wide, continuous, the sheet's ink, shown); Reset only where it has a
  // choice, or for the picked edges.
  const auto fill = [&lines, &pick, target, widthBox, patternBox, colorBox, shownBox, resetButton] {
    const QString of = target->currentData().toString();
    const bool edges = of == QStringLiteral("edges");
    const std::optional<LineLook> own = lineLookOf(lines, pick, edges ? QStringLiteral("edge") : of);
    const LineLook shown = own.value_or(LineLook());
    const auto choose = [](QComboBox* combo, const QString& value) {
      const int index = combo->findData(value);
      if (index >= 0) {
        combo->setCurrentIndex(index);
      }
    };
    choose(widthBox, shown.width);
    choose(patternBox, shown.pattern);
    choose(colorBox, shown.color == QStringLiteral("auto") ? QString() : shown.color);
    shownBox->setChecked(shown.shown);
    resetButton->setEnabled(own.has_value() || edges);
  };
  fill();
  connect(target, &QComboBox::currentIndexChanged, &dialog, fill);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(resetButton, &QPushButton::clicked, &dialog, [&dialog, &resetChosen] {
    resetChosen = true;
    dialog.accept();
  });
  form->addRow(buttons);
  qDebug().noquote() << QStringLiteral("Drawing line dialog opened: edge %1 of %2 in view %3 (%4 %5)")
                            .arg(pick.value(QStringLiteral("edge")).toString(),
                                 pick.value(QStringLiteral("body")).toString())
                            .arg(view)
                            .arg(widthBox->currentData().toString(), patternBox->currentData().toString())
                     // Its color, Show line and the picked edges (mitcad#5933).
                     + QStringLiteral(" color %1, %2, %3 picked edges")
                           .arg(colorBox->currentData().toString().isEmpty() ? QStringLiteral("auto")
                                                                             : colorBox->currentData().toString(),
                                shownBox->isChecked() ? QStringLiteral("shown") : QStringLiteral("hidden"))
                           .arg(picked.size());
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  LineLook look;
  look.width = widthBox->currentData().toString();
  look.pattern = patternBox->currentData().toString();
  look.color = colorBox->currentData().toString();
  if (look.color.isEmpty()) {
    look.color = QStringLiteral("auto");
  }
  look.shown = shownBox->isChecked();
  const QString of = target->currentData().toString();
  const QJsonObject command = of == QStringLiteral("edges")
                                  ? lineLookEdit(m_drawing, view, pick, QStringLiteral("edge"), look, resetChosen, picked)
                                  : lineLookEdit(m_drawing, view, pick, of, look, resetChosen);
  // The picked edges are done with.
  clearLineEdges();
  if (!command.isEmpty()) {
    run(command);
  }
}

bool DrawingWorkspace::toggleLineEdge(int view, QPointF at) {
  if (m_cutSheet || m_host.modelBusy()) {
    return false;
  }
  const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                          {QStringLiteral("drawing"), m_drawing},
                          {QStringLiteral("sheet"), m_sheet},
                          {QStringLiteral("view"), view},
                          {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                          {QStringLiteral("want"), QStringLiteral("edge")}};
  QJsonObject answer;
  try {
    answer = m_host.model().queryObject(query);
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing edge not found: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return false;
  }
  const QJsonObject pick = answer.value(QStringLiteral("pick")).toObject();
  if (pick.value(QStringLiteral("edge")).toString().isEmpty()) {
    return false;
  }
  // Another view's picked edges let go first: Edit Line changes one view's.
  if (view != m_lineEdgesView) {
    m_lineEdges.clear();
    m_lineEdgeMarks.clear();
    m_lineEdgesView = view;
  }
  qsizetype found = -1;
  for (qsizetype i = 0; i < m_lineEdges.size(); ++i) {
    if (sameEdgePick(m_lineEdges.at(i), pick)) {
      found = i;
      break;
    }
  }
  if (found >= 0) {
    m_lineEdges.removeAt(found);
    m_lineEdgeMarks.removeAt(found);
  } else {
    m_lineEdges.append(pick);
    m_lineEdgeMarks.append(answer.value(QStringLiteral("items")).toArray());
  }
  if (m_lineEdges.isEmpty()) {
    m_lineEdgesView = 0;
  }
  showPickMarks();
  qDebug().noquote() << QStringLiteral("Drawing edges picked: view %1: %2").arg(view).arg(m_lineEdges.size());
  return true;
}

void DrawingWorkspace::clearLineEdges() {
  if (m_lineEdges.isEmpty()) {
    return;
  }
  m_lineEdges.clear();
  m_lineEdgeMarks.clear();
  m_lineEdgesView = 0;
  m_sheetView->setPickMarks(QJsonArray());
  qDebug().noquote() << QStringLiteral("Drawing edges picked: none");
}

QList<QJsonObject> DrawingWorkspace::pickedLineEdges(int view, const QJsonObject& pick) const {
  const bool among = view == m_lineEdgesView && m_lineEdges.size() > 1 &&
                     std::any_of(m_lineEdges.cbegin(), m_lineEdges.cend(),
                                 [&pick](const QJsonObject& edge) { return sameEdgePick(edge, pick); });
  return among ? m_lineEdges : QList<QJsonObject>();
}

void DrawingWorkspace::showPickMarks() {
  if (m_lineEdges.isEmpty()) {
    m_sheetView->setPickMarks(m_pickItems);
    return;
  }
  QJsonArray marks;
  for (const QJsonArray& items : std::as_const(m_lineEdgeMarks)) {
    for (const QJsonValue& item : items) {
      marks.append(item);
    }
  }
  m_sheetView->setPickMarks(marks);
}

void DrawingWorkspace::openHiddenEdges(int view, const QWidget* button) {
  const SheetView* shown = m_sheetView->view(view);
  const auto hidden = shown != nullptr ? hiddenEdges(shown->json) : QList<QPair<QString, QJsonObject>>();
  if (hidden.isEmpty() || button == nullptr) {
    return;
  }
  auto* menu = new QMenu(this);
  menu->setObjectName(QStringLiteral("drawingHiddenEdgesMenu"));
  menu->setAttribute(Qt::WA_DeleteOnClose);
  // After the menu: the command redraws the sheet and rebuilds the panel.
  const auto show = [this, view](const QList<QJsonObject>& edges) {
    return [this, view, edges] {
      const QJsonObject command = edgesShown(m_drawing, view, edges, true);
      QTimer::singleShot(0, this, [this, command] { run(command); });
    };
  };
  QStringList names;
  QList<QJsonObject> all;
  for (const auto& [name, edge] : hidden) {
    QString text = name;
    // A name's & is no mnemonic.
    text.replace(QLatin1Char('&'), QStringLiteral("&&"));
    QAction* action = menu->addAction(text, this, show({edge}));
    action->setData(edge);
    names << name;
    all.append(edge);
  }
  if (all.size() > 1) {
    menu->addSeparator();
    menu->addAction(tr("Show All"), this, show(all));
  }
  // Which edge an entry is: marked where the view would draw it.
  connect(menu, &QMenu::hovered, this, [this, view](const QAction* action) {
    const QJsonObject edge = action->data().toJsonObject();
    if (edge.isEmpty() || m_host.modelBusy()) {
      showPickMarks();
      return;
    }
    const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                            {QStringLiteral("drawing"), m_drawing},
                            {QStringLiteral("sheet"), m_sheet},
                            {QStringLiteral("view"), view},
                            {QStringLiteral("pick"), edge},
                            {QStringLiteral("want"), QStringLiteral("edge")}};
    try {
      m_sheetView->setPickMarks(readModel().queryObject(query).value(QStringLiteral("items")).toArray());
      qDebug().noquote() << QStringLiteral("Drawing hidden edge marked: %1").arg(action->text());
    } catch (const std::exception& e) {
      showPickMarks();
      qDebug().noquote() << QStringLiteral("Drawing hidden edge not marked: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
  });
  connect(menu, &QMenu::aboutToHide, this, [this] { showPickMarks(); });
  qDebug().noquote() << QStringLiteral("Drawing hidden edges of view %1: %2")
                            .arg(view)
                            .arg(names.join(QStringLiteral(" | ")));
  menu->popup(button->mapToGlobal(QPoint(0, button->height())));
}

QJsonObject DrawingWorkspace::centerMarkAt(int view, QPointF at) {
  if (m_cutSheet || m_host.modelBusy()) {
    return {};
  }
  // As near as a few pixels on the screen, at least half a millimetre.
  const double within = std::max(0.5, 5.0 / std::max(m_sheetView->zoom(), 1e-6));
  const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_center_mark")},
                          {QStringLiteral("drawing"), m_drawing},
                          {QStringLiteral("view"), view},
                          {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                          {QStringLiteral("within"), within}};
  try {
    const QJsonObject mark = m_host.model().queryObject(query).value(QStringLiteral("mark")).toObject();
    if (!mark.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drawing center mark under the pointer: %1").arg(compact(mark));
    }
    return mark;
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing center mark not found: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {};
}

QJsonObject DrawingWorkspace::bodyAt(int view, QPointF at) {
  if (m_cutSheet || m_host.modelBusy()) {
    return {};
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_body_at")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("view"), view},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}}};
  // The bodies of the edges picked with Ctrl+click.
  if (view == m_lineEdgesView && m_lineEdges.size() > 1) {
    QJsonArray picked;
    for (const QJsonObject& edge : std::as_const(m_lineEdges)) {
      QJsonObject body{{QStringLiteral("body"), edge.value(QStringLiteral("body"))}};
      const QString occurrence = edge.value(QStringLiteral("occurrence")).toString();
      if (!occurrence.isEmpty()) {
        body.insert(QStringLiteral("occurrence"), occurrence);
      }
      picked.append(body);
    }
    query.insert(QStringLiteral("picked"), picked);
  }
  try {
    const QJsonObject found = m_host.model().queryObject(query);
    if (!found.value(QStringLiteral("body")).toString().isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drawing body under the pointer: %1").arg(compact(found));
      return found;
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing body not found: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {};
}

bool DrawingWorkspace::addHiding(QMenu& menu, QStringList& entries, int view, QPointF at) {
  // After the menu: the command redraws the sheet.
  const auto send = [this](const QJsonObject& command) {
    return [this, command] {
      if (!command.isEmpty()) {
        QTimer::singleShot(0, this, [this, command] { run(command); });
      }
    };
  };
  bool added = false;
  const QJsonObject found = bodyAt(view, at);
  const QJsonObject others = found.value(QStringLiteral("other_views")).toObject();
  const auto addHide = [&](const QString& text, const QString& what) {
    const QJsonArray placements = found.value(what).toArray();
    if (placements.isEmpty()) {
      return;
    }
    QMenu* hide = menu.addMenu(text);
    hide->setToolTipsVisible(true);
    entries << text;
    hide->addAction(tr("In This View"), this, send(placementsEdit(m_drawing, view, true, placements, QStringLiteral("this"))));
    hide->addAction(tr("In All Views"), this, send(placementsEdit(m_drawing, view, true, placements, QStringLiteral("all"))));
    QAction* rest = hide->addAction(tr("In All Other Views"), this,
                                    send(placementsEdit(m_drawing, view, true, placements, QStringLiteral("others"))));
    if (others.value(what).toInt() == 0) {
      rest->setEnabled(false);
      rest->setToolTip(tr("No other view of the drawing shows it"));
    }
    added = true;
  };
  const int bodies = static_cast<int>(found.value(QStringLiteral("bodies")).toArray().size());
  const int components = static_cast<int>(found.value(QStringLiteral("components")).toArray().size());
  addHide(bodies > 1 ? tr("Hide Bodies (%n)", nullptr, bodies) : tr("Hide Body"), QStringLiteral("bodies"));
  addHide(components > 1 ? tr("Hide Components (%n)", nullptr, components) : tr("Hide Component"),
          QStringLiteral("components"));
  // What the view hides on its own, by name.
  const SheetView* shown = m_sheetView->view(view);
  const auto hidden = shown != nullptr ? hiddenPlacements(shown->json) : QList<QPair<QString, QJsonObject>>();
  if (!hidden.isEmpty()) {
    QMenu* show = menu.addMenu(tr("Show Hidden"));
    entries << tr("Show Hidden");
    for (const auto& [name, placement] : hidden) {
      QString text = name;
      // A name's & is no mnemonic.
      text.replace(QLatin1Char('&'), QStringLiteral("&&"));
      show->addAction(text, this,
                      send(placementsEdit(m_drawing, view, false, QJsonArray{placement}, QStringLiteral("this"))));
    }
    show->addSeparator();
    show->addAction(tr("Show All"), this, send(placementsShowAll(m_drawing, view)));
    added = true;
  }
  return added;
}

QJsonObject DrawingWorkspace::hatchAt(int view, QPointF at) {
  if (m_cutSheet || m_host.modelBusy()) {
    return {};
  }
  const QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_hatch")},
                          {QStringLiteral("drawing"), m_drawing},
                          {QStringLiteral("view"), view},
                          {QStringLiteral("at"), QJsonArray{at.x(), at.y()}}};
  try {
    const QJsonObject found = readModel().queryObject(query);
    if (!found.value(QStringLiteral("body")).toString().isEmpty()) {
      qDebug().noquote() << QStringLiteral("Drawing body under the pointer: %1").arg(compact(found));
      return found;
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Drawing body not found: %1").arg(logname::text(QString::fromUtf8(e.what())));
  }
  return {};
}

void DrawingWorkspace::editHatch(int view, const QJsonObject& found) {
  QDialog dialog(this);
  dialog.setWindowTitle(tr("Edit Hatching"));
  auto* form = new QFormLayout(&dialog);
  // The body, or the component that places it.
  QList<QPair<QString, QString>> targets{{QStringLiteral("body"), tr("Its Body")}};
  if (!found.value(QStringLiteral("occurrence")).toString().isEmpty()) {
    targets.append(qMakePair(QStringLiteral("component"), tr("Its Component")));
  }
  QComboBox* target = comboOf(targets, QStringLiteral("body"));
  target->setObjectName(QStringLiteral("drawingHatchTarget"));
  form->addRow(tr("Applies To"), target);
  QComboBox* sectionBox = comboOf({{QStringLiteral("auto"), tr("Automatic")},
                                   {QStringLiteral("yes"), tr("Cut")},
                                   {QStringLiteral("no"), tr("Not Sectioned")}},
                                  QStringLiteral("auto"));
  sectionBox->setObjectName(QStringLiteral("drawingHatchSectioned"));
  sectionBox->setToolTip(tr("Not Sectioned draws the body whole, without hatching"));
  form->addRow(tr("Section"), sectionBox);
  QComboBox* angleBox = comboOf({{QStringLiteral("auto"), tr("Automatic")},
                                 {QStringLiteral("45"), tr("45°")},
                                 {QStringLiteral("135"), tr("135°")}},
                                QStringLiteral("auto"));
  angleBox->setObjectName(QStringLiteral("drawingHatchAngle"));
  form->addRow(tr("Angle"), angleBox);
  auto* spacingBox = new QDoubleSpinBox;
  spacingBox->setObjectName(QStringLiteral("drawingHatchSpacing"));
  spacingBox->setRange(0.0, 20.0);
  spacingBox->setDecimals(2);
  spacingBox->setSingleStep(0.5);
  spacingBox->setSuffix(QStringLiteral(" mm"));
  spacingBox->setSpecialValueText(tr("Automatic"));
  form->addRow(tr("Spacing"), spacingBox);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* resetButton = buttons->addButton(tr("Reset to Sheet Hatching"), QDialogButtonBox::ResetRole);
  resetButton->setObjectName(QStringLiteral("drawingHatchReset"));
  resetButton->setToolTip(tr("Hatches this body as the sheet does by itself again"));
  bool resetChosen = false;
  // The sheet's choice for what it applies to, else automatic; Reset only
  // where it has one.
  const auto fill = [&found, target, sectionBox, angleBox, spacingBox, resetButton] {
    const HatchChoiceText own = hatchChoiceOf(found, target->currentData().toString());
    const auto choose = [](QComboBox* combo, const QString& value) {
      const int index = combo->findData(value);
      if (index >= 0) {
        combo->setCurrentIndex(index);
      }
    };
    choose(sectionBox, own.sectioned);
    choose(angleBox, own.angle);
    spacingBox->setValue(own.spacing);
    resetButton->setEnabled(own.chosen);
  };
  fill();
  connect(target, &QComboBox::currentIndexChanged, &dialog, fill);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(resetButton, &QPushButton::clicked, &dialog, [&dialog, &resetChosen] {
    resetChosen = true;
    dialog.accept();
  });
  form->addRow(buttons);
  qDebug().noquote() << QStringLiteral("Drawing hatch dialog opened: body %1 in view %2")
                            .arg(found.value(QStringLiteral("body")).toString())
                            .arg(view);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const QJsonObject command =
      hatchEdit(m_drawing, view, found, target->currentData().toString(), angleBox->currentData().toString(),
                spacingBox->value(), sectionBox->currentData().toString(), resetChosen);
  if (!command.isEmpty()) {
    run(command);
  }
}

void DrawingWorkspace::logLines(const QJsonObject& sheet) {
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList views;
  for (const QJsonValue& value : sheet.value(QStringLiteral("views")).toArray()) {
    const QJsonObject view = value.toObject();
    const QJsonArray lines = view.value(QStringLiteral("lines")).toArray();
    if (!lines.isEmpty()) {
      views << QStringLiteral("view %1: %2").arg(view.value(QStringLiteral("id")).toInt()).arg(lineStylesText(lines));
    }
  }
  const QString text =
      QStringLiteral("Drawing lines: %1").arg(views.isEmpty() ? QStringLiteral("none") : views.join(QStringLiteral(" | ")));
  if (text != m_loggedLines) {
    m_loggedLines = text;
    qDebug().noquote() << text;
  }
  // What each view hides on its own (mitcad#6258), once when it changes.
  QStringList hiding;
  for (const QJsonValue& value : sheet.value(QStringLiteral("views")).toArray()) {
    const QJsonObject view = value.toObject();
    QStringList names;
    for (const auto& row : hiddenPlacements(view)) {
      names << row.first;
    }
    if (!names.isEmpty()) {
      hiding << QStringLiteral("view %1: %2").arg(view.value(QStringLiteral("id")).toInt()).arg(names.join(QStringLiteral(", ")));
    }
  }
  const QString hiddenInViews = hiding.isEmpty() ? QStringLiteral("none") : hiding.join(QStringLiteral(" | "));
  if (hiddenInViews != m_loggedHidden) {
    m_loggedHidden = hiddenInViews;
    qDebug().noquote() << QStringLiteral("Drawing hidden in views: %1").arg(hiddenInViews);
  }
  // The Flat Pattern views drawn (mitcad#2280, mitcad#2446): each blank's
  // size and its bend lines, once when they change.
  QStringList flats;
  for (const QJsonValue& value : sheet.value(QStringLiteral("views")).toArray()) {
    const QJsonObject view = value.toObject();
    const QJsonObject pattern = view.value(QStringLiteral("flat_pattern")).toObject();
    if (pattern.isEmpty()) {
      continue;
    }
    const QJsonArray size = pattern.value(QStringLiteral("size")).toArray();
    flats << QStringLiteral("view %1: %2, %3 x %4, %5 bend line(s) (%6 up, %7 down)")
                 .arg(view.value(QStringLiteral("id")).toInt())
                 .arg(pattern.value(QStringLiteral("name")).toString())
                 .arg(size.at(0).toDouble(), 0, 'f', 2)
                 .arg(size.at(1).toDouble(), 0, 'f', 2)
                 .arg(pattern.value(QStringLiteral("bend_lines")).toArray().size())
                 .arg(pattern.value(QStringLiteral("up")).toInt())
                 .arg(pattern.value(QStringLiteral("down")).toInt());
  }
  const QString flatText = QStringLiteral("Drawing Flat Pattern views: %1")
                               .arg(flats.isEmpty() ? QStringLiteral("none") : flats.join(QStringLiteral(" | ")));
  if (flatText != m_loggedFlats) {
    m_loggedFlats = flatText;
    qDebug().noquote() << flatText;
  }
  // The pens the views' lines are drawn with.
  QStringList pens;
  for (const QJsonValue& value : sheet.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = value.toObject();
    if (group.value(QStringLiteral("class")).toString() != QStringLiteral("view")) {
      continue;
    }
    for (const QJsonValue& item : group.value(QStringLiteral("items")).toArray()) {
      const QString pen = item.toObject().value(QStringLiteral("pen")).toString();
      if (!pen.isEmpty() && !pens.contains(pen)) {
        pens << pen;
      }
    }
  }
  pens.sort();
  const QString used =
      QStringLiteral("Drawing view pens: %1").arg(pens.isEmpty() ? QStringLiteral("none") : pens.join(QStringLiteral(", ")));
  if (used != m_loggedPens) {
    m_loggedPens = used;
    qDebug().noquote() << used;
  }
  // The lines drawn with the hidden pen, per view's group: how many, and
  // from where to where they reach across the sheet, mm (mitcad#5377: the
  // UI tests tell by it whose hidden edges a view draws).
  QStringList hiddenLines;
  for (const QJsonValue& value : sheet.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = value.toObject();
    if (group.value(QStringLiteral("class")).toString() != QStringLiteral("view")) {
      continue;
    }
    int count = 0;
    double from = 0.0;
    double to = 0.0;
    for (const QJsonValue& entry : group.value(QStringLiteral("items")).toArray()) {
      const QJsonObject line = entry.toObject();
      if (line.value(QStringLiteral("pen")).toString() != QStringLiteral("hidden")) {
        continue;
      }
      const QJsonValue points =
          line.contains(QStringLiteral("line")) ? line.value(QStringLiteral("line")) : line.value(QStringLiteral("polyline"));
      bool counted = false;
      for (const QJsonValue& point : points.toArray()) {
        const double x = point.toArray().at(0).toDouble();
        if (count == 0 && !counted) {
          from = x;
          to = x;
        }
        from = std::min(from, x);
        to = std::max(to, x);
        counted = true;
      }
      count += counted ? 1 : 0;
    }
    if (count > 0) {
      hiddenLines << QStringLiteral("%1 %2, x from %3 to %4 mm")
                         .arg(group.value(QStringLiteral("id")).toString())
                         .arg(count)
                         .arg(from, 0, 'f', 1)
                         .arg(to, 0, 'f', 1);
    }
  }
  const QString hiddenText = QStringLiteral("Drawing hidden lines: %1")
                                 .arg(hiddenLines.isEmpty() ? QStringLiteral("none") : hiddenLines.join(QStringLiteral(" | ")));
  if (hiddenText != m_loggedHiddenLines) {
    m_loggedHiddenLines = hiddenText;
    qDebug().noquote() << hiddenText;
  }
  // The widths the sheet draws its thin, thick and extra thick lines with,
  // paper mm, from the pens the drawing query gives (mitcad#4870: the
  // drawing's Line Widths), once when they change.
  const QJsonObject penTable = sheet.value(QStringLiteral("pens")).toObject();
  if (!penTable.isEmpty()) {
    QStringList widths;
    for (const QString& name : {QStringLiteral("thin"), QStringLiteral("thick"), QStringLiteral("extra_thick")}) {
      const double width = penTable.value(name).toObject().value(QStringLiteral("width")).toDouble();
      widths << QStringLiteral("%1 %2").arg(name, QString::number(width, 'g', 6));
    }
    const QString penWidths = QStringLiteral("Drawing pen widths: %1").arg(widths.join(QStringLiteral(", ")));
    if (penWidths != m_loggedPenWidths) {
      m_loggedPenWidths = penWidths;
      qDebug().noquote() << penWidths;
    }
  }
  // The dimensions' values and the angles they are written at, with the
  // drawing's standard (mitcad#2047: horizontal under ASME).
  QStringList dimensions;
  for (const QJsonValue& value : sheet.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = value.toObject();
    if (group.value(QStringLiteral("class")).toString() != QStringLiteral("dimension")) {
      continue;
    }
    for (const QJsonValue& item : group.value(QStringLiteral("items")).toArray()) {
      const QJsonObject entry = item.toObject();
      if (entry.contains(QStringLiteral("text"))) {
        const long degrees = std::lround(qRadiansToDegrees(entry.value(QStringLiteral("angle")).toDouble()));
        dimensions << QStringLiteral("%1 %2 at %3°")
                          .arg(group.value(QStringLiteral("id")).toString(), entry.value(QStringLiteral("text")).toString())
                          .arg(degrees);
        break;
      }
    }
  }
  const QString written = QStringLiteral("Drawing dimension texts (%1): %2")
                              .arg(m_answer.value(QStringLiteral("standard")).toString(QStringLiteral("iso")),
                                   dimensions.isEmpty() ? QStringLiteral("none") : dimensions.join(QStringLiteral(", ")));
  if (written != m_loggedDimensions) {
    m_loggedDimensions = written;
    qDebug().noquote() << written;
  }
  // Each view's label: its height and its box's lower left corner, sheet
  // mm (mitcad#4360: the drawing's View Label Height).
  QStringList labels;
  for (const QJsonValue& value : sheet.value(QStringLiteral("views")).toArray()) {
    const QJsonObject view = value.toObject();
    const QJsonArray box = view.value(QStringLiteral("label_box")).toArray();
    if (box.size() != 2) {
      continue;
    }
    const QJsonArray lo = box.at(0).toArray();
    const QJsonArray hi = box.at(1).toArray();
    labels << QStringLiteral("view %1 %2 high at %3,%4")
                  .arg(view.value(QStringLiteral("id")).toInt())
                  .arg(hi.at(1).toDouble() - lo.at(1).toDouble(), 0, 'f', 1)
                  .arg(lo.at(0).toDouble(), 0, 'f', 1)
                  .arg(lo.at(1).toDouble(), 0, 'f', 1);
  }
  const QString boxes = QStringLiteral("Drawing view label boxes: %1")
                            .arg(labels.isEmpty() ? QStringLiteral("none") : labels.join(QStringLiteral(", ")));
  if (boxes != m_loggedLabels) {
    m_loggedLabels = boxes;
    qDebug().noquote() << boxes;
  }
  // Each dimension's lines, its extension lines among them (mitcad#4359:
  // the drawing's Extension Line Gap), start>end in sheet mm.
  QStringList lineGroups;
  for (const QJsonValue& value : sheet.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = value.toObject();
    if (group.value(QStringLiteral("class")).toString() != QStringLiteral("dimension")) {
      continue;
    }
    QStringList lines;
    for (const QJsonValue& item : group.value(QStringLiteral("items")).toArray()) {
      const QJsonArray line = item.toObject().value(QStringLiteral("line")).toArray();
      if (line.size() != 2) {
        continue;
      }
      const QJsonArray from = line.at(0).toArray();
      const QJsonArray to = line.at(1).toArray();
      lines << QStringLiteral("%1,%2>%3,%4")
                   .arg(from.at(0).toDouble(), 0, 'f', 2)
                   .arg(from.at(1).toDouble(), 0, 'f', 2)
                   .arg(to.at(0).toDouble(), 0, 'f', 2)
                   .arg(to.at(1).toDouble(), 0, 'f', 2);
    }
    lineGroups << QStringLiteral("%1 %2").arg(group.value(QStringLiteral("id")).toString(), lines.join(QLatin1Char(' ')));
  }
  const QString drawnLines = QStringLiteral("Drawing dimension lines: %1")
                                 .arg(lineGroups.isEmpty() ? QStringLiteral("none") : lineGroups.join(QStringLiteral("; ")));
  if (drawnLines != m_loggedDimensionLines) {
    m_loggedDimensionLines = drawnLines;
    qDebug().noquote() << drawnLines;
  }
}

void DrawingWorkspace::afterEvent(std::function<void()> call) {
  afterEventWhenReadable(m_host, this, std::move(call));
}

const CommandContext& DrawingWorkspace::readModel() const {
  refuseWhileHeld(m_host);
  return m_host.model();
}

bool DrawingWorkspace::run(const QJsonObject& command, QJsonObject* result) {
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    return false;
  }
  qDebug().noquote() << QStringLiteral("Drawing command: %1").arg(compact(command));
  // The main window refreshes the scene after it, and so the sheet.
  // (Its views' projections are logged as it answers: MainWindow::runCommand.)
  if (!m_host.runModelCommand(command, result)) {
    if (!m_host.lastCancelled()) {
      qDebug().noquote() << QStringLiteral("Drawing command refused: %1").arg(logname::text(m_host.lastError()));
      setStatus(mitcad::modelMessage(m_host.lastError()), true);
    }
    // Nothing to time to the screen (mitcad#4659).
    m_sheetView->clearEdit();
    return false;
  }
  return true;
}

void DrawingWorkspace::modelJobStarted(const QString& label) {
  // A drawing command (mitcad#4659): from the UI, a script or a test's
  // model command alike, timed to the sheet's paint.
  if (!isOpen()) {
    return;
  }
  if (label.startsWith(QStringLiteral("edit_drawing")) || label.startsWith(QStringLiteral("add_drawing")) ||
      label.startsWith(QStringLiteral("delete_drawing")) || label.startsWith(QStringLiteral("convert_drawing"))) {
    m_sheetView->markEdit(label);
  }
}

void DrawingWorkspace::editSheet() {
  if (m_sawPlan) {
    editSawPlan();
    return;
  }
  if (m_cutSheet) {
    editCutSheet();
    return;
  }
  const QString drawing = m_drawing;
  const int index = m_sheet;
  QJsonObject command;
  if (!askSheet(tr("Sheet"), m_answer.value(QStringLiteral("sheets")).toArray().at(index).toObject(), &command)) {
    return;
  }
  command.insert(QStringLiteral("cmd"), QStringLiteral("edit_drawing_sheet"));
  command.insert(QStringLiteral("drawing"), drawing);
  command.insert(QStringLiteral("sheet"), index);
  run(command);
}

bool DrawingWorkspace::askSheet(const QString& heading, const QJsonObject& sheet, QJsonObject* fields) {
  const QJsonObject block = sheet.value(QStringLiteral("title_block")).toObject();
  QDialog dialog(this);
  dialog.setWindowTitle(heading);
  auto* form = new QFormLayout(&dialog);
  // Its template (mitcad#707 phase 4): one of the libraries', or the one it
  // has when they no longer have it, or the simple title block.
  const QList<TemplateChoice> choices = availableTemplates(m_host);
  const QJsonObject ownTemplate = sheet.value(QStringLiteral("template")).toObject();
  const QString currentTemplate = ownTemplate.value(QStringLiteral("choice")).toString();
  auto* templateBox = new QComboBox;
  templateBox->setObjectName(QStringLiteral("drawingSheetTemplate"));
  for (const TemplateChoice& choice : choices) {
    templateBox->addItem(choice.label, choice.choice);
  }
  int templateAt = templateIndex(choices, currentTemplate);
  if (templateAt < 0) {
    templateBox->insertItem(0, ownTemplate.value(QStringLiteral("name")).toString(), currentTemplate);
    templateAt = 0;
  }
  templateBox->setCurrentIndex(templateAt);
  form->addRow(tr("&Template"), templateBox);
  // A named size or Custom: its width and height as the sheet lies
  // (mitcad#1625).
  SheetSizeRows sizes(form, QStringLiteral("drawingSheetSize"));
  const QString size = sheet.value(QStringLiteral("size")).toString();
  sizes.set(size == QStringLiteral("custom")
                ? sheetSizeText(QJsonObject{{QStringLiteral("width"), sheet.value(QStringLiteral("width"))},
                                            {QStringLiteral("height"), sheet.value(QStringLiteral("height"))}})
                : size);
  QComboBox* orientation = comboOf({{QStringLiteral("landscape"), tr("Landscape")}, {QStringLiteral("portrait"), tr("Portrait")}},
                                   sheet.value(QStringLiteral("orientation")).toString());
  form->addRow(tr("Orientation"), orientation);
  orientation->setObjectName(QStringLiteral("drawingSheetOrientation"));
  sizes.linkOrientation(orientation);
  // The sheet's scale (mitcad#8198): the ratio that its first base view
  // starts at, Fit the Sheet for none; on a sheet with views that of the
  // view that gives it, which the views at the sheet's scale follow. As the
  // view panel's Scale, any ratio can be typed.
  const QJsonObject scaleView = sheetScaleSource(sheet, true);
  const bool scaled = scaleView.contains(QStringLiteral("id"));
  const QString ownUnits = sheet.value(QStringLiteral("units")).toString();
  const QString unit = ownUnits.isEmpty() ? m_host.model().lengthUnit() : ownUnits;
  QList<QPair<QString, QString>> scaleList =
      scaleChoices(true, unit == QStringLiteral("in") || unit == QStringLiteral("ft"));
  if (scaled) {
    scaleList.removeFirst(); // Fit the Sheet is a view's, in its own panel
  }
  QComboBox* scale = comboOf(scaleList, scaleView.value(QStringLiteral("scale_text")).toString());
  scale->setObjectName(QStringLiteral("drawingSheetScale"));
  scale->setToolTip(scaled ? tr("The scale of the view the title block names, and of the views at the sheet's scale")
                           : tr("What the first base view starts at; Fit the Sheet picks one that fits when it is placed"));
  scale->setEditable(true);
  scale->setInsertPolicy(QComboBox::NoInsert);
  scale->setCompleter(nullptr); // as watchScale: "1" is 1:1, not 10:1
  const QString shownScale = scale->currentText();
  form->addRow(tr("Scale"), scale);
  QLabel* scaleProblem = sheetstock::problemLabel(QStringLiteral("drawingSheetScaleProblem"));
  form->addRow(scaleProblem);
  sheetstock::showProblem(scaleProblem, QString());
  connect(scale, &QComboBox::currentTextChanged, &dialog,
          [scaleProblem] { sheetstock::showProblem(scaleProblem, QString()); });
  QComboBox* projection =
      comboOf({{QStringLiteral("third_angle"), tr("Third Angle")}, {QStringLiteral("first_angle"), tr("First Angle")}},
              sheet.value(QStringLiteral("projection")).toString());
  projection->setObjectName(QStringLiteral("drawingSheetProjection"));
  form->addRow(tr("Projection"), projection);
  // Another template brings its size and projection method, as in Create
  // Drawing (mitcad#725); the projected views turn with the method, the
  // sections and details drawn on them following (mitcad#729).
  connect(templateBox, &QComboBox::currentIndexChanged, &dialog, [templateBox, &sizes, projection, &choices] {
    const int at = templateIndex(choices, templateBox->currentData().toString());
    if (at < 0) {
      return;
    }
    sizes.set(choices.at(at).size);
    const int method = projection->findData(choices.at(at).projection);
    if (method >= 0) {
      projection->setCurrentIndex(method);
    }
  });
  // The units of its dimensions and tables (mitcad#725): the design's, or
  // a length unit of its own.
  const QString sheetUnits = sheet.value(QStringLiteral("units")).toString();
  QComboBox* units = comboOf(lengthUnitChoices(tr("The Design's")), sheetUnits);
  units->setObjectName(QStringLiteral("drawingSheetUnits"));
  form->addRow(tr("&Units"), units);
  const auto field = [&form, &block](const QString& key, const QString& label, const QString& placeholder) {
    auto* edit = new QLineEdit(block.value(key).toString());
    edit->setPlaceholderText(placeholder);
    form->addRow(label, edit);
    return edit;
  };
  QLineEdit* title = field(QStringLiteral("title"), tr("Title"), tr("The design's name"));
  QLineEdit* number = field(QStringLiteral("number"), tr("Drawing Number"), QString());
  QLineEdit* author = field(QStringLiteral("author"), tr("Drawn By"), QString());
  QLineEdit* date = field(QStringLiteral("date"), tr("Date"), tr("Today"));
  // A template without a title block (mitcad#2325: Blank) hides the
  // block's fields; their values stay in the design. The sheet's own
  // template at first (its copy may have the block turned off in the
  // title block editor), another one chosen as the libraries give it.
  // Named for the UI tests (mitcad#4011: a Hangul title typed in Korean).
  title->setObjectName(QStringLiteral("drawingSheetTitle"));
  number->setObjectName(QStringLiteral("drawingSheetNumber"));
  author->setObjectName(QStringLiteral("drawingSheetAuthor"));
  date->setObjectName(QStringLiteral("drawingSheetDate"));
  // The template's own properties (mitcad#4505), each a field of its own
  // with the template's default as its placeholder; another template
  // chosen lists its own, what was typed kept by name.
  auto* propertyRows = new QWidget;
  propertyRows->setObjectName(QStringLiteral("drawingSheetProperties"));
  auto* propertyForm = new QFormLayout(propertyRows);
  propertyForm->setContentsMargins(0, 0, 0, 0);
  QHash<QString, QString> propertyValues;
  const QJsonObject sheetValues = block.value(QStringLiteral("properties")).toObject();
  for (auto it = sheetValues.constBegin(); it != sheetValues.constEnd(); ++it) {
    propertyValues.insert(it.key().trimmed().toLower(), it.value().toString());
  }
  QList<QPair<QString, QLineEdit*>> propertyEdits;
  const auto showProperties = [propertyForm, &propertyValues, &propertyEdits](const QStringList& names,
                                                                              const QStringList& defaults) {
    for (const auto& [name, edit] : propertyEdits) {
      propertyValues.insert(name.trimmed().toLower(), edit->text());
    }
    propertyEdits.clear();
    while (propertyForm->rowCount() > 0) {
      propertyForm->removeRow(0);
    }
    for (int i = 0; i < static_cast<int>(names.size()); ++i) {
      auto* edit = new QLineEdit(propertyValues.value(names.at(i).trimmed().toLower()));
      edit->setObjectName(QStringLiteral("drawingSheetProperty%1").arg(i + 1));
      edit->setPlaceholderText(defaults.value(i));
      propertyForm->addRow(names.at(i), edit);
      propertyEdits.append({names.at(i), edit});
    }
    qDebug().noquote() << QStringLiteral("Drawing sheet dialog properties: %1")
                              .arg(names.isEmpty() ? QStringLiteral("none") : names.join(QStringLiteral(", ")));
  };
  {
    QStringList names;
    QStringList defaults;
    for (const QJsonValue& value : ownTemplate.value(QStringLiteral("properties")).toArray()) {
      names.append(value.toObject().value(QStringLiteral("name")).toString());
      defaults.append(value.toObject().value(QStringLiteral("default")).toString());
    }
    showProperties(names, defaults);
  }
  form->addRow(propertyRows);
  const QList<QWidget*> blockFields{title, number, author, date, propertyRows};
  bool blockShown = ownTemplate.value(QStringLiteral("show_title_block")).toBool(true);
  const auto showBlockFields = [form, blockFields, &blockShown](bool shown, bool initial) {
    if (!initial && shown == blockShown) {
      return;
    }
    blockShown = shown;
    for (QWidget* edit : blockFields) {
      form->setRowVisible(edit, shown);
    }
    qDebug().noquote() << QStringLiteral("Drawing sheet dialog title block fields: %1")
                              .arg(shown ? QStringLiteral("shown") : QStringLiteral("hidden"));
  };
  showBlockFields(blockShown, true);
  connect(templateBox, &QComboBox::currentIndexChanged, &dialog,
          [templateBox, &choices, showBlockFields, showProperties, currentTemplate, ownTemplate] {
            const QString chosen = templateBox->currentData().toString();
            const int at = templateIndex(choices, chosen);
            if (at >= 0) {
              showBlockFields(choices.at(at).titleBlock, false);
            }
            // The sheet's own copy for its own template, else the
            // library's.
            QStringList names;
            QStringList defaults;
            if (chosen == currentTemplate) {
              for (const QJsonValue& value : ownTemplate.value(QStringLiteral("properties")).toArray()) {
                names.append(value.toObject().value(QStringLiteral("name")).toString());
                defaults.append(value.toObject().value(QStringLiteral("default")).toString());
              }
            } else if (at >= 0) {
              names = choices.at(at).properties;
              defaults = choices.at(at).propertyDefaults;
            }
            showProperties(names, defaults);
          });
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, [&dialog, scale, scaleProblem, &scaleList, &shownScale] {
    const QString text = scale->currentText().trimmed();
    if (text != shownScale && !scaleEntry(text, scaleList)) {
      qDebug().noquote() << QStringLiteral("Drawing scale refused: %1").arg(logname::text(text));
      sheetstock::showProblem(
          scaleProblem,
          tr("A scale is a ratio such as 2:3 or 1:1.5, or inches to feet such as 3/4\" = 1', not %1.").arg(text));
      scale->setFocus(Qt::OtherFocusReason);
      return;
    }
    dialog.accept();
  });
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  form->addRow(buttons);
  qDebug().noquote() << QStringLiteral("Drawing sheet dialog opened: %1").arg(sheet.value(QStringLiteral("size")).toString());
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Drawing sheet dialog cancelled");
    return false;
  }
  QJsonObject command{{QStringLiteral("size"), sizes.value()},
                      {QStringLiteral("orientation"), orientation->currentData().toString()},
                      {QStringLiteral("projection"), projection->currentData().toString()},
                      {QStringLiteral("units"), units->currentData().toString()}};
  // Only another scale is sent: one left as it is stays what it is, a
  // view's that is after its parent's too.
  if (const QString text = scale->currentText().trimmed(); text != shownScale) {
    command.insert(QStringLiteral("scale"), scaleEntry(text, scaleList).value_or(text));
  }
  // The block's fields hidden: their values are left as they are.
  if (blockShown) {
    QJsonObject values{{QStringLiteral("title"), title->text()},
                       {QStringLiteral("number"), number->text()},
                       {QStringLiteral("author"), author->text()},
                       {QStringLiteral("date"), date->text()}};
    // The template's own properties (mitcad#4505): each one listed, an
    // empty one cleared.
    if (!propertyEdits.isEmpty()) {
      QJsonObject properties;
      for (const auto& [name, edit] : propertyEdits) {
        properties.insert(name.trimmed(), edit->text().trimmed());
      }
      values.insert(QStringLiteral("properties"), properties);
    }
    command.insert(QStringLiteral("title_block"), values);
  }
  // A template another than its own: as the libraries give it now.
  const QString chosen = templateBox->currentData().toString();
  const int chosenAt = templateIndex(choices, chosen);
  if (chosen != currentTemplate && chosenAt >= 0) {
    command.insert(QStringLiteral("template"), choices.at(chosenAt).value);
  }
  *fields = command;
  return true;
}

void DrawingWorkspace::addSheet() {
  const QString drawing = m_drawing;
  QJsonObject command;
  // Asked first: Cancel leaves the drawing, and a title block being edited,
  // as they are (mitcad#8198).
  if (!askNewSheet(drawing, &command) || drawing != m_drawing) {
    return;
  }
  // The new sheet is shown: the title block edited is kept first
  // (mitcad#6418).
  if (!keepTitleBlock()) {
    return;
  }
  leaveOpenSketch(QStringLiteral("a new sheet"));
  QJsonObject result;
  if (run(command, &result)) {
    m_sheet = result.value(QStringLiteral("sheet")).toInt();
    // The tool's picks were on the sheet left (mitcad#759).
    dropPicks();
    refresh();
  }
}

bool DrawingWorkspace::askNewSheet(const QString& drawing, QJsonObject* command) {
  const std::optional<QJsonArray> sheets = sheetsOf(drawing);
  if (!sheets || sheets->isEmpty()) {
    return false;
  }
  // The last sheet's setup, as add_drawing_sheet takes it; the views are its
  // own, so its scale is the one chosen for the sheet itself.
  QJsonObject last = sheets->last().toObject();
  last.remove(QStringLiteral("views"));
  if (!askSheet(tr("Add Sheet"), last, command)) {
    return false;
  }
  command->insert(QStringLiteral("cmd"), QStringLiteral("add_drawing_sheet"));
  command->insert(QStringLiteral("drawing"), drawing);
  return true;
}

std::optional<QJsonArray> DrawingWorkspace::sheetsOf(const QString& drawing) {
  // The open drawing's from its answer, another drawing's asked for without
  // drawing them.
  if (drawing == m_drawing && !m_cutSheet) {
    return m_answer.value(QStringLiteral("sheets")).toArray();
  }
  try {
    return readModel()
        .queryObject({{QStringLiteral("query"), QStringLiteral("drawing")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("geometry"), false},
                      {QStringLiteral("cached"), true}})
        .value(QStringLiteral("sheets"))
        .toArray();
  } catch (const std::exception& e) {
    setStatus(mitcad::modelMessage(QString::fromUtf8(e.what())), true);
    return std::nullopt;
  }
}

void DrawingWorkspace::deleteSheet(int index) {
  // The sheet whose title block is edited: its changes go into it first,
  // as with Done (mitcad#6418), so that Undo brings the sheet back with
  // them. Refused, the sheet stays.
  if (m_blockEditor && index == m_blockSheet && !keepTitleBlock()) {
    return;
  }
  // The sheet shown stays shown (mitcad#759): the sheets after the one
  // deleted move up a place; the shown one deleted, the next one shows
  // (the one before when it was the last).
  const int shown = m_sheet;
  const int count = static_cast<int>(m_tabs->count()) - kFirstSheetTab;
  int after = shown;
  if (index < shown) {
    after = shown - 1;
  } else if (index == shown) {
    after = std::min(shown, count - 2);
    // The drawing's only sheet stays: its sketch then does too.
    if (count > 1) {
      leaveOpenSketch(QStringLiteral("its sheet deleted"));
    }
  }
  // The title block edited (mitcad#1841): a sheet before its sheet deleted,
  // its index moves up with it, so that Done writes the block onto the
  // sheet edited.
  const int blockSheet = m_blockSheet;
  if (m_blockEditor && index < m_blockSheet) {
    m_blockSheet = m_blockSheet - 1;
  }
  // Before the command: the refresh after it asks for this sheet.
  m_sheet = std::max(0, after);
  QJsonObject result;
  if (!run({{QStringLiteral("cmd"), QStringLiteral("delete_drawing_sheet")},
            {QStringLiteral("drawing"), m_drawing},
            {QStringLiteral("sheet"), index}},
           &result)) {
    m_sheet = shown;
    m_blockSheet = blockSheet;
    refresh();
    return;
  }
  if (index == shown) {
    // The tool's picks were on the sheet deleted.
    dropPicks();
  }
  if (index <= shown) {
    qDebug().noquote() << QStringLiteral("Drawing sheet %1 shown").arg(m_sheet + 1);
  }
  sayDeletedElsewhere(result);
}

void DrawingWorkspace::finishTabDrag() {
  const int from = m_tabDragSheet;
  const bool moved = m_tabsMoved;
  m_tabDragSheet = -1;
  m_tabsMoved = false;
  if (!moved) {
    return; // a click on the tab, or a drag that moved no tab
  }
  // The dragged tab's place now among the sheets' tabs (the Model tab,
  // wherever the drag left it, is none): its sheet's new place.
  int to = -1;
  int place = 0;
  for (int i = 0; i < m_tabs->count(); ++i) {
    const int sheet = m_tabs->tabData(i).toInt();
    if (sheet == kModelTabData) {
      continue;
    }
    if (sheet == from) {
      to = place;
    }
    ++place;
  }
  if (from < 0 || to < 0 || to == from || !isOpen() || m_cutSheet) {
    // Dropped back where it was: the tabs as the model has them.
    refresh();
    return;
  }
  moveSheet(from, to);
}

namespace {

// The place of the sheet at `index` once the sheet at `from` is moved to
// `to`: the moved one at `to`, the ones it passed one place toward where it
// was.
int sheetPlaceAfterMove(int index, int from, int to) {
  if (index == from) {
    return to;
  }
  if (from < to && index > from && index <= to) {
    return index - 1;
  }
  if (to < from && index >= to && index < from) {
    return index + 1;
  }
  return index;
}

} // namespace

void DrawingWorkspace::moveSheet(int from, int to) {
  const auto after = [from, to](int index) { return sheetPlaceAfterMove(index, from, to); };
  // The sheet shown stays shown at its new place, and a title block edited
  // stays on its sheet; set before the command, as the refresh after it
  // asks for the sheet shown.
  const int shown = m_sheet;
  const int blockSheet = m_blockSheet;
  m_sheet = after(shown);
  if (m_blockEditor) {
    m_blockSheet = after(blockSheet);
  }
  // The paper drawn last was the sheet's at its old place: a sheet the
  // refresh draws in a job shows its own paper meanwhile.
  m_drawnSheet.clear();
  if (!run({{QStringLiteral("cmd"), QStringLiteral("move_drawing_sheet")},
            {QStringLiteral("drawing"), m_drawing},
            {QStringLiteral("sheet"), from},
            {QStringLiteral("to"), to}})) {
    // Refused: the sheets and their tabs as they were.
    m_sheet = shown;
    m_blockSheet = blockSheet;
    refresh();
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing sheet %1 moved to %2, sheet %3 shown")
                            .arg(from + 1)
                            .arg(to + 1)
                            .arg(m_sheet + 1);
  emit sheetShown(m_sheet);
}

void DrawingWorkspace::dropPicks() {
  m_hoverTimer->stop();
  m_hoverView = -1;
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  const bool sheetPicks = m_sheetView->cancelPicks();
  const bool toolPicks = clearToolPicks();
  if (sheetPicks || toolPicks) {
    showHint(); // the tool's own hint again, not the placing one
  }
}

void DrawingWorkspace::sheetMenu(int index, const QPoint& at) {
  // No tab there (the bar's empty end, a scroll button): no menu, and none
  // of the 3D view's either (mitcad#3644).
  // A saw plan's pages are the plan's: none is renamed, copied or deleted.
  if (index < 0 || m_sawPlan) {
    qDebug().noquote() << QStringLiteral("Drawing sheet menu: none");
    return;
  }
  QMenu menu(this);
  const QStringList entries =
      addSheetActions(menu, m_drawing, index, m_tabs->tabText(index + kFirstSheetTab),
                      static_cast<int>(m_tabs->count()) - kFirstSheetTab,
                      m_answer.value(QStringLiteral("sheets"))
                          .toArray()
                          .at(index)
                          .toObject()
                          .value(QStringLiteral("template"))
                          .isObject(),
                      nullptr);
  qDebug().noquote() << QStringLiteral("Drawing sheet menu: sheet %1: %2")
                            .arg(index + 1)
                            .arg(entries.join(QStringLiteral(" | ")));
  execMenu(&menu, at);
}

QStringList DrawingWorkspace::addSheetActions(QMenu& menu, const QString& drawing, int index, const QString& name,
                                              int count, bool hasTemplate, const std::function<void()>& openDrawing) {
  QStringList entries;
  const auto listed = [&entries](const QAction* action) {
    entries << (action->isEnabled() ? action->text() : QStringLiteral("%1 (disabled)").arg(action->text()));
  };
  listed(menu.addAction(tr("Rename…"), this, [this, drawing, index, name] {
    bool accepted = false;
    const QString renamed = dialogText(this, tr("Rename Sheet"), tr("Name:"), name, &accepted);
    if (accepted && !renamed.trimmed().isEmpty()) {
      run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_sheet")},
           {QStringLiteral("drawing"), drawing},
           {QStringLiteral("sheet"), index},
           {QStringLiteral("name"), renamed.trimmed()}});
    }
  }));
  // The default names (Sheet1, Sheet2, …) in the sheets' order after they
  // were dragged (mitcad#3650); custom names stay.
  listed(menu.addAction(tr("Renumber Sheets"), this, [this, drawing] { renumberSheets(drawing); }));
  // A copy of the sheet right after it (mitcad#3651); a cut sheet keeps
  // its one sheet.
  QAction* duplicate =
      menu.addAction(tr("Duplicate Sheet"), this, [this, drawing, index] { duplicateSheet(drawing, index); });
  duplicate->setEnabled(drawing != m_drawing || !m_cutSheet);
  listed(duplicate);
  QAction* remove =
      menu.addAction(tr("Delete Sheet"), this, [this, drawing, index] { deleteSheetOf(drawing, index); });
  // The model keeps a drawing's only sheet.
  remove->setEnabled(count > 1);
  listed(remove);
  // On the sheet (mitcad#1625); after the menu, its drawing opened and the
  // sheet shown first.
  listed(menu.addAction(tr("Edit Title Block"), this, [this, drawing, index, openDrawing] {
    afterEvent([this, drawing, index, openDrawing] {
      if (drawing != m_drawing && openDrawing) {
        openDrawing();
      }
      if (drawing == m_drawing) {
        afterOpenSketch(QStringLiteral("Edit Title Block"), [this, index] { editTitleBlock(index); });
      }
    });
  }));
  QAction* save = menu.addAction(tr("Save as Template…"), this, [this, drawing, index] { saveTemplate(drawing, index); });
  save->setEnabled(hasTemplate);
  listed(save);
  // Beside it (mitcad#3855): a template made from a template file or a
  // drawing of one.
  listed(menu.addAction(tr("Import Template…"), this,
                        [this, drawing, index] { importTemplate(drawing, index); }));
  return entries;
}

void DrawingWorkspace::sheetRowMenu(const QString& drawing, int index, const QPoint& at,
                                    const std::function<void()>& openDrawing) {
  if (drawing.isEmpty() || index < 0) {
    return;
  }
  // The drawing's sheets as the model has them.
  const QJsonArray sheets = sheetsOf(drawing).value_or(QJsonArray());
  if (index >= sheets.size()) {
    return;
  }
  const QJsonObject sheet = sheets.at(index).toObject();
  QMenu menu(this);
  QStringList entries = addSheetActions(menu, drawing, index, sheet.value(QStringLiteral("name")).toString(),
                                        static_cast<int>(sheets.size()),
                                        sheet.value(QStringLiteral("template")).isObject(), openDrawing);
  // The sheet row's own (mitcad#3129): a sheet after this one.
  menu.addSeparator();
  menu.addAction(tr("Add Sheet…"), this, [this, drawing, index] { addSheetAfter(drawing, index); });
  entries << tr("Add Sheet…");
  qDebug().noquote() << QStringLiteral("Drawing sheet row menu: %1 sheet %2: %3")
                            .arg(drawing)
                            .arg(index + 1)
                            .arg(entries.join(QStringLiteral(" | ")));
  execMenu(&menu, at);
}

void DrawingWorkspace::deleteSheetOf(const QString& drawing, int index) {
  if (drawing == m_drawing) {
    deleteSheet(index);
    return;
  }
  // The refresh after it draws the sheet shown of the drawing open again.
  QJsonObject result;
  if (run({{QStringLiteral("cmd"), QStringLiteral("delete_drawing_sheet")},
           {QStringLiteral("drawing"), drawing},
           {QStringLiteral("sheet"), index}},
          &result)) {
    sayDeletedElsewhere(result);
  }
}

void DrawingWorkspace::sayDeletedElsewhere(const QJsonObject& result) {
  if (const auto gone = result.value(QStringLiteral("deleted")).toArray().size(); gone > 0) {
    setStatus(tr("%n view(s) on other sheets made from the sheet's views deleted too", nullptr, static_cast<int>(gone)),
              false);
  }
}

void DrawingWorkspace::renumberSheets(const QString& drawing) {
  QJsonObject result;
  if (!run({{QStringLiteral("cmd"), QStringLiteral("renumber_drawing_sheets")}, {QStringLiteral("drawing"), drawing}},
           &result)) {
    return;
  }
  const int renamed = result.value(QStringLiteral("renamed")).toInt();
  qDebug().noquote() << QStringLiteral("Drawing sheets renumbered: %1 renamed").arg(renamed);
  if (renamed == 0) {
    // No edit and no undo step: say why nothing changed.
    setStatus(tr("The sheet names already follow the sheets' order"), false);
  }
}

void DrawingWorkspace::addSheetAfter(const QString& drawing, int index) {
  const QString target = drawing;
  QJsonObject command;
  if (!askNewSheet(target, &command)) {
    return;
  }
  command.insert(QStringLiteral("sheet"), index + 1);
  if (target == m_drawing) {
    if (!keepTitleBlock()) {
      return; // as addSheet (mitcad#6418)
    }
    leaveOpenSketch(QStringLiteral("a new sheet"));
  }
  QJsonObject result;
  if (!run(command, &result) || target != m_drawing) {
    // Another drawing's: the drawing open and its sheet shown stay.
    return;
  }
  showAddedSheet(result.value(QStringLiteral("sheet")).toInt(index + 1));
}

void DrawingWorkspace::showAddedSheet(int sheet) {
  // The new sheet shown, as the bar's + shows its sheet: the title block
  // edited on the sheet left was kept before the sheet was added
  // (keepTitleBlock, mitcad#6418), and the tool's picks were on that sheet
  // (mitcad#759).
  m_sheet = sheet;
  dropPicks();
  refresh();
  qDebug().noquote() << QStringLiteral("Drawing sheet %1 shown").arg(m_sheet + 1);
  emit sheetShown(m_sheet);
}

void DrawingWorkspace::duplicateSheet(const QString& drawing, int index) {
  // As addSheet (mitcad#6418); the copy has the kept title block too.
  if (drawing == m_drawing) {
    if (!keepTitleBlock()) {
      return;
    }
    leaveOpenSketch(QStringLiteral("a new sheet"));
  }
  QJsonObject result;
  if (!run({{QStringLiteral("cmd"), QStringLiteral("duplicate_drawing_sheet")},
            {QStringLiteral("drawing"), drawing},
            {QStringLiteral("sheet"), index}},
           &result)) {
    return;
  }
  const int sheet = result.value(QStringLiteral("sheet")).toInt(index + 1);
  qDebug().noquote() << QStringLiteral("Drawing sheet duplicated: sheet %1 as sheet %2, %3")
                            .arg(index + 1)
                            .arg(sheet + 1)
                            .arg(result.value(QStringLiteral("name")).toString());
  // Another drawing's: the drawing open and its sheet shown stay.
  if (drawing == m_drawing) {
    showAddedSheet(sheet);
  }
}

namespace {

// The clipboard's format of drawing items (mitcad#3651): the answer of
// `copy_drawing_items` with the design it was copied from.
const QString kDrawingItemsMime = QStringLiteral("application/x-mitcad-drawing-items");

} // namespace

bool DrawingWorkspace::canPaste() const {
  const QMimeData* mime = QGuiApplication::clipboard()->mimeData();
  return mime != nullptr && mime->hasFormat(kDrawingItemsMime);
}

void DrawingWorkspace::copySelection() {
  // A cut sheet's parts are copied with their menu's Add Copy.
  if (!isOpen() || m_cutSheet) {
    return;
  }
  QList<int> views = m_sheetView->selectedViews();
  // A view of another sheet selected by its line or its circle here is
  // copied on its own sheet (mitcad#6961).
  views.removeIf([this](int id) {
    const SheetView* view = m_sheetView->view(id);
    return view != nullptr && view->callout;
  });
  const QList<int> notes = m_sheetView->selectedAnnotations();
  if (views.isEmpty() && notes.isEmpty()) {
    setStatus(tr("Select views or annotations to copy"), false);
    return;
  }
  QJsonArray viewIds;
  for (const int id : views) {
    viewIds.append(id);
  }
  QJsonArray noteIds;
  for (const int id : notes) {
    noteIds.append(id);
  }
  QJsonObject answer;
  try {
    answer = readModel().queryObject({{QStringLiteral("query"), QStringLiteral("copy_drawing_items")},
                                         {QStringLiteral("drawing"), m_drawing},
                                         {QStringLiteral("sheet"), m_sheet},
                                         {QStringLiteral("views"), viewIds},
                                         {QStringLiteral("annotations"), noteIds}});
  } catch (const std::exception& e) {
    setStatus(mitcad::modelMessage(QString::fromUtf8(e.what())), true);
    return;
  }
  answer.insert(QStringLiteral("design"), m_host.designId());
  auto* mime = new QMimeData;
  mime->setData(kDrawingItemsMime, QJsonDocument(answer).toJson(QJsonDocument::Compact));
  QGuiApplication::clipboard()->setMimeData(mime);
  const int count = static_cast<int>(views.size() + notes.size());
  qDebug().noquote() << QStringLiteral("Drawing items copied: %1 views, %2 annotations")
                            .arg(views.size())
                            .arg(notes.size());
  setStatus(tr("Copied %n item(s)", nullptr, count), false);
}

void DrawingWorkspace::pasteItems(std::optional<QPointF> at) {
  if (!isOpen() || m_cutSheet) {
    return;
  }
  const QMimeData* mime = QGuiApplication::clipboard()->mimeData();
  if (mime == nullptr || !mime->hasFormat(kDrawingItemsMime)) {
    setStatus(tr("Nothing copied from a drawing to paste"), false);
    return;
  }
  const QJsonObject clip = QJsonDocument::fromJson(mime->data(kDrawingItemsMime)).object();
  // The copies refer to the views of the drawing and the model of the
  // design they were copied from (mitcad#3893): the model says what of
  // them goes into another drawing or another design's drawing, and
  // refuses the rest in words.
  const QString from = clip.value(QStringLiteral("drawing")).toString();
  const bool otherDesign = clip.value(QStringLiteral("design")).toString() != m_host.designId();
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("paste_drawing_items")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("sheet"), m_sheet},
                      {QStringLiteral("items"), clip.value(QStringLiteral("items"))},
                      {QStringLiteral("from"), from}};
  if (otherDesign) {
    command.insert(QStringLiteral("other_design"), true);
  }
  if (at) {
    command.insert(QStringLiteral("at"), QJsonArray{at->x(), at->y()});
  } else {
    // Beside the originals on their sheet, in their place on another.
    const bool same = !otherDesign && from == m_drawing && clip.value(QStringLiteral("sheet")).toInt(-1) == m_sheet;
    command.insert(QStringLiteral("offset"), same ? QJsonArray{10.0, -10.0} : QJsonArray{0.0, 0.0});
  }
  QJsonObject result;
  if (!run(command, &result)) {
    return;
  }
  QList<int> views;
  for (const QJsonValue& id : result.value(QStringLiteral("views")).toArray()) {
    views << id.toInt();
  }
  QList<int> annotations;
  for (const QJsonValue& id : result.value(QStringLiteral("annotations")).toArray()) {
    annotations << id.toInt();
  }
  qDebug().noquote() << QStringLiteral("Drawing items pasted: %1 views, %2 annotations")
                            .arg(views.size())
                            .arg(annotations.size());
  // The copies selected: now when the sheet already shows them, else once
  // it does (showSheet).
  m_sheetView->selectItems(views, annotations, false);
  if (m_sheetView->selectionSize() == 0) {
    m_pastedViews = views;
    m_pastedAnnotations = annotations;
  }
}

void DrawingWorkspace::saveTemplate(const QString& drawing, int sheet) {
  QDialog dialog(this);
  dialog.setWindowTitle(tr("Save as Template"));
  auto* form = new QFormLayout(&dialog);
  auto* name = new QLineEdit;
  name->setObjectName(QStringLiteral("drawingTemplateName"));
  form->addRow(tr("&Name"), name);
  auto* library = new QComboBox;
  library->addItem(tr("User"), QStringLiteral("user"));
  const QString project = m_host.projectFolder();
  if (!project.isEmpty()) {
    library->addItem(tr("Project"), QStringLiteral("project"));
  }
  form->addRow(tr("&Library"), library);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setEnabled(false);
  connect(name, &QLineEdit::textChanged, ok, [ok](const QString& text) { ok->setEnabled(!text.trimmed().isEmpty()); });
  form->addRow(buttons);
  qDebug().noquote() << QStringLiteral("Drawing save template dialog opened: sheet %1").arg(sheet + 1);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("save_drawing_template")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("sheet"), sheet},
                      {QStringLiteral("library"), library->currentData().toString()},
                      {QStringLiteral("name"), name->text().trimmed()}};
  if (!project.isEmpty()) {
    command.insert(QStringLiteral("project"), project);
  }
  QJsonObject result;
  if (run(command, &result)) {
    const QString path = result.value(QStringLiteral("path")).toString();
    qInfo().noquote() << QStringLiteral("Drawing template saved: %1 %2")
                             .arg(result.value(QStringLiteral("choice")).toString(), path);
    setStatus(tr("Template saved to %1.").arg(QDir::toNativeSeparators(path)), false);
  }
}

void DrawingWorkspace::importTemplate(const QString& drawing, int sheet) {
  const QString path = dialogOpenFileName(this, tr("Import Template"),
                                          dialogStartFolder(DialogGroup::Import, QDir::homePath()),
                                          tr("Drawing templates (*.f2t *.dwg *.dxf);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  // Checked first, nothing written: the user sees what the template cannot
  // keep before it is saved. A file the model refuses leaves every
  // library as it is.
  const QString project = m_host.projectFolder();
  QJsonObject checked;
  if (!m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("import_drawing_template")},
                               {QStringLiteral("path"), path},
                               {QStringLiteral("save"), false}},
                              &checked)) {
    if (!m_host.lastCancelled()) {
      qDebug().noquote() << QStringLiteral("Drawing template not imported: %1").arg(logname::text(m_host.lastError()));
      sheetCritical(this, tr("Import Template"),
                    tr("%1 cannot be made into a template.\n\n%2")
                        .arg(QFileInfo(path).fileName(), mitcad::modelMessage(m_host.lastError())));
    }
    return;
  }
  const QJsonObject made = checked.value(QStringLiteral("template")).toObject();
  const QJsonArray notes = checked.value(QStringLiteral("notes")).toArray();
  qDebug().noquote() << QStringLiteral("Drawing template import checked: %1, %2 notes")
                            .arg(logname::file(QFileInfo(path).fileName()))
                            .arg(notes.size());
  QDialog dialog(this);
  dialog.setWindowTitle(tr("Import Template"));
  auto* form = new QFormLayout(&dialog);
  auto* name = new QLineEdit(made.value(QStringLiteral("name")).toString());
  name->setObjectName(QStringLiteral("drawingTemplateImportName"));
  form->addRow(tr("&Name"), name);
  auto* library = new QComboBox;
  library->setObjectName(QStringLiteral("drawingTemplateImportLibrary"));
  library->addItem(tr("User"), QStringLiteral("user"));
  if (!project.isEmpty()) {
    library->addItem(tr("Project"), QStringLiteral("project"));
  }
  form->addRow(tr("&Library"), library);
  QStringList lines;
  for (const QJsonValue& note : notes) {
    lines << QStringLiteral("• %1").arg(mitcad::modelMessage(note.toString()));
  }
  auto* kept = new QLabel(lines.isEmpty() ? tr("Everything in the file is kept.") : lines.join(QLatin1Char('\n')));
  kept->setObjectName(QStringLiteral("drawingTemplateImportNotes"));
  kept->setWordWrap(true);
  kept->setTextInteractionFlags(Qt::TextSelectableByMouse);
  form->addRow(tr("Not kept"), kept);
  // On the open drawing's sheet: used at once, and its title block opened
  // in the editor to finish it.
  QCheckBox* use = nullptr;
  if (drawing == m_drawing && !m_cutSheet) {
    use = new QCheckBox(tr("Use it on this sheet and edit its title block"));
    use->setObjectName(QStringLiteral("drawingTemplateImportUse"));
    use->setChecked(true);
    form->addRow(QString(), use);
  }
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(tr("Import"));
  ok->setEnabled(!name->text().trimmed().isEmpty());
  connect(name, &QLineEdit::textChanged, ok, [ok](const QString& text) { ok->setEnabled(!text.trimmed().isEmpty()); });
  form->addRow(buttons);
  qDebug().noquote() << QStringLiteral("Drawing template import dialog opened: sheet %1").arg(sheet + 1);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("import_drawing_template")},
                      {QStringLiteral("path"), path},
                      {QStringLiteral("library"), library->currentData().toString()},
                      {QStringLiteral("name"), name->text().trimmed()}};
  if (!project.isEmpty()) {
    command.insert(QStringLiteral("project"), project);
  }
  QJsonObject result;
  if (!run(command, &result)) {
    return;
  }
  const QString saved = result.value(QStringLiteral("path")).toString();
  qInfo().noquote() << QStringLiteral("Drawing template imported: %1 %2")
                           .arg(result.value(QStringLiteral("choice")).toString(), saved);
  setStatus(tr("Template saved to %1.").arg(QDir::toNativeSeparators(saved)), false);
  if (!use || !use->isChecked() || drawing != m_drawing) {
    return;
  }
  // The sheet takes it with its size, as Sheet… gives a template.
  QJsonObject chosen = result.value(QStringLiteral("template")).toObject();
  chosen.remove(QStringLiteral("choice"));
  QJsonObject edit{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_sheet")},
                   {QStringLiteral("drawing"), drawing},
                   {QStringLiteral("sheet"), sheet},
                   {QStringLiteral("template"), chosen}};
  if (chosen.contains(QStringLiteral("size"))) {
    edit.insert(QStringLiteral("size"), chosen.value(QStringLiteral("size")));
  }
  if (run(edit)) {
    refresh();
    editTitleBlock(sheet);
  }
}

// --- The title block editor (mitcad#1625) ------------------------------------

bool DrawingWorkspace::editTitleBlock(int sheet) {
  if (!isOpen() || m_cutSheet || sheet < 0 || sheet >= m_tabs->count() - kFirstSheetTab) {
    return false;
  }
  if (m_blockEditor && m_blockSheet == sheet) {
    return true;
  }
  if (sheet != m_sheet && !switchSheet(sheet)) {
    return false; // the block edited on the sheet shown was refused
  }
  // Its views are drawn in a job (after an undo, in a drawing just opened):
  // the model gives the sheet's block with them (mitcad#6418).
  if (m_answer.value(QStringLiteral("uncached")).toBool()) {
    m_pendingBlock = sheetKey();
    qDebug().noquote() << QStringLiteral("Title block editor: waits for sheet %1 to be drawn").arg(m_sheet + 1);
    return true;
  }
  const QJsonObject shown = m_answer.value(QStringLiteral("sheets")).toArray().at(m_sheet).toObject();
  std::optional<TitleBlockEditor> editor = TitleBlockEditor::fromSheet(shown);
  if (!editor) {
    setStatus(tr("This sheet has no title block to edit."), true);
    return false;
  }
  setTool(nullptr);
  m_sheetView->clearSelection();
  m_blockEditor = std::move(editor);
  m_blockSheet = m_sheet;
  m_sheetView->setTitleBlockEditor(&*m_blockEditor);
  m_sheetView->setFocus(Qt::OtherFocusReason);
  qDebug().noquote() << QStringLiteral("Title block editor: on, sheet %1: %2")
                            .arg(m_sheet + 1)
                            .arg(m_blockEditor->summary());
  qDebug().noquote() << QStringLiteral("Title block options: frame %1, title block %2")
                            .arg(m_blockEditor->showFrame() ? QStringLiteral("on") : QStringLiteral("off"),
                                 m_blockEditor->showTitleBlock() ? QStringLiteral("on") : QStringLiteral("off"));
  qDebug().noquote() << QStringLiteral("Title block zones: %1")
                            .arg(m_blockEditor->zones() ? QStringLiteral("on") : QStringLiteral("off"));
  qDebug().noquote() << (m_blockEditor->hasRevisionTable()
                             ? QStringLiteral("Title block revision table: on, %1 rows").arg(m_blockEditor->revisionRows())
                             : QStringLiteral("Title block revision table: off"));
  showHint();
  fillPanel();
  return true;
}

bool DrawingWorkspace::finishTitleBlock(bool keep) {
  if (!m_blockEditor) {
    return true;
  }
  if (keep && m_blockEditor->changed()) {
    // With what the template draws (mitcad#2325), always given: a sheet
    // without a title block is otherwise refused.
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_drawing_title_block")},
                              {QStringLiteral("drawing"), m_drawing},
                              {QStringLiteral("sheet"), m_blockSheet},
                              {QStringLiteral("title_block"), m_blockEditor->toJson()},
                              {QStringLiteral("show_frame"), m_blockEditor->showFrame()},
                              {QStringLiteral("show_title_block"), m_blockEditor->showTitleBlock()},
                              // Its zones (mitcad#6959), none without the
                              // frame.
                              {QStringLiteral("zones"), m_blockEditor->zones()},
                              // The template's own properties (mitcad#4505).
                              {QStringLiteral("properties"), m_blockEditor->propertiesJson()},
                              // Its revision table, or null for none
                              // (mitcad#5159).
                              {QStringLiteral("revision_table"), m_blockEditor->revisionTableJson()}};
    // Refused (a block too large for the frame, …): the editor stays on,
    // the reason in the status bar.
    if (!run(command)) {
      return false;
    }
  }
  const QString summary = m_blockEditor->summary();
  // Off before the sheet is drawn again: the model's block shows.
  m_sheetView->setTitleBlockEditor(nullptr);
  m_blockEditor.reset();
  qDebug().noquote() << (keep ? QStringLiteral("Title block editor: done (%1)").arg(summary)
                              : QStringLiteral("Title block editor: cancelled"));
  showHint();
  if (isOpen()) {
    fillPanel();
  }
  return true;
}

QString DrawingWorkspace::enterTitleBlockField() {
  // The field that has the keyboard takes what was typed as it loses the
  // keyboard.
  const QWidget* focus = QApplication::focusWidget();
  if (focus == nullptr || !m_panel->isAncestorOf(focus)) {
    return {};
  }
  const QString focused = focus->objectName();
  m_sheetView->setFocus(Qt::OtherFocusReason);
  return focused;
}

void DrawingWorkspace::focusTitleBlockField(const QString& name) {
  // By its name: the panel may have been built again meanwhile.
  if (QWidget* field = name.isEmpty() ? nullptr : m_panel->findChild<QWidget*>(name)) {
    field->setFocus(Qt::OtherFocusReason);
  }
}

bool DrawingWorkspace::titleBlockChanged() const {
  if (!m_blockEditor) {
    return false;
  }
  if (m_blockEditor->changed()) {
    return true;
  }
  // Typed and not entered yet.
  const QWidget* focus = QApplication::focusWidget();
  if (focus == nullptr || !m_panel->isAncestorOf(focus)) {
    return false;
  }
  const auto* line = qobject_cast<const QLineEdit*>(focus);
  if (line == nullptr) {
    line = focus->findChild<QLineEdit*>(); // a number box's
  }
  return line != nullptr && line->isModified();
}

bool DrawingWorkspace::keepTitleBlock() {
  if (!m_blockEditor) {
    return true;
  }
  if (m_askingTitleBlock) {
    return false; // asked about, not answered yet (mayDropTitleBlock)
  }
  const QString focused = enterTitleBlockField();
  const bool changed = m_blockEditor->changed();
  // Without changes it only ends, with no undo step.
  if (finishTitleBlock(changed)) {
    if (changed) {
      qDebug().noquote() << QStringLiteral("Title block changes: kept in the drawing");
      setStatus(tr("The changes of the title block are kept in the drawing, as with Done."), false);
    }
    return true;
  }
  qDebug().noquote() << QStringLiteral("Title block changes: refused, the editor stays on");
  focusTitleBlockField(focused);
  return false;
}

bool DrawingWorkspace::mayDropTitleBlock(TitleBlockLoss loss) {
  if (loss == TitleBlockLoss::Design) {
    return askTitleBlock(tr("Going on discards them, and Undo does not bring them back. To keep them, choose "
                            "Keep Editing, then Done."),
                         QStringLiteral("the design is saved, closed or replaced"));
  }
  return askTitleBlock(tr("Leaving the drawing discards them, and Undo does not bring them back. To keep "
                          "them, choose Keep Editing, then Done."),
                       QStringLiteral("the drawing is left"));
}

bool DrawingWorkspace::beforeHistoryStep(bool back, bool ask) {
  m_blockSheetAfter.reset();
  if (!m_blockEditor) {
    return true;
  }
  if (m_askingTitleBlock) {
    return false; // asked about, not answered yet
  }
  bool drawingStays = true;
  QJsonValue sheet;
  try {
    const QJsonObject after = readModel().queryObject(
        {{QStringLiteral("query"), QStringLiteral("drawing_sheet_after")},
         {QStringLiteral("drawing"), m_drawing},
         {QStringLiteral("sheet"), m_blockSheet},
         {QStringLiteral("step"), back ? QStringLiteral("undo") : QStringLiteral("redo")}});
    drawingStays = after.value(QStringLiteral("drawing_stays")).toBool(true);
    sheet = after.value(QStringLiteral("sheet"));
  } catch (const std::exception& e) {
    // Not told: the step is refused as well, or sheetGone ends the editor.
    qDebug().noquote() << QStringLiteral("Title block: its sheet after the step not told: %1")
                              .arg(logname::text(QString::fromUtf8(e.what())));
    return true;
  }
  if (sheet.isDouble()) {
    if (sheet.toInt() != m_blockSheet) {
      m_blockSheetAfter = sheet.toInt();
    }
    return true;
  }
  if (!ask) {
    if (titleBlockChanged()) {
      return false;
    }
  } else {
    const QString lost =
        back ? (drawingStays ? tr("Undo takes the sheet away and discards them, and Redo does not bring them back. "
                                  "To keep them, choose Keep Editing, then Done.")
                             : tr("Undo takes the drawing away and discards them, and Redo does not bring them back. "
                                  "To keep them, choose Keep Editing, then Done."))
             : (drawingStays ? tr("Redo takes the sheet away and discards them, and Undo does not bring them back. "
                                  "To keep them, choose Keep Editing, then Done.")
                             : tr("Redo takes the drawing away and discards them, and Undo does not bring them back. "
                                  "To keep them, choose Keep Editing, then Done."));
    const QString logged = QStringLiteral("%1 takes the %2 away")
                               .arg(back ? QStringLiteral("Undo") : QStringLiteral("Redo"),
                                    drawingStays ? QStringLiteral("sheet") : QStringLiteral("drawing"));
    if (!askTitleBlock(lost, logged)) {
      return false;
    }
  }
  // Without changes it is still on: it ends before its sheet goes, as
  // another sheet may take that place.
  finishTitleBlock(false);
  return true;
}

bool DrawingWorkspace::beforeAgentCommand(const QJsonObject& command) {
  m_blockSheetAfter.reset();
  if (!m_blockEditor) {
    return true;
  }
  const QString kind = command.value(QStringLiteral("cmd")).toString();
  if (kind == QStringLiteral("undo") || kind == QStringLiteral("redo")) {
    return beforeHistoryStep(kind == QStringLiteral("undo"), false);
  }
  // By its id or its name, as the model finds it.
  const QString drawing = command.value(QStringLiteral("drawing")).toString();
  if (drawing != m_drawing && drawing != m_name) {
    return true;
  }
  const int sheet = command.value(QStringLiteral("sheet")).toInt(-1);
  const bool deletesSheet = kind == QStringLiteral("delete_drawing_sheet");
  if (kind == QStringLiteral("delete_drawing") || (deletesSheet && sheet == m_blockSheet)) {
    if (m_askingTitleBlock || titleBlockChanged()) {
      return false;
    }
    finishTitleBlock(false);
    return true;
  }
  int after = m_blockSheet;
  if (sheet < 0) {
    // A sheet added last, or no sheet's command.
  } else if (deletesSheet && sheet < m_blockSheet) {
    after = m_blockSheet - 1;
  } else if ((kind == QStringLiteral("add_drawing_sheet") && sheet <= m_blockSheet) ||
             (kind == QStringLiteral("duplicate_drawing_sheet") && sheet < m_blockSheet)) {
    after = m_blockSheet + 1;
  } else if (kind == QStringLiteral("move_drawing_sheet")) {
    after = sheetPlaceAfterMove(m_blockSheet, sheet, command.value(QStringLiteral("to")).toInt(sheet));
  }
  if (after != m_blockSheet) {
    m_blockSheetAfter = after;
  }
  return true;
}

void DrawingWorkspace::stepDone(bool ran) {
  const std::optional<int> after = std::exchange(m_blockSheetAfter, std::nullopt);
  if (!ran || !after || !m_blockEditor) {
    return;
  }
  // The sheet edited is the one shown, at its new place; the paper drawn
  // last was the sheet's at its old one.
  m_blockSheet = *after;
  m_sheet = *after;
  m_drawnSheet.clear();
  qDebug().noquote() << QStringLiteral("Title block editor: its sheet is now sheet %1").arg(m_blockSheet + 1);
}

bool DrawingWorkspace::askTitleBlock(const QString& lost, const QString& logged) {
  if (!m_blockEditor) {
    return true;
  }
  if (m_askingTitleBlock) {
    return false; // asked already, not answered yet
  }
  // A value typed and not entered yet counts as a change.
  const QString focused = enterTitleBlockField();
  if (!m_blockEditor->changed()) {
    return true;
  }
  const QScopedValueRollback<bool> asking(m_askingTitleBlock, true);
  QMessageBox box(QMessageBox::Warning, tr("Edit Title Block"),
                  tr("The title block has changes that are not in the drawing yet."), QMessageBox::NoButton, this);
  box.setInformativeText(lost);
  QPushButton* discard = box.addButton(tr("&Discard Changes"), QMessageBox::DestructiveRole);
  QPushButton* keep = box.addButton(tr("&Keep Editing"), QMessageBox::RejectRole);
  box.setDefaultButton(keep);
  box.setEscapeButton(keep);
  qDebug().noquote() << QStringLiteral("Title block changes: asked before %1").arg(logged);
  prepareModal(&box);
  execDialog(&box);
  if (box.clickedButton() == discard) {
    qDebug().noquote() << QStringLiteral("Title block changes: discarded");
    // At once: what was asked for may ask more (Create Drawing's dialog,
    // the question about unsaved changes) and is not to ask this again.
    finishTitleBlock(false);
    return true;
  }
  qDebug().noquote() << QStringLiteral("Title block changes: kept, the drawing stays open");
  // The keyboard back in the field that had it.
  focusTitleBlockField(focused);
  return false;
}

void DrawingWorkspace::chooseTitleBlockImage() {
  if (!m_blockEditor) {
    return;
  }
  const QString path = dialogOpenFileName(this, tr("Title Block Image"),
                                          dialogStartFolder(DialogGroup::Import, QDir::homePath()),
                                          tr("Images (*.png *.jpg *.jpeg *.svg)"));
  if (path.isEmpty() || !m_blockEditor) {
    return;
  }
  rememberDialogFolder(DialogGroup::Import, path);
  QFile file(path);
  // The model holds an image of 4 MB at most.
  constexpr qint64 kMaxImage = qint64(4) << 20;
  if (!file.open(QIODevice::ReadOnly) || file.size() > kMaxImage) {
    setStatus(tr("%1 cannot be read, or is larger than 4 MB.").arg(QFileInfo(path).fileName()), true);
    return;
  }
  const QByteArray bytes = file.readAll();
  const QString format = titleBlockImageFormat(bytes);
  if (format.isEmpty()) {
    setStatus(tr("%1 is no PNG, JPEG or SVG image.").arg(QFileInfo(path).fileName()), true);
    return;
  }
  m_blockEditor->setPendingImage(QString::fromLatin1(bytes.toBase64()), format);
  qDebug().noquote() << QStringLiteral("Title block image chosen: %1 (%2)")
                            .arg(logname::file(QFileInfo(path).fileName()), format);
  m_sheetView->titleBlockChanged();
  m_sheetView->setFocus(Qt::OtherFocusReason);
  showHint();
  fillPanel();
}

void DrawingWorkspace::editRevisionColumns() {
  if (!m_blockEditor) {
    return;
  }
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("revisionColumnsDialog"));
  dialog.setWindowTitle(tr("Revision Table Columns"));
  auto* form = new QFormLayout(&dialog);
  // The revision's letter, description, date and author, in the table's
  // order: each column's heading and width.
  const QStringList labels{tr("&Letter column"), tr("&Description column"), tr("Da&te column"),
                           tr("&Author column")};
  const QStringList keys{QStringLiteral("Letter"), QStringLiteral("Description"), QStringLiteral("Date"),
                         QStringLiteral("Author")};
  const QVector<RevisionTableColumn> current = m_blockEditor->revisionColumns();
  QList<QLineEdit*> headings;
  QList<QDoubleSpinBox*> widths;
  for (int i = 0; i < static_cast<int>(current.size()) && i < static_cast<int>(labels.size()); ++i) {
    auto* row = new QWidget;
    auto* line = new QHBoxLayout(row);
    line->setContentsMargins(0, 0, 0, 0);
    auto* heading = new QLineEdit(current.at(i).heading);
    heading->setObjectName(QStringLiteral("revisionColumnHeading") + keys.at(i));
    heading->setPlaceholderText(tr("No heading"));
    heading->setToolTip(tr("The column's heading in the table's header row"));
    auto* width = new QDoubleSpinBox;
    width->setObjectName(QStringLiteral("revisionColumnWidth") + keys.at(i));
    width->setDecimals(2);
    width->setSuffix(QStringLiteral(" mm"));
    if (i == 1) {
      // The description's width: Rest takes what the others leave.
      width->setRange(0.0, 2000.0);
      width->setSpecialValueText(tr("Rest"));
      width->setToolTip(tr("The column's width; Rest fills the title block's width"));
    } else {
      width->setRange(1.0, 2000.0);
      width->setToolTip(tr("The column's width"));
    }
    width->setValue(current.at(i).width);
    line->addWidget(heading, 2);
    line->addWidget(width, 1);
    form->addRow(labels.at(i), row);
    headings.append(heading);
    widths.append(width);
  }
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  form->addRow(buttons);
  qDebug().noquote() << QStringLiteral("Title block revision columns dialog opened");
  if (execDialog(&dialog) != QDialog::Accepted || !m_blockEditor) {
    return;
  }
  bool changed = false;
  for (int i = 0; i < static_cast<int>(headings.size()); ++i) {
    changed = m_blockEditor->setRevisionHeading(i, headings.at(i)->text().trimmed()) || changed;
    changed = m_blockEditor->setRevisionWidth(i, widths.at(i)->value()) || changed;
  }
  if (changed) {
    QStringList logged;
    for (const RevisionTableColumn& column : m_blockEditor->revisionColumns()) {
      logged.append(QStringLiteral("%1 %2").arg(column.heading, column.width > 0.0
                                                                    ? QString::number(column.width, 'g', 6)
                                                                    : QStringLiteral("rest")));
    }
    qDebug().noquote() << QStringLiteral("Title block revision columns: %1").arg(logged.join(QStringLiteral(", ")));
  }
}

void DrawingWorkspace::fillTitleBlockPanel() {
  TitleBlockEditor& editor = *m_blockEditor;
  m_panelTitle->setText(tr("Title Block"));
  // The tools, the one on checked.
  const auto toolButton = [this, &editor](TitleBlockEditor::Tool tool, const QString& text, const QString& tip) {
    auto* button = new QPushButton(text);
    button->setObjectName(QStringLiteral("titleBlockTool_") + titleBlockToolName(tool));
    button->setCheckable(true);
    button->setChecked(editor.tool() == tool);
    button->setToolTip(tip);
    connect(button, &QPushButton::clicked, this, [this, tool] {
      if (!m_blockEditor) {
        return;
      }
      if (tool == TitleBlockEditor::Tool::Image) {
        // After the click: the file dialog has the events to itself.
        afterEvent([this] { chooseTitleBlockImage(); });
        return;
      }
      m_blockEditor->setTool(tool);
      qDebug().noquote() << QStringLiteral("Title block tool: %1").arg(titleBlockToolName(tool));
      m_sheetView->titleBlockChanged();
      m_sheetView->setFocus(Qt::OtherFocusReason);
      showHint();
      afterEvent([this] {
        if (m_blockEditor) {
          fillPanel();
        }
      });
    });
    return button;
  };
  m_form->addRow(QString(), toolButton(TitleBlockEditor::Tool::Select, tr("Select"),
                                       tr("Selects a line, field or image; a drag moves it")));
  m_form->addRow(QString(), toolButton(TitleBlockEditor::Tool::Line, tr("Line"), tr("Draws a line between two clicks")));
  m_form->addRow(QString(), toolButton(TitleBlockEditor::Tool::Field, tr("Field"),
                                       tr("Adds a field whose cell two clicks give")));
  m_form->addRow(QString(), toolButton(TitleBlockEditor::Tool::Image, tr("Image…"),
                                       tr("Places a PNG, JPEG or SVG image, such as a logo, in a box two clicks give")));
  // The grid the clicks snap to, or Off (mitcad#4505); with either, a
  // click near an item's end, corner or edge snaps to it.
  // Any step typed (mitcad#6007), as the drawing's Grid takes it
  // (mitcad#4703): editable, nothing added to the list, no completion, the
  // error border and a status message on a step that is no length or
  // outside 0.1 to 100 mm. Off (0) turns grid snapping off.
  QComboBox* grid = comboOf(titleBlockGridChoices(editor.grid(), tr("Off")),
                            paperLengthText(editor.grid(), QStringLiteral("mm")));
  grid->setObjectName(QStringLiteral("titleBlockGrid"));
  grid->setToolTip(tr("The step clicks and moves snap to: one of the list, any typed or Off"));
  grid->setEditable(true);
  grid->setInsertPolicy(QComboBox::NoInsert);
  grid->setCompleter(nullptr);
  QLineEdit* gridLine = grid->lineEdit();
  const auto gridError = [gridLine](bool error) {
    gridLine->setProperty("invalid", error);
    setErrorStyleSheet(gridLine, error ? QStringLiteral("border: 1px solid %1;") : QString());
  };
  const auto takeStep = [this](double step) {
    if (!m_blockEditor || m_blockEditor->grid() == step) {
      return;
    }
    m_blockEditor->setGrid(step);
    qDebug().noquote() << (step <= 0.0 ? QStringLiteral("Title block grid: off")
                                       : QStringLiteral("Title block grid: %1 mm").arg(step, 0, 'g', 6));
    m_sheetView->titleBlockChanged();
  };
  connect(grid, &QComboBox::currentIndexChanged, this, [grid, gridError, takeStep](int index) {
    bool number = false;
    const double step = grid->itemData(index).toString().toDouble(&number);
    if (number) {
      gridError(false);
      takeStep(step);
    }
  });
  connect(gridLine, &QLineEdit::editingFinished, this, [this, grid, gridLine, gridError, takeStep] {
    const QString text = gridLine->text().trimmed();
    // Off by its caption.
    if (text.compare(grid->itemText(0), Qt::CaseInsensitive) == 0 || text == QStringLiteral("0")) {
      gridError(false);
      takeStep(0.0);
      return;
    }
    QList<QPair<QString, QString>> choices;
    for (int i = 1; i < grid->count(); ++i) {
      choices.append({grid->itemData(i).toString(), grid->itemText(i)});
    }
    const std::optional<double> step = paperGridStep(text, choices, QStringLiteral("mm"));
    if (!step) {
      gridError(true);
      qDebug().noquote() << QStringLiteral("Title block grid step refused: %1, error border %2")
                                .arg(text, gridLine->property("invalid").toBool() ? QStringLiteral("shown")
                                                                                   : QStringLiteral("not shown"));
      setStatus(tr("A title block's grid step is from %1 to %2, or Off.")
                    .arg(paperLengthCaption(kPaperGridStepMin, QStringLiteral("mm")),
                         paperLengthCaption(kPaperGridStepMax, QStringLiteral("mm"))),
                true);
      return;
    }
    gridError(false);
    takeStep(*step);
  });
  connect(gridLine, &QLineEdit::textEdited, this, [gridError] { gridError(false); });
  m_form->addRow(tr("Grid"), grid);
  // The block's size: it stays in the frame's lower right corner.
  const auto sizeBox = [](const QString& name, double value) {
    auto* box = new QDoubleSpinBox;
    box->setObjectName(name);
    box->setRange(5.0, 2000.0);
    box->setDecimals(1);
    box->setSuffix(QStringLiteral(" mm"));
    box->setValue(value);
    box->setKeyboardTracking(false);
    return box;
  };
  QDoubleSpinBox* widthBox = sizeBox(QStringLiteral("titleBlockWidth"), editor.width());
  QDoubleSpinBox* heightBox = sizeBox(QStringLiteral("titleBlockHeight"), editor.height());
  const auto resized = [this, widthBox, heightBox] {
    if (m_blockEditor) {
      m_blockEditor->setSize(widthBox->value(), heightBox->value());
      qDebug().noquote() << QStringLiteral("Title block size: %1 x %2")
                                .arg(QString::number(m_blockEditor->width(), 'g', 6),
                                     QString::number(m_blockEditor->height(), 'g', 6));
      m_sheetView->titleBlockChanged();
    }
  };
  connect(widthBox, &QDoubleSpinBox::valueChanged, this, resized);
  connect(heightBox, &QDoubleSpinBox::valueChanged, this, resized);
  m_form->addRow(tr("Width"), widthBox);
  m_form->addRow(tr("Height"), heightBox);
  // What the template draws (mitcad#2325): its frame and its title block;
  // a block left out keeps its layout for when it is put back.
  const auto optionBox = [this](const QString& name, const QString& text, const QString& tip, bool on,
                                bool (TitleBlockEditor::*set)(bool), const QString& logged) {
    auto* box = new QCheckBox(text);
    box->setObjectName(name);
    box->setChecked(on);
    box->setToolTip(tip);
    connect(box, &QCheckBox::toggled, this, [this, set, logged](bool shown) {
      if (m_blockEditor && ((*m_blockEditor).*set)(shown)) {
        qDebug().noquote() << QStringLiteral("Title block option: %1 %2")
                                  .arg(logged, shown ? QStringLiteral("on") : QStringLiteral("off"));
        m_sheetView->titleBlockChanged();
      }
    });
    return box;
  };
  QCheckBox* frameBox = optionBox(QStringLiteral("titleBlockShowFrame"), tr("Frame"),
                                  tr("Draws the frame inside the sheet's margins"), editor.showFrame(),
                                  &TitleBlockEditor::setShowFrame, QStringLiteral("frame"));
  m_form->addRow(QString(), frameBox);
  // The frame's zones (mitcad#6959): off and greyed without the frame, back
  // as they were chosen with it.
  QCheckBox* zonesBox = optionBox(QStringLiteral("titleBlockZones"), tr("Zones"), QString(), editor.zones(),
                                  &TitleBlockEditor::setZones, QStringLiteral("zones"));
  const auto offerZones = [zonesBox](bool frame) {
    zonesBox->setEnabled(frame);
    zonesBox->setToolTip(frame ? tr("Marks the frame with letters and numbers that name each field of the sheet")
                               : tr("Zones are marked along the frame: turn on Frame first"));
  };
  offerZones(editor.showFrame());
  connect(frameBox, &QCheckBox::toggled, this, [this, zonesBox, offerZones](bool frame) {
    const QSignalBlocker blocked(zonesBox);
    zonesBox->setChecked(m_blockEditor && m_blockEditor->zones());
    offerZones(frame);
  });
  m_form->addRow(QString(), zonesBox);
  m_form->addRow(QString(), optionBox(QStringLiteral("titleBlockShowTitleBlock"), tr("Title block"),
                                      tr("Draws the title block, its fields and the revision table"),
                                      editor.showTitleBlock(), &TitleBlockEditor::setShowTitleBlock,
                                      QStringLiteral("title block")));
  // The template's revision table (mitcad#5159): one row, so that Done
  // stays in sight; while it is on, its Revision Rows beside it and
  // Columns… for its headings and widths. Cleared, it keeps its layout.
  {
    auto* tableBox = new QCheckBox(tr("Revision table"));
    tableBox->setObjectName(QStringLiteral("titleBlockRevisionTable"));
    tableBox->setChecked(editor.hasRevisionTable());
    tableBox->setToolTip(tr("Draws a table of the drawing's revisions on the sheet"));
    auto* tableRow = new QWidget;
    auto* tableLine = new QHBoxLayout(tableRow);
    tableLine->setContentsMargins(0, 0, 0, 0);
    auto* rows = new QSpinBox;
    rows->setObjectName(QStringLiteral("titleBlockRevisionRows"));
    rows->setRange(1, 50);
    rows->setValue(editor.revisionRows());
    rows->setKeyboardTracking(false);
    rows->setAccessibleName(tr("Revision Rows"));
    rows->setToolTip(tr("How many of the latest revisions the revision table shows"));
    auto* columns = new QPushButton(tr("Columns…"));
    columns->setObjectName(QStringLiteral("titleBlockRevisionColumns"));
    columns->setToolTip(tr("Sets the headings and widths of the revision table's columns"));
    rows->setVisible(editor.hasRevisionTable());
    columns->setVisible(editor.hasRevisionTable());
    tableLine->addWidget(rows);
    tableLine->addWidget(columns);
    tableLine->addStretch(1);
    // Where it is drawn (mitcad#6259): a row of its own under it, as the
    // list's words do not fit beside Columns….
    QComboBox* placeBox = comboOf({{QStringLiteral("above_block"), tr("Above Title Block")},
                                   {QStringLiteral("frame_top_right"), tr("Top Right of Frame")}},
                                  editor.revisionPlace());
    placeBox->setObjectName(QStringLiteral("titleBlockRevisionPlace"));
    placeBox->setToolTip(tr("Where the revision table is drawn: above the title block or in the frame's corner"));
    connect(placeBox, &QComboBox::currentIndexChanged, this, [this, placeBox] {
      if (m_blockEditor && m_blockEditor->setRevisionPlace(placeBox->currentData().toString())) {
        qDebug().noquote() << QStringLiteral("Title block revision place: %1").arg(m_blockEditor->revisionPlace());
      }
    });
    connect(tableBox, &QCheckBox::toggled, this, [this, rows, columns, placeBox](bool shown) {
      if (m_blockEditor && m_blockEditor->setRevisionTable(shown)) {
        qDebug().noquote() << (shown ? QStringLiteral("Title block revision table: on, %1 rows")
                                           .arg(m_blockEditor->revisionRows())
                                     : QStringLiteral("Title block revision table: off"));
        rows->setVisible(shown);
        columns->setVisible(shown);
        m_form->setRowVisible(placeBox, shown);
        m_sheetView->titleBlockChanged();
      }
    });
    connect(rows, &QSpinBox::valueChanged, this, [this](int value) {
      if (m_blockEditor && m_blockEditor->setRevisionRows(value)) {
        qDebug().noquote() << QStringLiteral("Title block revision rows: %1").arg(m_blockEditor->revisionRows());
      }
    });
    connect(columns, &QPushButton::clicked, this,
            [this] { afterEvent([this] { editRevisionColumns(); }); });
    m_form->addRow(tableBox, tableRow);
    m_form->addRow(tr("Place"), placeBox);
    m_form->setRowVisible(placeBox, editor.hasRevisionTable());
  }
  // The selected item's place and size, mm from the block's lower left
  // corner (mitcad#4505): a cell's or an image's corner and size, a
  // line's ends; a value typed moves or resizes it inside the block.
  if (editor.selectedKind() != TitleBlockEditor::Kind::None) {
    const TitleBlockEditor::Kind kind = editor.selectedKind();
    const int index = editor.selectedIndex();
    const auto coordinate = [](const QString& name, double value, double top, const QString& tip) {
      auto* box = new QDoubleSpinBox;
      box->setObjectName(name);
      box->setRange(0.0, top);
      box->setDecimals(2);
      box->setSingleStep(0.5);
      box->setSuffix(QStringLiteral(" mm"));
      box->setValue(value);
      box->setKeyboardTracking(false);
      box->setToolTip(tip);
      return box;
    };
    const QString fromCorner = tr("From the block's lower left corner");
    QList<QDoubleSpinBox*> boxes;
    QStringList labels;
    if (kind == TitleBlockEditor::Kind::Line) {
      const QLineF line = editor.lines().at(index);
      boxes = {coordinate(QStringLiteral("titleBlockLineX1"), line.x1(), editor.width(), fromCorner),
               coordinate(QStringLiteral("titleBlockLineY1"), line.y1(), editor.height(), fromCorner),
               coordinate(QStringLiteral("titleBlockLineX2"), line.x2(), editor.width(), fromCorner),
               coordinate(QStringLiteral("titleBlockLineY2"), line.y2(), editor.height(), fromCorner)};
      labels = {tr("Start X"), tr("Start Y"), tr("End X"), tr("End Y")};
    } else {
      const bool field = kind == TitleBlockEditor::Kind::Field;
      const QRectF box = field ? editor.fields().at(index).cell : editor.images().at(index).box;
      boxes = {coordinate(QStringLiteral("titleBlockItemX"), box.left(), editor.width(), fromCorner),
               coordinate(QStringLiteral("titleBlockItemY"), box.top(), editor.height(), fromCorner),
               coordinate(QStringLiteral("titleBlockItemWidth"), box.width(), editor.width(), tr("Its width")),
               coordinate(QStringLiteral("titleBlockItemHeight"), box.height(), editor.height(), tr("Its height"))};
      labels = field ? QStringList{tr("Cell X"), tr("Cell Y"), tr("Cell Width"), tr("Cell Height")}
                     : QStringList{tr("Image X"), tr("Image Y"), tr("Image Width"), tr("Image Height")};
    }
    const auto typed = [this, kind, index, boxes] {
      if (!m_blockEditor || m_blockEditor->selectedKind() != kind || m_blockEditor->selectedIndex() != index) {
        return;
      }
      const double a = boxes.at(0)->value();
      const double b = boxes.at(1)->value();
      const double c = boxes.at(2)->value();
      const double d = boxes.at(3)->value();
      const auto text = [](double v) { return QString::number(v, 'g', 6); };
      if (kind == TitleBlockEditor::Kind::Line) {
        if (!m_blockEditor->setSelectedLine(QLineF(a, b, c, d))) {
          return;
        }
        const QLineF l = m_blockEditor->lines().at(index);
        qDebug().noquote() << QStringLiteral("Title block line %1 typed: %2,%3 %4,%5")
                                  .arg(index + 1)
                                  .arg(text(l.x1()), text(l.y1()), text(l.x2()), text(l.y2()));
      } else {
        if (!m_blockEditor->setSelectedBox(QRectF(a, b, c, d))) {
          return;
        }
        const bool field = kind == TitleBlockEditor::Kind::Field;
        const QRectF r = field ? m_blockEditor->fields().at(index).cell : m_blockEditor->images().at(index).box;
        qDebug().noquote() << QStringLiteral("Title block %1 %2 typed: %3,%4 %5x%6")
                                  .arg(field ? QStringLiteral("field") : QStringLiteral("image"))
                                  .arg(index + 1)
                                  .arg(text(r.left()), text(r.top()), text(r.width()), text(r.height()));
      }
      m_sheetView->titleBlockChanged();
      // The values as kept (inside the block) shown again.
      afterEvent([this] {
        if (m_blockEditor) {
          fillPanel();
        }
      });
    };
    for (int i = 0; i < 4; ++i) {
      connect(boxes.at(i), &QDoubleSpinBox::valueChanged, this, typed);
      m_form->addRow(labels.at(i), boxes.at(i));
    }
  }
  // A line's Width, Pattern and Pattern Scale (mitcad#6007), the sheet's
  // Line tool's choices: the selected line's, else the Line tool's for the
  // lines it draws next (Thin, Continuous, 1 to start with). Pattern Scale
  // multiplies the pattern's dashes and gaps, unused (disabled) while the
  // pattern is Continuous.
  if (editor.selectedKind() == TitleBlockEditor::Kind::Line || editor.tool() == TitleBlockEditor::Tool::Line) {
    const bool ofLine = editor.selectedKind() == TitleBlockEditor::Kind::Line;
    const QString whose = ofLine ? QStringLiteral("line %1").arg(editor.selectedIndex() + 1)
                                 : QStringLiteral("Line tool");
    const BlockLineStyle shown = editor.shownLineStyle();
    const QString continuous = QStringLiteral("continuous");
    QComboBox* lineWidthBox = comboOf(widthChoices(), shown.width);
    lineWidthBox->setObjectName(QStringLiteral("titleBlockLineWidth"));
    lineWidthBox->setToolTip(ofLine ? tr("How wide the selected line is drawn")
                                    : tr("How wide the Line tool draws its next lines"));
    QComboBox* patternBox = comboOf(patternChoices(), shown.pattern);
    patternBox->setObjectName(QStringLiteral("titleBlockLinePattern"));
    patternBox->setToolTip(ofLine ? tr("How the selected line is broken into dashes")
                                  : tr("How the Line tool breaks its next lines into dashes"));
    auto* scaleBox = new QDoubleSpinBox;
    scaleBox->setObjectName(QStringLiteral("titleBlockLinePatternScale"));
    scaleBox->setRange(kBlockPatternScaleMin, kBlockPatternScaleMax);
    scaleBox->setDecimals(2);
    scaleBox->setSingleStep(0.5);
    scaleBox->setValue(shown.patternScale);
    scaleBox->setKeyboardTracking(false);
    scaleBox->setEnabled(shown.pattern != continuous);
    scaleBox->setToolTip(tr("Multiplies the length of the pattern's dashes and gaps; a continuous line has none"));
    const auto describe = [](const BlockLineStyle& style) {
      return QStringLiteral("%1, %2, pattern scale %3")
          .arg(style.width, style.pattern, QString::number(style.patternScale, 'g', 6));
    };
    qDebug().noquote() << QStringLiteral("Title block line style shown (%1): %2, %3")
                              .arg(whose, describe(shown),
                                   scaleBox->isEnabled() ? QStringLiteral("scale editable")
                                                         : QStringLiteral("scale disabled"));
    const auto chosen = [this, lineWidthBox, patternBox, scaleBox, continuous, describe] {
      if (!m_blockEditor) {
        return;
      }
      BlockLineStyle style;
      style.width = lineWidthBox->currentData().toString();
      style.pattern = patternBox->currentData().toString();
      style.patternScale = scaleBox->value();
      scaleBox->setEnabled(style.pattern != continuous);
      if (!m_blockEditor->setLineStyle(style)) {
        return;
      }
      const bool line = m_blockEditor->selectedKind() == TitleBlockEditor::Kind::Line;
      qDebug().noquote() << QStringLiteral("Title block line style (%1): %2")
                                .arg(line ? QStringLiteral("line %1").arg(m_blockEditor->selectedIndex() + 1)
                                          : QStringLiteral("Line tool"),
                                     describe(style));
      m_sheetView->titleBlockChanged();
    };
    connect(lineWidthBox, &QComboBox::currentIndexChanged, this, chosen);
    connect(patternBox, &QComboBox::currentIndexChanged, this, chosen);
    connect(scaleBox, &QDoubleSpinBox::valueChanged, this, chosen);
    m_form->addRow(tr("Line Width"), lineWidthBox);
    m_form->addRow(tr("Line Pattern"), patternBox);
    m_form->addRow(tr("Pattern Scale"), scaleBox);
  }
  // The selected field's label, text and text height.
  if (editor.selectedKind() == TitleBlockEditor::Kind::Field) {
    const int index = editor.selectedIndex();
    const BlockField& field = editor.fields().at(index);
    const auto logField = [this, index] {
      if (!m_blockEditor || m_blockEditor->selectedKind() != TitleBlockEditor::Kind::Field ||
          m_blockEditor->selectedIndex() != index) {
        return;
      }
      const BlockField& f = m_blockEditor->fields().at(index);
      qDebug().noquote() << QStringLiteral("Title block field %1: label %2, text %3, height %4, label height %5, "
                                           "align %6")
                                .arg(index + 1)
                                .arg(f.label, f.text,
                                     f.height > 0.0 ? QString::number(f.height, 'g', 6) : QStringLiteral("3.5"),
                                     f.labelHeight > 0.0 ? QString::number(f.labelHeight, 'g', 6) : QStringLiteral("2"),
                                     fieldAlignName(f.align));
    };
    auto* label = new QLineEdit(field.label);
    label->setObjectName(QStringLiteral("titleBlockFieldLabel"));
    label->setToolTip(tr("Written small in the cell's upper left corner"));
    connect(label, &QLineEdit::textEdited, this, [this](const QString& text) {
      if (m_blockEditor && m_blockEditor->setFieldLabel(text)) {
        m_sheetView->titleBlockChanged();
      }
    });
    connect(label, &QLineEdit::editingFinished, this, logField);
    m_form->addRow(tr("Label"), label);
    auto* text = new QLineEdit(field.text);
    text->setObjectName(QStringLiteral("titleBlockFieldText"));
    text->setPlaceholderText(QStringLiteral("{title}"));
    text->setToolTip(tr("Its value: names in braces, such as {material}, {release} or {param:Length}, come from the design"));
    // A reference to a parameter the design lacks (mitcad#2483: a template
    // from another design) is named under the field.
    QJsonArray parameters;
    try {
      parameters = readModel().queryArray(QStringLiteral("parameters"));
    } catch (const std::exception&) {
      // None known: nothing is named missing.
    }
    QLabel* missing = missingParametersLabel(QStringLiteral("titleBlockFieldMissing"));
    const auto edited = [this, missing, parameters](const QString& value) {
      if (m_blockEditor && m_blockEditor->setFieldText(value)) {
        m_sheetView->titleBlockChanged();
      }
      showMissingParameters(missing, value, parameters);
    };
    connect(text, &QLineEdit::textEdited, this, edited);
    connect(text, &QLineEdit::editingFinished, this, logField);
    // Insert Parameter… in its menu (mitcad#2483) and Insert Property…
    // (mitcad#4505: the names a field fills in by itself and the
    // template's own properties): the reference at the cursor, the
    // field's text then as typed.
    addInsertParameter(
        text, designParameters(m_host),
        [text, edited, logField] {
          edited(text->text());
          logField();
        },
        [this] {
          QStringList own;
          if (m_blockEditor) {
            for (const BlockProperty& p : m_blockEditor->properties()) {
              own.append(p.name.trimmed());
            }
          }
          return titleBlockPropertyEntries(own);
        });
    m_form->addRow(tr("Text"), text);
    m_form->addRow(QString(), missing);
    showMissingParameters(missing, field.text, parameters);
    auto* letters = new QLineEdit(field.height > 0.0 ? QString::number(field.height, 'g', 6) : QString());
    letters->setObjectName(QStringLiteral("titleBlockFieldHeight"));
    letters->setPlaceholderText(QStringLiteral("3.5"));
    letters->setToolTip(tr("The height of the text's capitals, mm"));
    connect(letters, &QLineEdit::editingFinished, this, [this, letters, logField] {
      const QString typed = letters->text().trimmed();
      QString number;
      if (!typed.isEmpty() && (!parsePlainNumber(typed, &number) || number.toDouble() <= 0.0)) {
        setStatus(tr("A text height is a size in millimeters, not %1.").arg(typed), true);
        return;
      }
      if (m_blockEditor && m_blockEditor->setFieldHeight(typed.isEmpty() ? 0.0 : number.toDouble())) {
        m_sheetView->titleBlockChanged();
      }
      logField();
    });
    m_form->addRow(tr("Text Height (mm)"), letters);
    // The label's height and where both texts sit across the cell
    // (mitcad#4505).
    auto* labelLetters =
        new QLineEdit(field.labelHeight > 0.0 ? QString::number(field.labelHeight, 'g', 6) : QString());
    labelLetters->setObjectName(QStringLiteral("titleBlockFieldLabelHeight"));
    labelLetters->setPlaceholderText(QStringLiteral("2"));
    labelLetters->setToolTip(tr("The height of the label's capitals, mm"));
    connect(labelLetters, &QLineEdit::editingFinished, this, [this, labelLetters, logField] {
      const QString typed = labelLetters->text().trimmed();
      QString number;
      if (!typed.isEmpty() && (!parsePlainNumber(typed, &number) || number.toDouble() <= 0.0)) {
        setStatus(tr("A label height is a size in millimeters, not %1.").arg(typed), true);
        return;
      }
      if (m_blockEditor && m_blockEditor->setFieldLabelHeight(typed.isEmpty() ? 0.0 : number.toDouble())) {
        m_sheetView->titleBlockChanged();
      }
      logField();
    });
    m_form->addRow(tr("Label Height (mm)"), labelLetters);
    QComboBox* align = comboOf({{QStringLiteral("left"), tr("Left")},
                                {QStringLiteral("center"), tr("Center")},
                                {QStringLiteral("right"), tr("Right")}},
                               fieldAlignName(field.align));
    align->setObjectName(QStringLiteral("titleBlockFieldAlign"));
    align->setToolTip(tr("Where the label and the text sit across the cell"));
    connect(align, &QComboBox::currentIndexChanged, this, [this, align, logField] {
      if (m_blockEditor && m_blockEditor->setFieldAlign(fieldAlignOf(align->currentData().toString()))) {
        m_sheetView->titleBlockChanged();
      }
      logField();
    });
    m_form->addRow(tr("Align"), align);
    // The label's and the text's Bold, Italic and Underline (mitcad#5430).
    for (const bool ofLabel : {true, false}) {
      const FieldStyle own = ofLabel ? field.labelStyle : field.style;
      QWidget* checks = textStyleChecks(
          fieldStyleJson(own),
          ofLabel ? QStringLiteral("titleBlockFieldLabelStyle") : QStringLiteral("titleBlockFieldStyle"),
          [this, ofLabel, logField](const QJsonValue& chosen) {
            if (m_blockEditor && m_blockEditor->setFieldStyle(ofLabel, fieldStyleOf(chosen.toObject()))) {
              m_sheetView->titleBlockChanged();
              qDebug().noquote() << QStringLiteral("Title block field %1 style: %2")
                                        .arg(ofLabel ? QStringLiteral("label") : QStringLiteral("text"),
                                             textStyleWords(chosen.toObject()));
            }
            logField();
          });
      m_form->addRow(ofLabel ? tr("Label Style") : tr("Text Style"), checks);
    }
  }
  if (editor.selectedKind() != TitleBlockEditor::Kind::None) {
    auto* remove = new QPushButton(tr("Delete"));
    remove->setObjectName(QStringLiteral("titleBlockDelete"));
    remove->setToolTip(tr("Deletes the selected line, field or image"));
    connect(remove, &QPushButton::clicked, this, [this] {
      if (!m_blockEditor) {
        return;
      }
      const QString gone = m_blockEditor->deleteSelected();
      if (!gone.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Title block %1 deleted").arg(gone);
      }
      m_sheetView->titleBlockChanged();
      afterEvent([this] {
        if (m_blockEditor) {
          fillPanel();
        }
      });
    });
    m_form->addRow(QString(), remove);
  }
  // The template's own properties (mitcad#4505): each one's name, as a
  // field's {name} writes it, and its default; Sheet… fills them in per
  // sheet. A rename renames the fields' {name}s too.
  const auto refill = [this] {
    afterEvent([this] {
      if (m_blockEditor) {
        fillPanel();
      }
    });
  };
  for (int i = 0; i < static_cast<int>(editor.properties().size()); ++i) {
    const BlockProperty& property = editor.properties().at(i);
    auto* row = new QWidget;
    auto* line = new QHBoxLayout(row);
    line->setContentsMargins(0, 0, 0, 0);
    auto* name = new QLineEdit(property.name);
    name->setObjectName(QStringLiteral("titleBlockPropertyName%1").arg(i + 1));
    name->setToolTip(tr("Its name; a field shows it written in braces, such as {Checked By}"));
    auto* value = new QLineEdit(property.value);
    value->setObjectName(QStringLiteral("titleBlockPropertyDefault%1").arg(i + 1));
    value->setPlaceholderText(tr("No default"));
    value->setToolTip(tr("What it shows until a sheet's Sheet… gives it a value"));
    auto* drop = new QPushButton(tr("Remove"));
    drop->setObjectName(QStringLiteral("titleBlockPropertyRemove%1").arg(i + 1));
    drop->setToolTip(tr("Removes this property from the template"));
    line->addWidget(name, 2);
    line->addWidget(value, 2);
    line->addWidget(drop);
    connect(name, &QLineEdit::editingFinished, this, [this, name, i, refill] {
      if (!m_blockEditor || i >= static_cast<int>(m_blockEditor->properties().size())) {
        return;
      }
      const QString old = m_blockEditor->properties().at(i).name;
      if (name->text().trimmed() == old.trimmed()) {
        return;
      }
      switch (m_blockEditor->propertyNameProblem(i, name->text())) {
      case PropertyNameProblem::Empty:
        setStatus(tr("A property needs a name."), true);
        return;
      case PropertyNameProblem::Brace:
        setStatus(tr("A property's name cannot hold a brace."), true);
        return;
      case PropertyNameProblem::BuiltIn:
        setStatus(tr("%1 is filled in by itself; give the property another name.").arg(name->text().trimmed()), true);
        return;
      case PropertyNameProblem::Taken:
        setStatus(tr("The template has a property of that name already."), true);
        return;
      case PropertyNameProblem::None:
        break;
      }
      if (m_blockEditor->renameProperty(i, name->text())) {
        qDebug().noquote() << QStringLiteral("Title block property %1 renamed: %2 to %3")
                                  .arg(i + 1)
                                  .arg(old, m_blockEditor->properties().at(i).name);
        m_sheetView->titleBlockChanged();
        refill();
      }
    });
    connect(value, &QLineEdit::editingFinished, this, [this, value, i] {
      if (m_blockEditor && m_blockEditor->setPropertyValue(i, value->text())) {
        qDebug().noquote() << QStringLiteral("Title block property %1 default: %2")
                                  .arg(i + 1)
                                  .arg(m_blockEditor->properties().at(i).value);
      }
    });
    connect(drop, &QPushButton::clicked, this, [this, i, refill] {
      if (m_blockEditor && i < static_cast<int>(m_blockEditor->properties().size())) {
        const QString gone = m_blockEditor->properties().at(i).name;
        if (m_blockEditor->removeProperty(i)) {
          qDebug().noquote() << QStringLiteral("Title block property removed: %1").arg(gone);
          refill();
        }
      }
    });
    m_form->addRow(i == 0 ? tr("Properties") : QString(), row);
  }
  auto* addProperty = new QPushButton(tr("Add Property"));
  addProperty->setObjectName(QStringLiteral("titleBlockPropertyAdd"));
  addProperty->setToolTip(tr("Adds a property of the template's own, filled in per sheet in Sheet…"));
  connect(addProperty, &QPushButton::clicked, this, [this, refill] {
    if (m_blockEditor) {
      const int at = m_blockEditor->addProperty();
      qDebug().noquote() << QStringLiteral("Title block property added: %1").arg(m_blockEditor->properties().at(at).name);
      refill();
    }
  });
  m_form->addRow(editor.properties().isEmpty() ? tr("Properties") : QString(), addProperty);
  auto* done = new QPushButton(tr("Done"));
  done->setObjectName(QStringLiteral("titleBlockDone"));
  done->setToolTip(tr("Stores the title block in the sheet; Save as Template… then keeps it in a library"));
  connect(done, &QPushButton::clicked, this, [this] { afterEvent([this] { finishTitleBlock(true); }); });
  auto* cancel = new QPushButton(tr("Cancel"));
  cancel->setObjectName(QStringLiteral("titleBlockCancel"));
  cancel->setToolTip(tr("Leaves the title block as it was"));
  connect(cancel, &QPushButton::clicked, this,
          [this] { afterEvent([this] { finishTitleBlock(false); }); });
  // Done and Cancel as one row at the form's bottom, in the platform's
  // order (mitcad#3027), not as two rows of their own.
  auto* buttons = new QDialogButtonBox;
  buttons->setObjectName(QStringLiteral("titleBlockButtons"));
  buttons->addButton(done, QDialogButtonBox::AcceptRole);
  buttons->addButton(cancel, QDialogButtonBox::RejectRole);
  m_form->addRow(QString(), buttons);
  // Done moves when a field's warning of a missing parameter shows or goes
  // (mitcad#2483): its place logged again.
  new PlaceWatcher(done, [this] { logButtons(); });
}

void DrawingWorkspace::addRevision() {
  if (!isOpen()) {
    return;
  }
  const std::optional<RevisionFields> fields = askRevision(this, tr("Add Revision"), RevisionFields(), false);
  if (!fields) {
    return;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_drawing_revision")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("description"), fields->description}};
  if (!fields->date.isEmpty()) {
    command.insert(QStringLiteral("date"), fields->date);
  }
  if (!fields->author.isEmpty()) {
    command.insert(QStringLiteral("author"), fields->author);
  }
  // Whether this sheet's template draws a revision table (mitcad#5159):
  // the simple title block draws none, nor a template without a table or
  // a title block.
  const QJsonObject own = m_answer.value(QStringLiteral("sheets"))
                              .toArray()
                              .at(m_sheet)
                              .toObject()
                              .value(QStringLiteral("template"))
                              .toObject();
  const bool drawsTable = own.value(QStringLiteral("show_title_block")).toBool(true) &&
                          own.value(QStringLiteral("revision_table")).isObject();
  if (run(command) && !drawsTable) {
    qDebug().noquote() << QStringLiteral("Drawing revision added without a revision table on sheet %1").arg(m_sheet + 1);
    setStatus(tr("This sheet's template draws no revision table: add one in Edit Title Block."), false);
  }
}

void DrawingWorkspace::editRevision(const QString& letter) {
  RevisionFields current;
  for (const QJsonValue& value : m_answer.value(QStringLiteral("revisions")).toArray()) {
    const QJsonObject revision = value.toObject();
    if (revision.value(QStringLiteral("letter")).toString() == letter) {
      current.description = revision.value(QStringLiteral("description")).toString();
      current.date = revision.value(QStringLiteral("date")).toString();
      current.author = revision.value(QStringLiteral("author")).toString();
    }
  }
  const std::optional<RevisionFields> fields = askRevision(this, tr("Revision %1").arg(letter), current, true);
  if (!fields) {
    return;
  }
  if (fields->remove) {
    run({{QStringLiteral("cmd"), QStringLiteral("delete_drawing_revision")},
         {QStringLiteral("drawing"), m_drawing},
         {QStringLiteral("revision"), letter}});
    return;
  }
  run({{QStringLiteral("cmd"), QStringLiteral("edit_drawing_revision")},
       {QStringLiteral("drawing"), m_drawing},
       {QStringLiteral("revision"), letter},
       {QStringLiteral("description"), fields->description},
       {QStringLiteral("date"), fields->date},
       {QStringLiteral("author"), fields->author}});
}

void DrawingWorkspace::logTitleBlock(const QJsonObject& sheet) {
  QStringList fields;
  for (const QJsonValue& value : sheet.value(QStringLiteral("title_fields")).toArray()) {
    const QJsonObject field = value.toObject();
    const QString label = field.value(QStringLiteral("label")).toString();
    if (!label.isEmpty()) {
      fields << QStringLiteral("%1=%2").arg(label, field.value(QStringLiteral("text")).toString());
    }
  }
  const QJsonObject own = sheet.value(QStringLiteral("template")).toObject();
  const QString line = QStringLiteral("Drawing title block (%1): %2")
                           .arg(own.isEmpty() ? QStringLiteral("simple") : own.value(QStringLiteral("choice")).toString(),
                                fields.join(QStringLiteral(" | ")));
  if (line != m_loggedTitle) {
    m_loggedTitle = line;
    qDebug().noquote() << line;
  }
  // Its lines drawn other than thin and continuous, with their Pattern
  // Scale (mitcad#6007), as the sheet draws them: "dashed_thick scale 2".
  QStringList styled;
  int thin = 0;
  for (const QJsonValue& value : sheet.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = value.toObject();
    if (group.value(QStringLiteral("class")).toString() != QStringLiteral("title-block")) {
      continue;
    }
    for (const QJsonValue& itemValue : group.value(QStringLiteral("items")).toArray()) {
      const QJsonObject item = itemValue.toObject();
      if (!item.contains(QStringLiteral("line"))) {
        continue;
      }
      const QString pen = item.value(QStringLiteral("pen")).toString();
      if (pen == QStringLiteral("thin") && !item.contains(QStringLiteral("dash_scale"))) {
        ++thin;
        continue;
      }
      styled << QStringLiteral("%1 scale %2").arg(pen).arg(item.value(QStringLiteral("dash_scale")).toDouble(1.0), 0,
                                                            'g', 6);
    }
  }
  const QString lines = QStringLiteral("Drawing title block lines (%1): %2 thin, styled: %3")
                            .arg(own.isEmpty() ? QStringLiteral("simple") : own.value(QStringLiteral("choice")).toString())
                            .arg(thin)
                            .arg(styled.isEmpty() ? QStringLiteral("none") : styled.join(QStringLiteral(", ")));
  if (lines != m_loggedTitleLines) {
    m_loggedTitleLines = lines;
    qDebug().noquote() << lines;
  }
  QStringList rows;
  for (const QJsonValue& value : m_answer.value(QStringLiteral("revisions")).toArray()) {
    const QJsonObject revision = value.toObject();
    rows << QStringLiteral("%1 %2").arg(revision.value(QStringLiteral("letter")).toString(),
                                        revision.value(QStringLiteral("description")).toString());
  }
  const QString revisions =
      QStringLiteral("Drawing revisions: %1").arg(rows.isEmpty() ? QStringLiteral("none") : rows.join(QStringLiteral("; ")));
  if (revisions != m_loggedRevisions) {
    m_loggedRevisions = revisions;
    qDebug().noquote() << revisions;
  }
  // The model's annotations the views bring in (mitcad#1406), each with
  // the view that draws it.
  QStringList items;
  for (const QJsonValue& value : sheet.value(QStringLiteral("model_items")).toArray()) {
    const QJsonObject item = value.toObject();
    items << QStringLiteral("%1 in view %2")
                 .arg(item.value(QStringLiteral("name")).toString())
                 .arg(item.value(QStringLiteral("view")).toInt());
  }
  const QString modelItems =
      QStringLiteral("Drawing model items: %1").arg(items.isEmpty() ? QStringLiteral("none") : items.join(QStringLiteral("; ")));
  if (modelItems != m_loggedModelItems) {
    m_loggedModelItems = modelItems;
    qDebug().noquote() << modelItems;
  }
}

QString DrawingWorkspace::fileBaseName() const {
  const QString design = m_host.designFile();
  // Drawings and cut sheets counted together (mitcad#5790): a drawing and a
  // cut sheet never suggest one file.
  QJsonArray drawings;
  if (!design.isEmpty()) {
    try {
      drawings = readModel().queryArray(QStringLiteral("drawings"));
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Drawings not counted for the file name: %1")
                                .arg(logname::text(QString::fromUtf8(e.what())));
    }
  }
  return designDrawingFileBase(design, m_name, drawings);
}

void DrawingWorkspace::exportDrawing(const QString& format) {
  // The design's file name (mitcad#5484), the drawing's own while it has
  // none.
  const QString suggested = QDir(m_host.exportStartFolder(QDir::homePath()))
                                .filePath(fileBaseName() + QLatin1Char('.') + format);
  const QString title = m_sawPlan    ? tr("Export Saw Plan")
                        : m_cutSheet ? tr("Export Cut Sheet")
                                     : tr("Export Drawing");
  qInfo().noquote() << QStringLiteral("%1 suggests %2")
                           .arg(m_cutSheet ? QStringLiteral("Export Cut Sheet") : QStringLiteral("Export Drawing"),
                                logname::file(QFileInfo(suggested).fileName()));
  if (format == QStringLiteral("dxf")) {
    // In the sheet's length unit (the design's when it has none) unless
    // another is chosen (mitcad#1408).
    const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(m_sheet).toObject();
    const QString own = m_cutSheet ? QString() : sheet.value(QStringLiteral("units")).toString();
    const QString offered = own.isEmpty() ? m_host.model().lengthUnit() : own;
    QString unit = offered;
    const QString path = dialogSaveDxf(this, title, suggested, unit);
    if (path.isEmpty()) {
      return;
    }
    rememberDialogFolder(DialogGroup::Export, path);
    exportTo(path, unit == offered ? QString() : unit);
    return;
  }
  const QString filter = format == QStringLiteral("pdf")   ? tr("PDF (*.pdf)")
                         : format == QStringLiteral("svg") ? tr("SVG (*.svg)")
                                                           : tr("DWG (*.dwg)");
  const QString path = dialogSaveFileName(this, title, suggested, filter);
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  exportTo(path);
}

void DrawingWorkspace::exportDrafting(DraftingFile kind) {
  if (m_cutSheet) {
    return;
  }
  const bool dwg = kind == DraftingFile::Dwg;
  const QString suggested =
      QDir(m_host.exportStartFolder(QDir::homePath()))
          .filePath(m_name + (dwg ? QStringLiteral(".dwg") : QStringLiteral(".dxf")));
  // The DXF version as the dialog's file type (mitcad#5131,
  // docs/ui-conventions.md "A file's form in its save dialog"): the
  // drawing's own first; another one chosen is written in its form.
  QString offered = m_answer.value(QStringLiteral("drafting_dxf_version")).toString();
  QString version = offered;
  // A DWG file is written in the drawing's own version.
  const QString path =
      dwg ? dialogSaveFileName(this, tr("Export DWG with Model and Layouts"), suggested, tr("DWG (*.dwg)"))
          : dialogSaveDxfVersion(this, tr("Export DXF with Model and Layouts"), suggested, version);
  if (path.isEmpty()) {
    return;
  }
  if (offered.isEmpty()) {
    // A drawing not read yet: the writer's version for a new drawing,
    // which the dialog offered first.
    offered = QStringLiteral("AC1027");
  }
  rememberDialogFolder(DialogGroup::Export, path);
  QJsonObject command{{QStringLiteral("cmd"),
                       dwg ? QStringLiteral("drafting_export_dwg") : QStringLiteral("drafting_export_dxf")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("path"), path}};
  if (!dwg && version != offered && !dxfVersionName(version).isEmpty()) {
    command.insert(QStringLiteral("version"), dxfVersionName(version));
  }
  // The Model tab's window as the file's active view (mitcad#5226).
  if (const QJsonValue active = draftActiveView(); active.isArray()) {
    command.insert(QStringLiteral("active_view"), active);
  }
  QJsonObject result;
  qDebug().noquote() << QStringLiteral("Drafting %1 export: %2")
                            .arg(dwg ? QStringLiteral("DWG") : QStringLiteral("DXF"), QDir::toNativeSeparators(path));
  if (!m_host.runModelCommand(command, &result)) {
    setStatus(mitcad::modelMessage(m_host.lastError()), true);
    return;
  }
  const int layouts = result.value(QStringLiteral("layouts")).toInt();
  // The drawing's constraints go in MitCad's own records; one holding an
  // object no longer there is not written (mitcad#5117).
  const int notWritten = result.value(QStringLiteral("constraints_not_written")).toInt();
  qInfo().noquote() << QStringLiteral("Exported %1: drafting of drawing %2, %3 layouts")
                           .arg(path, m_name)
                           .arg(layouts);
  QString status = tr("Exported %1 (%n layout(s)).", nullptr, layouts).arg(QDir::toNativeSeparators(path));
  if (notWritten > 0) {
    qInfo().noquote() << QStringLiteral("Exported %1: %2 constraints not written").arg(path).arg(notWritten);
    status += QLatin1Char(' ');
    status += tr("%n constraint(s) not written: an object they hold is gone.", nullptr, notWritten);
  }
  // The version written (mitcad#5131); what it has no form for left out
  // is counted, each of the export's notes logged.
  const QString written = result.value(QStringLiteral("version")).toString();
  const QString format =
      (dwg ? QStringLiteral("DWG %1") : QStringLiteral("DXF %1")).arg(dwg ? written : dxfVersionLabel(written));
  qInfo().noquote() << QStringLiteral("Exported %1: %2 version %3")
                           .arg(path, dwg ? QStringLiteral("DWG") : QStringLiteral("DXF"),
                                dwg ? written : dxfVersionLabel(written));
  for (const QJsonValue note : result.value(QStringLiteral("notes")).toArray()) {
    qInfo().noquote() << QStringLiteral("Exported %1: %2").arg(path, note.toString());
  }
  int leftOut = 0;
  const QJsonObject left = result.value(QStringLiteral("left_out")).toObject();
  for (auto it = left.begin(); it != left.end(); ++it) {
    leftOut += it.value().toInt();
  }
  if (leftOut > 0) {
    status += QLatin1Char(' ');
    status += tr("%n object(s) left out: %1 has none of their kind.", nullptr, leftOut).arg(format);
  }
  setStatus(status, false);
}

bool DrawingWorkspace::exportTo(const QString& path, const QString& units) {
  // A cut sheet (mitcad#853): its parts' outlines, their names with Part
  // Names on the LABEL Layer.
  if (m_cutSheet && !m_sawPlan) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("export_cut_sheet")},
                        {QStringLiteral("path"), path},
                        {QStringLiteral("drawing"), m_drawing},
                        {QStringLiteral("labels"), m_cutLabels}};
    if (!units.isEmpty()) {
      command.insert(QStringLiteral("units"), units);
    }
    QJsonObject result;
    qDebug().noquote() << QStringLiteral("Drawing export: %1").arg(QDir::toNativeSeparators(path));
    if (!m_host.runModelCommand(command, &result)) {
      setStatus(mitcad::modelMessage(m_host.lastError()), true);
      return false;
    }
    const int parts = result.value(QStringLiteral("parts")).toInt();
    // A DXF file's length unit (mitcad#1408).
    const QString written = result.value(QStringLiteral("units")).toString();
    const QString inUnit = written.isEmpty() ? QString() : QStringLiteral(", in %1").arg(written);
    qInfo().noquote()
        << QStringLiteral("Exported %1: cut sheet %2, %3 parts%4").arg(path, m_name).arg(parts).arg(inUnit);
    setStatus(tr("Exported %1 (%n component(s)%2).", nullptr, parts).arg(QDir::toNativeSeparators(path), inUnit),
              false);
    return true;
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("export_drawing")},
                      {QStringLiteral("path"), path},
                      {QStringLiteral("drawing"), m_drawing}};
  const QString title = m_title ? m_title() : QString();
  if (!title.isEmpty()) {
    command.insert(QStringLiteral("title"), title);
  }
  if (!units.isEmpty()) {
    command.insert(QStringLiteral("units"), units);
  }
  // A review copy (mitcad#3649): with the out-of-date views' markers.
  if (m_includeViewWarnings) {
    command.insert(QStringLiteral("include_view_warnings"), true);
  }
  // A PDF without form fields when they are off (mitcad#6963).
  if (!m_fillableFields) {
    command.insert(QStringLiteral("fillable_fields"), false);
  }
  QJsonObject result;
  qDebug().noquote() << QStringLiteral("Drawing export: %1").arg(QDir::toNativeSeparators(path));
  if (!m_host.runModelCommand(command, &result)) {
    setStatus(mitcad::modelMessage(m_host.lastError()), true);
    return false;
  }
  if (m_includeViewWarnings) {
    qDebug().noquote() << QStringLiteral("Drawing export view warnings: %1")
                              .arg(result.value(QStringLiteral("view_warnings")).toInt());
  }
  const int sheets = result.value(QStringLiteral("sheets")).toInt();
  // A DXF file's length unit (mitcad#1408).
  const QString written = result.value(QStringLiteral("file_units")).toString();
  const QString inUnit = written.isEmpty() ? QString() : QStringLiteral(", in %1").arg(written);
  qInfo().noquote()
      << QStringLiteral("Exported %1: drawing %2, %3 sheets%4").arg(path, m_name).arg(sheets).arg(inUnit);
  setStatus(tr("Exported %1 (%n sheet(s)%2).", nullptr, sheets).arg(QDir::toNativeSeparators(path), inUnit),
            false);
  return true;
}

void DrawingWorkspace::setIncludeViewWarnings(bool on) {
  if (m_viewWarningsAction != nullptr && m_viewWarningsAction->isChecked() != on) {
    const QSignalBlocker quiet(m_viewWarningsAction);
    m_viewWarningsAction->setChecked(on);
  }
  if (on == m_includeViewWarnings) {
    return;
  }
  m_includeViewWarnings = on;
  qDebug().noquote() << QStringLiteral("Drawing Include View Warnings: %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
}

void DrawingWorkspace::setSnapGrid(bool on) {
  if (!isOpen() || m_cutSheet || on == m_snapGrid) {
    emit snapGridChanged(m_snapGrid);
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing Snap to Grid: %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  const QJsonObject command =
      drawingDefaultsEdit(m_drawing, QStringLiteral("snap_grid"), on ? QStringLiteral("true") : QStringLiteral("false"));
  // The sheet answers with the drawing's setting (showSheet); refused, the
  // entry shows it as it is.
  if (!run(command)) {
    emit snapGridChanged(m_snapGrid);
  }
}

QStringList DrawingWorkspace::writeSheetsSvg(const QString& folder, QString& error) {
  const QString path = QDir(folder).filePath(QStringLiteral("sheet.svg"));
  QJsonObject command{{QStringLiteral("path"), path}, {QStringLiteral("drawing"), m_drawing}};
  if (m_cutSheet && !m_sawPlan) {
    command.insert(QStringLiteral("cmd"), QStringLiteral("export_cut_sheet"));
    command.insert(QStringLiteral("labels"), m_cutLabels);
  } else {
    command.insert(QStringLiteral("cmd"), QStringLiteral("export_drawing"));
    const QString title = m_title ? m_title() : QString();
    if (!title.isEmpty()) {
      command.insert(QStringLiteral("title"), title);
    }
  }
  QJsonObject result;
  if (!m_host.runModelCommand(command, &result)) {
    error = mitcad::modelMessage(m_host.lastError());
    return {};
  }
  // A drawing's SVG files, one per sheet (the second sheet.svg's sheet-2.svg,
  // …); a cut sheet's one file.
  QStringList files;
  for (const QJsonValue& file : result.value(QStringLiteral("files")).toArray()) {
    files << file.toString();
  }
  if (files.isEmpty()) {
    files << path;
  }
  return files;
}

void DrawingWorkspace::setStatus(const QString& text, bool error) {
  if (!text.isEmpty()) {
    m_host.showStatus(text, error ? NoticeLevel::Error : NoticeLevel::Information);
  }
}

void DrawingWorkspace::setRefusalStatus(const QString& text, const QJsonObject& command) {
  // About the command the value was for (mitcad#5381): its success with
  // a value it takes puts the error right, as the band does for a refusal
  // of the model's.
  if (!text.isEmpty()) {
    m_host.showSubjectStatus(text, NoticeLevel::Error, MessageLog::commandSubject(command));
  }
}

void DrawingWorkspace::place() {
  // The whole view, edge to edge (mitcad#1008): no 3D view shows around the
  // drawing. Its bar and sheet start below the rows that float over the
  // view's top (the Floating layout's title row and toolbar) and keep clear
  // of the view's other overlays (overlayInsets); what is above and beside
  // them is the drawing's background.
  const QRect whole = m_viewer->rect();
  const QMargins insets = m_viewer->overlayInsets();
  const QRect area = whole.marginsRemoved(insets);
  // The cards floating at the view's sides (the Floating layout's Drawings
  // card) stand in a column of their own (mitcad#1990, owner on test build
  // 10): the bar and the sheet start right of a card at the left, so that
  // the card lines up with the bar's top as the Browser does with the 3D
  // view's, and nothing lies under it (mitcad#725: Close Drawing lay under
  // the browser). A card at the right only narrows the bar's controls.
  const int band = std::max(m_bar->sizeHint().height(), 40);
  const QRect barRow(area.left(), area.top(), area.width(), band);
  constexpr int kEdge = 24; // how near a side a card stands to count
  constexpr int kGap = 8;
  int besideLeft = 0; // the column's start, from the area's left
  int barRight = 0;   // the bar's controls' end, from the area's right
  QRect leftCard;     // the widest card at the left, in the view
  for (const QRect& card : m_viewer->coveredRects()) {
    const bool atLeft = card.left() <= area.left() + kEdge && card.right() < area.center().x();
    const bool atRight = card.right() >= area.right() - kEdge && card.left() > area.center().x();
    if (atLeft && card.intersects(area)) {
      const int beside = card.right() + 1 + kGap - area.left();
      if (beside > besideLeft) {
        besideLeft = beside;
        leftCard = card;
      }
    } else if (atRight && card.intersects(barRow)) {
      barRight = std::max(barRight, area.right() + 1 + kGap - card.left());
    }
  }
  if (besideLeft > area.width() / 2) {
    besideLeft = 0; // a window too narrow for a column: the card floats over it
    leftCard = QRect();
  }
  if (barRight > (area.width() - besideLeft) / 2) {
    barRight = 0;
  }
  m_column->setContentsMargins(insets + QMargins(besideLeft, 0, 0, 0));
  m_bar->layout()->setContentsMargins(6, 4, 6 + barRight, 4);
  m_sheetView->setFitMargins(QMargins());
  fitTools(area.width() - besideLeft - barRight);
  if (whole != geometry()) {
    setGeometry(whole);
  }
  // "Drawing column at x,y beside card x,y WxH" (or "beside no card"): where
  // the bar and the sheet start and the card left of them, in the window.
  if (uiPlacesLogged() && window() != nullptr) {
    const QPoint column = m_viewer->mapTo(window(), QPoint(area.left() + besideLeft, area.top()));
    QString beside = QStringLiteral("no card");
    if (leftCard.isValid()) {
      const QPoint at = m_viewer->mapTo(window(), leftCard.topLeft());
      beside = QStringLiteral("card %1,%2 %3x%4").arg(at.x()).arg(at.y()).arg(leftCard.width()).arg(leftCard.height());
    }
    const QString line = QStringLiteral("Drawing column at %1,%2 beside %3").arg(column.x()).arg(column.y()).arg(beside);
    if (isVisible() && line != m_loggedColumn) {
      m_loggedColumn = line;
      qDebug().noquote() << line;
    }
    // "Drawing column ends at x": the right end of the bar, the sheet and
    // its panel, in the window; a card on the view's right edge (the Chat
    // card, mitcad#3645) stands right of it.
    const QString end =
        QStringLiteral("Drawing column ends at %1").arg(m_viewer->mapTo(window(), QPoint(area.right() + 1, 0)).x());
    if (isVisible() && end != m_loggedColumnEnd) {
      m_loggedColumnEnd = end;
      qDebug().noquote() << end;
    }
  }
}

void DrawingWorkspace::setRibbonTools(std::function<QWidget*(const QString&)> buttonOf) {
  m_ribbonPlace = std::move(buttonOf);
  const bool own = !m_ribbonPlace;
  m_close->setVisible(own);
  m_toolRow->setVisible(own && !m_cutSheet);
  m_cutRow->setVisible(own && m_cutSheet);
  // Sheet… and Add Revision… are the ribbon's Sheet group's (mitcad#1990);
  // a cut sheet's Material… stays on the bar.
  m_sheetButton->setVisible(own || m_cutSheet);
  m_addRevision->setVisible(own && !m_cutSheet);
  m_snapGridButton->setVisible(own && !m_cutSheet);
  m_toolsWidth = -1;
  if (isVisible()) {
    place();
  }
}

void DrawingWorkspace::setCutLabels(bool on) {
  if (on != m_cutLabelsAction->isChecked()) {
    m_cutLabelsAction->setChecked(on); // comes back here
    return;
  }
  if (on == m_cutLabels) {
    return;
  }
  m_cutLabels = on;
  qDebug().noquote() << QStringLiteral("Cut sheet labels: %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
}

void DrawingWorkspace::addBarAction(QAction* action) {
  if (action == nullptr || m_barRow == nullptr) {
    return;
  }
  // As the bar's own buttons: its icon and its name, a flat button that
  // takes no focus; the action gives the tooltip and the enabled state.
  auto* b = new QToolButton;
  b->setObjectName(QStringLiteral("drawingBar_") + action->objectName());
  b->setDefaultAction(action);
  b->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  b->setAutoRaise(true);
  b->setFocusPolicy(Qt::NoFocus);
  m_barRow->insertWidget(m_barRow->indexOf(m_addRevision) + 1 + int(m_barActions.size()), b);
  m_barActions.append(b);
  fitBarRow();
  connect(b, &QToolButton::clicked, this,
          [action] { qDebug().noquote() << QStringLiteral("Drawing bar: %1").arg(loggedName(action)); });
}

void DrawingWorkspace::logPlaces() { logButtons(); }

void DrawingWorkspace::fitTools(int width) {
  if (m_ribbonPlace) {
    return; // the ribbon's tab has the tools
  }
  if (width == m_toolsWidth) {
    return; // as fitted for this width (place runs on every frame)
  }
  m_toolsWidth = width;
  // The views' tools show their names beside their icons when the row has
  // room for them, else their icons only, their names in their tooltips
  // (mitcad#725: beside a floating card the bar is narrower).
  const auto names = [this](bool shown) {
    for (const DrawingToolDef& tool : drawingTools()) {
      QToolButton* b = m_toolButtons.value(tool.id);
      if (tool.iconOnly || b == nullptr) {
        continue;
      }
      b->setToolButtonStyle(shown ? Qt::ToolButtonTextBesideIcon : Qt::ToolButtonIconOnly);
      b->setToolTip(shown ? tool.tooltip : QStringLiteral("%1: %2").arg(tool.name, tool.tooltip));
    }
    m_bar->layout()->invalidate();
  };
  names(true);
  const bool compact = m_bar->sizeHint().width() > width;
  if (compact) {
    names(false);
  }
  if (compact != m_compactTools) {
    m_compactTools = compact;
    qDebug().noquote() << QStringLiteral("Drawing tools: %1").arg(compact ? QStringLiteral("icons") : QStringLiteral("names"));
    QTimer::singleShot(0, this, [this] { logButtons(); });
  }
}

bool DrawingWorkspace::event(QEvent* event) {
  // Delete and Esc are the drawing's wherever the focus is in it, before
  // the window's shortcuts: they never reach the model behind the sheet.
  // A text field takes them first (it accepts them for itself).
  if (event->type() == QEvent::ShortcutOverride && isOpen()) {
    const auto* pressed = static_cast<QKeyEvent*>(event);
    const int key = pressed->key();
    if (unmodified(pressed) && (isDeleteKey(key) || key == Qt::Key_Escape)) {
      event->accept();
      return true;
    }
    // Re-attach's Enter keeps the pick it asks for (mitcad#4574).
    if (m_reattach != 0 && unmodified(pressed) && (key == Qt::Key_Return || key == Qt::Key_Enter)) {
      event->accept();
      return true;
    }
    // A model command's shortcut (Extrude's E, …) would close the drawing
    // and start the command (MainWindow::trigger): taken here, it does
    // nothing (mitcad#725; keyPressEvent says so).
    if (isModelShortcut(pressed)) {
      event->accept();
      return true;
    }
  }
  return QWidget::event(event);
}

void DrawingWorkspace::keyPressEvent(QKeyEvent* event) {
  if (isOpen() && isModelShortcut(event)) {
    qDebug().noquote() << QStringLiteral("Drawing shortcut ignored: %1")
                              .arg(QKeySequence(event->keyCombination()).toString(QKeySequence::PortableText));
    event->accept();
    return;
  }
  if (!unmodified(event)) {
    QWidget::keyPressEvent(event);
    return;
  }
  if (isOpen() && isDeleteKey(event->key())) {
    if (m_blockEditor) {
      const QString gone = m_blockEditor->deleteSelected();
      if (!gone.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Title block %1 deleted").arg(gone);
        m_sheetView->titleBlockChanged();
        fillPanel();
      }
      return;
    }
    if (m_tool == nullptr && m_sheetView->selectionSize() > 1) {
      deleteSelection();
    } else if (m_tool == nullptr && m_sheetView->selectedAnnotation() != 0) {
      deleteAnnotation(m_sheetView->selectedAnnotation());
    } else if (m_tool == nullptr && m_sheetView->selectedView() != 0) {
      deleteView(m_sheetView->selectedView());
    }
    return;
  }
  if (isOpen() && event->key() == Qt::Key_Escape) {
    escape();
    return;
  }
  // Re-attach (mitcad#4574): Enter keeps the pick asked for, the next one
  // is asked.
  if (isOpen() && m_reattach != 0 && (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter)) {
    keepReattachPick();
    return;
  }
  QWidget::keyPressEvent(event);
}

QWidget* DrawingWorkspace::sheetView() const { return m_sheetView; }

void DrawingWorkspace::setSpaceMouseRates(const SpaceMouseRates& rates, SpaceMouseMode mode) {
  m_sheetView->setSpaceMouseRates(rates, mode);
}

void DrawingWorkspace::spaceMouseInput(bool deflected) { m_sheetView->spaceMouseInput(deflected); }

void DrawingWorkspace::setReverseZoomReader(std::function<bool()> reader) {
  m_sheetView->setReverseZoomReader(std::move(reader));
}

void DrawingWorkspace::fitSheet() { m_sheetView->fit(); }

bool DrawingWorkspace::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_bar && event->type() == QEvent::Resize) {
    fitBarRow();
  }
  if (watched == m_viewer && event->type() == QEvent::Resize && isVisible()) {
    place();
  }
  // Another of the view's children came above the drawing (open): back
  // under it at once, within that child's own raise, as the Start page does
  // (mitcad#6376). From a queued call the drawing came back only after the
  // frames painted before it, and a window resized by dragging could show
  // the cube's buttons over the sheet (mitcad#6380). The drawing's own
  // raise sends no event here (it does not watch itself); the version
  // watermark goes back above the sheet within it (its eventFilter).
  if (watched != m_viewer && event->type() == QEvent::ZOrderChange && !isHidden()) {
    raise();
  }
  // The 3D view under the sheet can have the keyboard (a click on the strip
  // between the floating cards): its keys are the drawing's then too, as
  // escapeDrawing has it, so a model shortcut does not leave the drawing
  // there either (mitcad#725).
  if (watched == m_viewer && isOpen() && isVisible() &&
      (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress)) {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (isModelShortcut(key)) {
      if (event->type() == QEvent::KeyPress) {
        qDebug().noquote() << QStringLiteral("Drawing shortcut ignored: %1")
                                  .arg(QKeySequence(key->keyCombination()).toString(QKeySequence::PortableText));
      }
      event->accept();
      return true;
    }
  }
  // A press on a sheet's tab shows its sheet (mitcad#725), whatever the
  // tab bar then does with it: it makes the same tab current, which is no
  // change. Logged with the tab Qt finds there, for the Windows test.
  if (watched == m_tabs && event->type() == QEvent::MouseButtonPress) {
    const auto* press = static_cast<QMouseEvent*>(event);
    if (press->button() == Qt::LeftButton) {
      const int tab = m_tabs->tabAt(press->position().toPoint());
      m_tabDragSheet = -1;
      m_tabsMoved = false;
      // The Model tab (mitcad#4737, owner's decisions of 14.12.2026): the
      // model space shown, the press kept from the bar, so that the tab is
      // never dragged from its place first.
      if (tab >= 0 && m_tabs->tabData(tab).toInt() == kModelTabData) {
        qDebug().noquote() << QStringLiteral("Drawing Model tab pressed");
        showModelSpace(true);
        return true;
      }
      const int index = tab >= kFirstSheetTab ? tab - kFirstSheetTab : -1;
      qDebug().noquote() << QStringLiteral("Drawing sheet tab pressed: %1")
                                .arg(index >= 0 ? QString::number(index + 1) : QStringLiteral("none"));
      // A sheet's tab leaves the model space (mitcad#4737).
      if (index >= 0 && m_modelShown) {
        showModelSpace(false);
      }
      // A title block edited on the sheet shown is kept with a model
      // command (mitcad#6418): after the press, which the bar does not get,
      // so that no drag of the tab starts from it.
      if (m_blockEditor && index >= 0 && index != m_sheet) {
        afterEvent([this, index] { switchSheet(index); });
        return true;
      }
      switchSheet(index);
      // The sheet whose tab may now be dragged (mitcad#3187).
      m_tabDragSheet = index >= 0 ? m_tabs->tabData(tab).toInt() : -1;
    }
  }
  // The button up after a press on a tab: once the bar has let the tab go
  // where it was dragged, its sheet moves there.
  if (watched == m_tabs && event->type() == QEvent::MouseButtonRelease && m_tabDragSheet >= 0 &&
      static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton) {
    afterEvent([this] { finishTabDrag(); });
  }
  return QWidget::eventFilter(watched, event);
}

void DrawingWorkspace::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  QTimer::singleShot(0, this, [this] { logButtons(); });
}

// The drawing covers the whole 3D view (place) and is its child: a mouse
// event one of its controls leaves (the sheet tab bar and its scroll
// buttons take the left button alone, the bar's labels and its empty space
// none) went on to the view, whose right click's release opened the
// modeling menu (Repeat Joint, Undo, …): on Windows before the tab's own
// menu, which comes after the release (mitcad#3644). Taken here, the press
// and the release stay the drawing's; Qt still sends the menu request to
// the widget pressed (the tab bar: sheetMenu), on the press or on the
// release as the platform has it, whether the mouse event was taken or
// not. The sheet's canvas takes its own (DrawingSheetView).
void DrawingWorkspace::keepMouse(QMouseEvent* event, const char* what) {
  event->accept();
  if (event->button() == Qt::RightButton) {
    qDebug().noquote() << QStringLiteral("Drawing kept right %1 on %2")
                              .arg(QLatin1String(what), inputPlace(event->position().toPoint()));
  }
}

QString DrawingWorkspace::inputPlace(const QPoint& at) const {
  const QWidget* under = childAt(at);
  if (under != nullptr && (under == m_tabs || m_tabs->isAncestorOf(under))) {
    return QStringLiteral("the sheet tabs");
  }
  if (under != nullptr && (under == m_bar || m_bar->isAncestorOf(under))) {
    return QStringLiteral("the drawing bar");
  }
  return QStringLiteral("the drawing");
}

void DrawingWorkspace::mousePressEvent(QMouseEvent* event) { keepMouse(event, "press"); }
void DrawingWorkspace::mouseReleaseEvent(QMouseEvent* event) { keepMouse(event, "release"); }
void DrawingWorkspace::mouseDoubleClickEvent(QMouseEvent* event) { keepMouse(event, "double-click"); }
// Only with a button held (the drawing tracks no hover): a right drag
// begun on the bar orbits no 3D view under it.
void DrawingWorkspace::mouseMoveEvent(QMouseEvent* event) { event->accept(); }

// A menu request no control took (the bar's labels, its empty space):
// no menu, neither the window's nor the 3D view's.
void DrawingWorkspace::contextMenuEvent(QContextMenuEvent* event) {
  event->accept();
  if (event->reason() == QContextMenuEvent::Mouse) {
    qDebug().noquote() << QStringLiteral("Drawing menu request kept on %1").arg(inputPlace(event->pos()));
  }
}

// A wheel turn the bar left zooms no 3D view under the drawing.
void DrawingWorkspace::wheelEvent(QWheelEvent* event) { event->accept(); }

void DrawingWorkspace::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  QTimer::singleShot(0, this, [this] { logButtons(); });
}

void DrawingWorkspace::logButtons() {
  if (!isVisible()) {
    return;
  }
  // The places as they will be drawn: the layouts settled first (a panel
  // just built is laid out once its layout runs).
  if (layout() != nullptr) {
    layout()->activate();
  }
  if (m_bar->layout() != nullptr) {
    m_bar->layout()->activate();
  }
  if (m_panel->layout() != nullptr) {
    m_panel->layout()->activate();
  }
  // Its fields in their scroll area (GitHub mitcad/Mitcad#694): laid out,
  // then the area sized to them, before their places are read. The area
  // hears of fields added only through a chain of posted layout requests
  // that may come after this.
  QWidget* page = m_panelScroll->widget();
  if (page->layout() != nullptr) {
    page->layout()->activate();
  }
  m_form->activate();
  {
    QEvent request(QEvent::LayoutRequest);
    QCoreApplication::sendEvent(m_panelScroll, &request);
  }
  // The layouts are settled for every user; the rest only makes the places.
  if (!uiPlacesLogged()) {
    return;
  }
  QStringList lines;
  const auto at = [this](const QWidget* widget) {
    const QPoint p = widget->mapTo(window(), widget->rect().center());
    return QStringLiteral("%1,%2").arg(p.x()).arg(p.y());
  };
  // The drawing's area and the 3D view's, in the window (mitcad#1008: the
  // same rectangle).
  const auto rectAt = [this](const QWidget* widget, const QRect& box) {
    const QPoint p = widget->mapTo(window(), box.topLeft());
    return QStringLiteral("%1,%2 %3x%4").arg(p.x()).arg(p.y()).arg(box.width()).arg(box.height());
  };
  lines << QStringLiteral("Drawing area %1, view %2").arg(rectAt(this, rect()), rectAt(m_viewer, m_viewer->rect()));
  // A control of the bar, or its button on the ribbon's tab (by the
  // command's id, or a group's "DRAWING/EXPORT") with setRibbonTools: a
  // line when it is in sight.
  const auto add = [this, &lines, &at](const QString& what, const QWidget* own, const QString& onRibbon) {
    const QWidget* widget = m_ribbonPlace ? m_ribbonPlace(onRibbon) : own;
    if (widget != nullptr) {
      lines << QStringLiteral("Drawing %1 at %2").arg(what, at(widget));
    }
  };
  const QString ribbonTab = m_cutSheet ? QStringLiteral("CUT SHEET") : QStringLiteral("DRAWING");
  add(QStringLiteral("Close Drawing"), m_close, QStringLiteral("drawing.close"));
  lines << QStringLiteral("Drawing Add Sheet at %1").arg(at(m_addSheet));
  if (m_cutSheet || !m_ribbonPlace) {
    lines << QStringLiteral("Drawing Sheet at %1").arg(at(m_sheetButton));
  } else {
    add(QStringLiteral("Sheet"), m_sheetButton, QStringLiteral("drawing.edit_sheet"));
  }
  add(QStringLiteral("Export"), m_cutSheet ? m_cutExport : m_export, ribbonTab + QStringLiteral("/EXPORT"));
  if (m_cutSheet) {
    add(QStringLiteral("Add Parts"), m_addParts, QStringLiteral("drawing.add_parts"));
  }
  if (m_ribbonPlace && !m_cutSheet) {
    add(QStringLiteral("Add Revision"), m_addRevision, QStringLiteral("drawing.add_revision"));
  } else {
    lines << QStringLiteral("Drawing Add Revision at %1").arg(at(m_addRevision));
  }
  // Snap to Grid (mitcad#4137): the bar's without the ribbon.
  if (!m_cutSheet) {
    add(QStringLiteral("Snap to Grid"), m_snapGridButton, QStringLiteral("drawing.snap_grid"));
  }
  // The window's commands on the bar (addBarAction, mitcad#1582).
  for (const QToolButton* b : std::as_const(m_barActions)) {
    if (b->isVisible() && b->defaultAction() != nullptr) {
      lines << QStringLiteral("Drawing %1 at %2").arg(loggedName(b->defaultAction()), at(b));
    }
  }
  for (const DrawingToolDef& tool : drawingTools()) {
    add(QStringLiteral("tool ") + tool.name, m_toolButtons.value(tool.id), tool.id);
  }
  // The room between Finish Sketch and Cancel Sketch on the drawing's own
  // bar (mitcad#6154), as the ribbon logs its own ("Ribbon button gap").
  const QToolButton* finishSketch = m_toolButtons.value(QStringLiteral("drawing.sketch_finish"));
  const QToolButton* cancelSketch = m_toolButtons.value(QStringLiteral("drawing.sketch_cancel"));
  if (finishSketch != nullptr && cancelSketch != nullptr && finishSketch->isVisible() && cancelSketch->isVisible()) {
    lines << QStringLiteral("Drawing button gap drawing.sketch_finish drawing.sketch_cancel %1")
                 .arg(cancelSketch->geometry().left() - finishSketch->geometry().right() - 1);
  }
  if (m_ribbonPlace) {
    for (int g = 0; g < kToolGroups; ++g) {
      add(QStringLiteral("group ") + toolGroupName(g), nullptr, ribbonTab + QLatin1Char('/') + toolGroupId(g));
    }
    add(QStringLiteral("group ") + tr("Export"), nullptr, ribbonTab + QStringLiteral("/EXPORT"));
  } else {
    for (const QLabel* caption : std::as_const(m_groupCaptions)) {
      lines << QStringLiteral("Drawing group %1 at %2").arg(caption->text(), at(caption));
    }
  }
  // A tab's place is the middle of what is seen of it: a bar too narrow for
  // its tabs scrolls them, and its scroll buttons cover their ends
  // (mitcad#1841: a third tab's middle under them in a small window).
  QRect seen = m_tabs->rect();
  for (const QToolButton* scroll : m_tabs->findChildren<QToolButton*>(QString(), Qt::FindDirectChildrenOnly)) {
    if (scroll->isVisible()) {
      const QRect covered = scroll->geometry();
      if (covered.center().x() > seen.center().x()) {
        seen.setRight(std::min(seen.right(), covered.left() - 1));
      } else {
        seen.setLeft(std::max(seen.left(), covered.right() + 1));
      }
    }
  }
  // The Model tab first (mitcad#4737), then the sheets' by their sheets'
  // numbers.
  for (int i = 0; i < m_tabs->count(); ++i) {
    const QString what = m_tabs->tabData(i).toInt() == kModelTabData
                             ? QStringLiteral("Model tab")
                             : QStringLiteral("Sheet tab %1").arg(i - kFirstSheetTab + 1);
    const QRect shown = m_tabs->tabRect(i).intersected(seen);
    if (shown.isEmpty()) {
      lines << QStringLiteral("Drawing %1 out of sight").arg(what);
      continue;
    }
    const QPoint p = m_tabs->mapTo(window(), shown.center());
    lines << QStringLiteral("Drawing %1 at %2,%3").arg(what).arg(p.x()).arg(p.y());
  }
  // Where a right click shows no menu at all (mitcad#3644): the drawing's
  // name, the tab bar's scroll buttons while shown, the bar's room after its
  // last tab, and the bar's own empty space (its stretch) where it has any.
  if (m_titleLabel->isVisible() && m_titleLabel->width() > 0) {
    lines << QStringLiteral("Drawing name at %1").arg(at(m_titleLabel));
  }
  for (const QToolButton* scroll : m_tabs->findChildren<QToolButton*>(QString(), Qt::FindDirectChildrenOnly)) {
    if (scroll->isVisible()) {
      const bool left = scroll->geometry().center().x() < m_tabs->rect().center().x();
      lines << QStringLiteral("Drawing sheet tabs scroll %1 at %2")
                   .arg(left ? QStringLiteral("left") : QStringLiteral("right"), at(scroll));
    }
  }
  if (m_tabs->count() > 0) {
    const QRect last = m_tabs->tabRect(m_tabs->count() - 1);
    const QRect end(last.right() + 1, 0, m_tabs->width() - last.right() - 1, m_tabs->height());
    if (end.width() >= 8 && m_tabs->childAt(end.center()) == nullptr) {
      const QPoint p = m_tabs->mapTo(window(), end.center());
      lines << QStringLiteral("Drawing sheet tabs end at %1,%2").arg(p.x()).arg(p.y());
    }
  }
  for (int i = 0; i < m_barRow->count(); ++i) {
    QLayoutItem* item = m_barRow->itemAt(i);
    if (item->spacerItem() != nullptr && item->geometry().width() >= 8) {
      const QPoint p = m_bar->mapTo(window(), item->geometry().center());
      lines << QStringLiteral("Drawing bar empty space at %1,%2").arg(p.x()).arg(p.y());
      break;
    }
  }
  // The panel's edge toward the sheet and its width (mitcad#1692).
  if (const auto* edge = m_panel->findChild<QWidget*>(QStringLiteral("drawingPanelEdge"), Qt::FindDirectChildrenOnly)) {
    lines << QStringLiteral("Drawing panel edge at %1").arg(at(edge));
  }
  lines << QStringLiteral("Drawing panel width %1").arg(m_panel->width());
  // The page of its fields (mitcad#2498): how high it is, how much of it
  // is in sight and how far it is scrolled; and the fields and labels that
  // overlap one another ("none": each has a place of its own).
  QWidget* pageView = m_panelScroll->viewport();
  lines << QStringLiteral("Drawing panel page height %1, in sight %2, scrolled %3")
               .arg(page->height())
               .arg(pageView->height())
               .arg(m_panelScroll->verticalScrollBar()->value());
  // Its form's height against what its rows need at its width
  // (PanelForm, mitcad#4758): "short" when its rows were cut.
  {
    const QRect formRect = m_form->geometry();
    const int need = formNeed(m_form);
    lines << QStringLiteral("Drawing panel form %1 px high at its width %2, its rows need %3%4")
                 .arg(formRect.height())
                 .arg(formRect.width())
                 .arg(need)
                 .arg(formRect.height() < need ? QStringLiteral(", short") : QString());
  }
  // Its scroll bar while it has one: the wheel over it scrolls the page.
  if (const QScrollBar* bar = m_panelScroll->verticalScrollBar(); bar->isVisible()) {
    lines << QStringLiteral("Drawing panel page bar at %1").arg(at(bar));
  }
  {
    QList<QPair<QString, QRect>> placed;
    for (int i = 0; i < m_form->count(); ++i) {
      QLayoutItem* item = m_form->itemAt(i);
      if (item == nullptr || item->isEmpty() || item->geometry().isEmpty()) {
        continue;
      }
      QString name = QStringLiteral("item %1").arg(i);
      if (const QWidget* widget = item->widget()) {
        if (const auto* label = qobject_cast<const QLabel*>(widget); label != nullptr && widget->objectName().isEmpty()) {
          name = label->text().left(40);
        } else if (!widget->objectName().isEmpty()) {
          name = widget->objectName();
        }
      }
      placed.append({name, item->geometry()});
    }
    QStringList overlaps;
    for (int i = 0; i < placed.size(); ++i) {
      for (int j = i + 1; j < placed.size(); ++j) {
        if (placed.at(i).second.intersects(placed.at(j).second)) {
          overlaps << QStringLiteral("%1 and %2").arg(placed.at(i).first, placed.at(j).first);
        }
      }
    }
    lines << QStringLiteral("Drawing panel overlaps: %1")
                 .arg(overlaps.isEmpty() ? QStringLiteral("none") : overlaps.join(QStringLiteral("; ")));
  }
  // The labels, texts and drop-downs of its shown rows narrower than their
  // whole text or longest choice (mitcad#5501: no value is cut): each with
  // the width it needs and the width it has, "none" when all are whole.
  {
    QStringList cut;
    for (int row = 0; row < m_form->rowCount(); ++row) {
      if (!m_form->isRowVisible(row)) {
        continue;
      }
      const QLayoutItem* labelItem = m_form->itemAt(row, QFormLayout::LabelRole);
      const auto* rowLabel = labelItem != nullptr ? qobject_cast<const QLabel*>(labelItem->widget()) : nullptr;
      for (const QFormLayout::ItemRole role : {QFormLayout::LabelRole, QFormLayout::FieldRole}) {
        const QLayoutItem* item = m_form->itemAt(row, role);
        const QWidget* widget = item != nullptr ? item->widget() : nullptr;
        if (widget == nullptr || widget->isHidden()) {
          continue;
        }
        QString name = widget->objectName();
        if (name.isEmpty() && rowLabel != nullptr) {
          name = role == QFormLayout::LabelRole ? rowLabel->text() : QStringLiteral("%1's value").arg(rowLabel->text());
        }
        if (const auto* label = qobject_cast<const QLabel*>(widget)) {
          if (label->wordWrap()) {
            const int needs = label->heightForWidth(label->width());
            if (label->height() < needs) {
              cut << QStringLiteral("%1 (%2 px high, needs %3)").arg(name).arg(label->height()).arg(needs);
            }
          } else if (const int needs = PanelForm::lineWidth(label); label->width() < needs) {
            cut << QStringLiteral("%1 (%2 px wide, needs %3)").arg(name).arg(label->width()).arg(needs);
          }
        } else if (const auto* combo = qobject_cast<const QComboBox*>(widget)) {
          if (const int needs = PanelForm::choicesWidth(combo); combo->width() < needs) {
            cut << QStringLiteral("%1 (%2 px wide, needs %3)").arg(name).arg(combo->width()).arg(needs);
          }
        }
      }
    }
    lines << QStringLiteral("Drawing panel cut values: %1")
                 .arg(cut.isEmpty() ? QStringLiteral("none") : cut.join(QStringLiteral("; ")));
  }
  // A place in the page's part in sight (mitcad#2498: the page scrolls).
  const auto inPage = [pageView](const QWidget* widget, const QPoint& local) {
    return pageView->rect().contains(widget->mapTo(pageView, local));
  };
  // Its fields' height and how much of it is in sight (GitHub
  // mitcad/Mitcad#694: they scroll, the window keeps its size).
  lines << QStringLiteral("Drawing panel fields %1 px high, %2 px in sight%3")
               .arg(page->height())
               .arg(pageView->height())
               .arg(m_panelScroll->verticalScrollBar()->isVisible() ? QStringLiteral(", scrolled") : QString());
  for (int row = 0; row < m_form->rowCount(); ++row) {
    // A field beside its label, or one that spans the panel (a base
    // view's Shows and Update from Model, mitcad#1692).
    QLayoutItem* item = m_form->itemAt(row, QFormLayout::FieldRole);
    if (item == nullptr || item->widget() == nullptr) {
      item = m_form->itemAt(row, QFormLayout::SpanningRole);
    }
    // An accept and cancel pair's row (the title block's Done and Cancel,
    // mitcad#3027): each of its buttons, as a button of a row of its own.
    if (item != nullptr) {
      if (const auto* box = qobject_cast<const QDialogButtonBox*>(item->widget())) {
        for (const QAbstractButton* button : box->buttons()) {
          if (button->objectName().isEmpty()) {
            continue;
          }
          if (box->isHidden() || button->isHidden() || !inPage(button, button->rect().center())) {
            lines << QStringLiteral("Drawing panel %1 out of sight").arg(button->objectName());
            continue;
          }
          lines << QStringLiteral("Drawing panel %1 at %2").arg(button->objectName(), at(button));
          lines << QStringLiteral("Drawing panel %1 width %2, its text needs %3")
                       .arg(button->objectName())
                       .arg(button->width())
                       .arg(button->sizeHint().width());
        }
        continue;
      }
    }
    // A narrow form's row (addFittedRow, mitcad#5347): its control under
    // its label, logged by the control's own name as a field beside its
    // label is.
    QWidget* fitted = nullptr;
    if (item != nullptr && item->widget() != nullptr) {
      fitted = qobject_cast<QWidget*>(item->widget()->property("mitcadFittedControl").value<QObject*>());
    }
    QWidget* shown = fitted != nullptr && !fitted->objectName().isEmpty()
                               ? fitted
                               : (item != nullptr ? item->widget() : nullptr);
    if (shown != nullptr && !shown->objectName().isEmpty()) {
      const QWidget* field = shown;
      // A word-wrapped text's height against what its text needs at its
      // width, and where the row under it starts in the page, also out of
      // sight (mitcad#4968: the panel's first fill laid a table's value and
      // identity hint out one or two lines high, and the next fill moved
      // the rows under them down).
      if (const auto* text = qobject_cast<const QLabel*>(field); text != nullptr && text->wordWrap() && !text->isHidden()) {
        lines << QStringLiteral("Drawing panel %1 text height %2, needs %3 at its width %4; the row under it from %5")
                     .arg(field->objectName())
                     .arg(text->height())
                     .arg(text->heightForWidth(text->width()))
                     .arg(text->width())
                     .arg(formRowTopAfter(m_form, row));
      }
      // A folded Shows list (mitcad#2498), or a field the page is scrolled
      // away from: no place to click.
      if (field->isHidden() || (fitted != nullptr && item->widget()->isHidden()) ||
          !inPage(field, field->rect().center())) {
        lines << QStringLiteral("Drawing panel %1 out of sight").arg(field->objectName());
        // Its own named buttons too (a table's Move Up and Move Down,
        // mitcad#4758): a place logged before is not theirs any more.
        for (const QPushButton* button : field->findChildren<QPushButton*>(QString(), Qt::FindDirectChildrenOnly)) {
          if (!button->objectName().isEmpty()) {
            lines << QStringLiteral("Drawing panel %1 out of sight").arg(button->objectName());
          }
        }
        continue;
      }
      // A check box takes a click on its box and label only, not
      // across the row it stretches over: its place is its box.
      QString place = at(field);
      QString textPlace;
      if (const auto* check = qobject_cast<const QCheckBox*>(field)) {
        const QPoint box = field->mapTo(window(), QPoint(field->height() / 2, field->height() / 2));
        place = QStringLiteral("%1,%2").arg(box.x()).arg(box.y());
        // A switch carries its own label (mitcad#5885): the middle of its
        // text, which a click toggles as it does the box.
        if (!check->text().isEmpty()) {
          QStyleOptionButton option;
          option.initFrom(check);
          option.text = check->text();
          const QRect contents = check->style()->subElementRect(QStyle::SE_CheckBoxContents, &option, check);
          const int half = std::min(check->fontMetrics().horizontalAdvance(check->text()), contents.width()) / 2;
          const QPoint text = check->mapTo(window(), QPoint(contents.left() + half, contents.center().y()));
          textPlace = QStringLiteral("%1,%2").arg(text.x()).arg(text.y());
        }
      }
      lines << QStringLiteral("Drawing panel %1 at %2").arg(field->objectName(), place);
      if (!textPlace.isEmpty()) {
        lines << QStringLiteral("Drawing panel %1 text at %2").arg(field->objectName(), textPlace);
      }
      // An editable combo's text (the Grid's, mitcad#4703): in a narrow
      // panel the combo's middle can be its arrow, which opens the list
      // instead of taking what is typed.
      if (const auto* combo = qobject_cast<const QComboBox*>(field);
          combo != nullptr && combo->isEditable() && combo->lineEdit() != nullptr) {
        lines << QStringLiteral("Drawing panel %1 text at %2").arg(field->objectName(), at(combo->lineEdit()));
      }
      // A list's and a button's width, and the width the button's text
      // needs (mitcad#1692).
      if (qobject_cast<const QTreeWidget*>(field) != nullptr) {
        lines << QStringLiteral("Drawing panel %1 width %2, height %3")
                     .arg(field->objectName())
                     .arg(field->width())
                     .arg(field->height());
        // A panel list never scrolls sideways (mitcad#5543): whether its
        // horizontal scroll bar shows.
        lines << QStringLiteral("Drawing panel %1 sideways scroll bar %2")
                     .arg(field->objectName(), static_cast<const QTreeWidget*>(field)->horizontalScrollBar()->isVisible()
                                                   ? QStringLiteral("shown")
                                                   : QStringLiteral("none"));
      } else if (qobject_cast<const QPushButton*>(field) != nullptr) {
        lines << QStringLiteral("Drawing panel %1 width %2, its text needs %3")
                     .arg(field->objectName())
                     .arg(field->width())
                     .arg(field->sizeHint().width());
      }
      // A choice of icons, each of its buttons (mitcad#2350: a weld
      // symbol's basic symbols).
      for (const QToolButton* icon :
           field->findChildren<QToolButton*>(QString(), Qt::FindDirectChildrenOnly)) {
        if (!icon->objectName().isEmpty()) {
          lines << QStringLiteral("Drawing panel %1 at %2").arg(icon->objectName(), at(icon));
        }
      }
      // A group of icons: the lines they take and whether each is whole
      // within the field (mitcad#5543: the layer tools wrap only where
      // they do not fit in one line, and never past the panel's edge).
      {
        QList<int> tops;
        QStringList cut;
        int shownIcons = 0;
        for (const QToolButton* icon :
             field->findChildren<QToolButton*>(QString(), Qt::FindDirectChildrenOnly)) {
          if (icon->objectName().isEmpty() || icon->isHidden()) {
            continue;
          }
          ++shownIcons;
          if (!tops.contains(icon->y())) {
            tops << icon->y();
          }
          if (icon->x() < 0 || icon->x() + icon->width() > field->width()) {
            cut << icon->objectName();
          }
        }
        if (shownIcons >= 2) {
          lines << QStringLiteral("Drawing panel %1 icon lines %2, %3")
                       .arg(field->objectName())
                       .arg(tops.size())
                       .arg(cut.isEmpty() ? QStringLiteral("all within its width")
                                          : QStringLiteral("cut: %1").arg(cut.join(QStringLiteral(", "))));
        }
      }
      // A list's rows in sight, each by its text (a base view's Shows,
      // mitcad#1293): a click selects one, Space checks or clears it.
      if (auto* list = qobject_cast<QTreeWidget*>(shown)) {
        for (QTreeWidgetItemIterator it(list); *it != nullptr; ++it) {
          const QRect box = list->visualItemRect(*it);
          // In its name's column: the row's middle, or near that column's
          // end when the columns beside it (the Shows list's Hidden and
          // Tangent boxes, mitcad#5158) take the row's middle; a click
          // there selects the row and changes no box.
          QPoint middle = box.center();
          if (list->columnCount() > 1) {
            const int nameEnd = list->header()->sectionViewportPosition(0) + list->header()->sectionSize(0);
            middle.setX(std::min(middle.x(), nameEnd - 6));
          }
          if (box.isValid() && list->viewport()->rect().contains(middle) && inPage(list->viewport(), middle)) {
            const QPoint p = list->viewport()->mapTo(window(), middle);
            lines << QStringLiteral("Drawing panel %1 row %2 at %3,%4")
                         .arg(field->objectName(), (*it)->text(0))
                         .arg(p.x())
                         .arg(p.y());
            // A Shows row's Hidden and Tangent boxes, a click on each
            // checks or clears it, and whether its name shows whole in its
            // column (mitcad#5377): the width it needs and what is left
            // over beside it (negative: cut), where the name's column ends
            // and where the list's rows end, in window x.
            if (auto* shows = dynamic_cast<ShowsTree*>(list)) {
              for (const int column : {kShowsHiddenColumn, kShowsTangentColumn}) {
                const QPoint boxAt = list->viewport()->mapTo(window(), shows->boxRect(*it, column).center());
                lines << QStringLiteral("Drawing panel %1 row %2 %3 box at %4,%5")
                             .arg(field->objectName(), (*it)->text(0),
                                  column == kShowsHiddenColumn ? QStringLiteral("hidden") : QStringLiteral("tangent"))
                             .arg(boxAt.x())
                             .arg(boxAt.y());
              }
              const int nameEnd = list->header()->sectionViewportPosition(0) + list->header()->sectionSize(0);
              const int needs = shows->nameNeeds(*it);
              lines << QStringLiteral("Drawing panel %1 row %2 name needs %3 px, spare %4, its column ends at %5, "
                                      "the rows at %6")
                           .arg(field->objectName(), (*it)->text(0))
                           .arg(needs)
                           .arg(list->header()->sectionSize(0) - needs)
                           .arg(list->viewport()->mapTo(window(), QPoint(nameEnd, 0)).x())
                           .arg(list->viewport()->mapTo(window(), QPoint(list->viewport()->width(), 0)).x());
            }
          }
        }
      }
      // An order list with its buttons beside it (a table's Column Order
      // with Move Up and Move Down, mitcad#4758): each row in sight by its
      // text, a click selects it, and each named button in sight.
      for (const QListWidget* list : field->findChildren<QListWidget*>(QString(), Qt::FindDirectChildrenOnly)) {
        if (list->objectName().isEmpty() || list->isHidden()) {
          continue;
        }
        // Its width in sight and the width its widest row's text needs, and
        // whether it lies inside its row (a list taller than its row is cut
        // off there, and the next row takes the clicks below that edge).
        lines << QStringLiteral("Drawing panel %1 sideways scroll bar %2")
                     .arg(list->objectName(), list->horizontalScrollBar()->isVisible() ? QStringLiteral("shown")
                                                                                       : QStringLiteral("none"));
        lines << QStringLiteral("Drawing panel %1 width %2, its rows need %3, %4")
                     .arg(list->objectName())
                     .arg(list->viewport()->width())
                     .arg(list->sizeHintForColumn(0))
                     .arg(field->rect().contains(list->geometry()) ? QStringLiteral("inside its row")
                                                                   : QStringLiteral("over its row's edge"));
        lines << QStringLiteral("Drawing panel %1 height %2, from %3 in its row of %4 (its rows %5 px)")
                     .arg(list->objectName())
                     .arg(list->height())
                     .arg(list->y())
                     .arg(field->height())
                     .arg(list->count() > 0 ? list->sizeHintForRow(0) : 0);
        // A row's place only where it shows: not cut off by its row.
        const QRect shows = list->viewport()->visibleRegion().boundingRect();
        for (int i = 0; i < list->count(); ++i) {
          // The middle of the row's part in sight: a row wider than the
          // list ends out of sight.
          const QRect box = list->visualItemRect(list->item(i)).intersected(list->viewport()->rect()).intersected(shows);
          if (box.isValid() && inPage(list->viewport(), box.center())) {
            const QPoint p = list->viewport()->mapTo(window(), box.center());
            lines << QStringLiteral("Drawing panel %1 row %2 at %3,%4")
                         .arg(list->objectName(), list->item(i)->text())
                         .arg(p.x())
                         .arg(p.y());
          }
        }
      }
      for (const QPushButton* button : field->findChildren<QPushButton*>(QString(), Qt::FindDirectChildrenOnly)) {
        if (button->objectName().isEmpty()) {
          continue;
        }
        if (button->isHidden() || !inPage(button, button->rect().center())) {
          lines << QStringLiteral("Drawing panel %1 out of sight").arg(button->objectName());
          continue;
        }
        lines << QStringLiteral("Drawing panel %1 at %2").arg(button->objectName(), at(button));
      }
    }
  }
  // The drafting layer list's toggles (mitcad#4743): a click on one turns
  // it, on Current makes its layer current.
  if (auto* layerList = m_panel->findChild<DraftLayerList*>(QStringLiteral("draftLayerList"));
      layerList != nullptr && layerList->isVisible()) {
    for (const auto& [cell, point] : layerList->cellCenters()) {
      if (inPage(layerList->viewport(), point)) {
        const QPoint p = layerList->viewport()->mapTo(window(), point);
        lines << QStringLiteral("Drawing panel draftLayerList cell %1 at %2,%3").arg(cell).arg(p.x()).arg(p.y());
      }
    }
  }
  // The drafting command line's field (mitcad#4735).
  if (m_draftLine != nullptr && m_draftLine->isVisible()) {
    lines << QStringLiteral("Drawing command line at %1").arg(at(m_draftLine->field()));
    // The command history's button at its end (mitcad#5239).
    lines << QStringLiteral("Drawing command history button at %1").arg(at(m_draftLine->historyButton()));
  }
  // The drafting snap toggles under it (owner's decisions of 14.12.2026).
  if (m_snapToggles != nullptr && m_snapToggles->isVisible()) {
    for (int t = 0; t < DraftSnapToggles::kToggleCount; ++t) {
      lines << QStringLiteral("Drawing snap toggle %1 at %2").arg(DraftSnapToggles::englishName(t),
                                                                  at(m_snapToggles->button(t)));
    }
  }
  const QString text = lines.join(QLatin1Char('\n'));
  if (text == m_loggedButtons) {
    return;
  }
  m_loggedButtons = text;
  for (const QString& line : std::as_const(lines)) {
    qDebug().noquote() << line;
  }
}

// --- Cut sheets (mitcad#853) -------------------------------------------------

void DrawingWorkspace::editPart(int part, const QJsonObject& fields) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_cut_sheet_part")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("part"), part}};
  for (auto it = fields.begin(); it != fields.end(); ++it) {
    command.insert(it.key(), it.value());
  }
  afterEvent([this, command] { run(command); });
}

void DrawingWorkspace::addCopy(int part) {
  const SheetView* shown = m_sheetView->view(part);
  if (shown == nullptr) {
    return;
  }
  const QJsonObject json = shown->json;
  QJsonObject body{{QStringLiteral("body"), json.value(QStringLiteral("body"))}};
  if (json.value(QStringLiteral("occurrence")).isString()) {
    body.insert(QStringLiteral("occurrence"), json.value(QStringLiteral("occurrence")));
  }
  // Another copy of a coped end's template (mitcad#7286).
  if (json.value(QStringLiteral("coped")).isString()) {
    body.insert(QStringLiteral("coped"), json.value(QStringLiteral("coped")));
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_cut_sheet_parts")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("bodies"), QJsonArray{body}}};
  if (json.value(QStringLiteral("own_face")).toBool()) {
    command.insert(QStringLiteral("face"), json.value(QStringLiteral("face")));
  }
  afterEvent([this, command] { run(command); });
}

void DrawingWorkspace::addFrameParts(QListWidget* list, const QString& component) const {
  QJsonArray parts;
  try {
    parts = readModel()
                .queryObject({{QStringLiteral("query"), QStringLiteral("build_parts")}})
                .value(QStringLiteral("parts"))
                .toArray();
  } catch (const std::exception&) {
    return; // the bodies are listed without them
  }
  const auto add = [list](const QString& text, const QString& feature, const QString& coped) {
    QVariantMap body{{QStringLiteral("body"), feature + QStringLiteral(".b0")}};
    if (!coped.isEmpty()) {
      body.insert(QStringLiteral("coped"), coped);
    }
    auto* item = new QListWidgetItem(text, list);
    item->setData(Qt::UserRole, body);
  };
  for (const QJsonValue& value : std::as_const(parts)) {
    const QJsonObject part = value.toObject();
    const QString owner = part.value(QStringLiteral("component")).toString();
    if (!component.isEmpty() && owner != component) {
      continue;
    }
    const QString name = part.value(QStringLiteral("name")).toString();
    const QJsonObject plate = part.value(QStringLiteral("frame_plate")).toObject();
    // A component's own bodies are listed already.
    if (component.isEmpty() && !plate.isEmpty()) {
      add(QStringLiteral("%1: %2").arg(name, part.value(QStringLiteral("designation")).toString()),
          plate.value(QStringLiteral("feature")).toString(), QString());
    }
    const QJsonObject copes = part.value(QStringLiteral("copes")).toObject();
    for (const char* end : {"a", "b"}) {
      const QString letter = QString::fromLatin1(end);
      if (copes.value(letter).isObject()) {
        add(tr("%1: template of coped end %2").arg(name, letter.toUpper()), part.value(QStringLiteral("part")).toString(),
            letter);
      }
    }
  }
}

void DrawingWorkspace::addParts() {
  if (!isOpen() || !m_cutSheet) {
    return;
  }
  QJsonArray bodies;
  try {
    bodies = readModel().queryArray(QStringLiteral("bodies"));
  } catch (const std::exception& e) {
    setStatus(mitcad::modelMessage(e.what()), true);
    return;
  }
  const QString component = m_answer.value(QStringLiteral("component")).toString();
  const bool root = component.isEmpty() || component == QStringLiteral("C0");
  const QJsonArray selected = m_host.selectedModelBodies();
  QDialog dialog(this);
  dialog.setWindowTitle(tr("Add Components"));
  auto* form = new QFormLayout(&dialog);
  auto* list = new QListWidget;
  list->setObjectName(QStringLiteral("cutSheetBodies"));
  list->setSelectionMode(QAbstractItemView::ExtendedSelection);
  list->setToolTip(tr("The bodies to add as components, one or several"));
  for (const QJsonValue& value : bodies) {
    const QJsonObject body = value.toObject();
    const QString owner = body.value(QStringLiteral("component")).toString();
    const bool own = root ? owner.isEmpty() || owner == QStringLiteral("C0") : owner == component;
    const QString uid = body.value(QStringLiteral("uid")).toString();
    if (!own || uid.isEmpty()) {
      continue;
    }
    const QString name = body.value(QStringLiteral("name")).toString();
    auto* item = new QListWidgetItem(name.isEmpty() ? uid : name, list);
    item->setData(Qt::UserRole, uid);
    item->setSelected(selected.contains(QJsonValue(uid)));
  }
  const int listedBodies = list->count();
  addFrameParts(list, root ? QString() : component);
  form->addRow(tr("&Bodies"), list);
  auto* count = new QSpinBox;
  count->setObjectName(QStringLiteral("cutSheetCount"));
  count->setRange(1, 1000);
  count->setToolTip(tr("How many components of each body"));
  form->addRow(tr("&Count"), count);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  form->addRow(buttons);
  list->setFocus(Qt::OtherFocusReason);
  qDebug().noquote() << QStringLiteral("Cut sheet Add Parts dialog opened: %1 bodies").arg(listedBodies);
  for (int row = listedBodies; row < list->count(); ++row) {
    qDebug().noquote() << QStringLiteral("Cut sheet Add Parts dialog also lists: %1").arg(list->item(row)->text());
  }
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  QJsonArray chosen;
  for (int row = 0; row < list->count(); ++row) {
    if (list->item(row)->isSelected()) {
      chosen.append(QJsonValue::fromVariant(list->item(row)->data(Qt::UserRole)));
    }
  }
  if (chosen.isEmpty()) {
    setStatus(tr("Choose the bodies to add as components."), true);
    return;
  }
  run({{QStringLiteral("cmd"), QStringLiteral("add_cut_sheet_parts")},
       {QStringLiteral("drawing"), m_drawing},
       {QStringLiteral("bodies"), chosen},
       {QStringLiteral("count"), count->value()}});
}

void DrawingWorkspace::editCutSheet() {
  if (!isOpen() || !m_cutSheet) {
    return;
  }
  QList<sheetstock::Offcut> offcuts;
  try {
    offcuts = sheetstock::offcutsOf(readModel().queryArray(QStringLiteral("profiles")));
  } catch (const std::exception& e) {
    setStatus(mitcad::modelMessage(e.what()), true);
    return;
  }
  const QString unit = m_host.model().lengthUnit();
  QDialog dialog(this);
  dialog.setWindowTitle(tr("Cut Sheet"));
  auto* form = new QFormLayout(&dialog);
  LengthField* width = sheetstock::widthField(QStringLiteral("cutSheetWidth"), unit);
  LengthField* height = sheetstock::heightField(QStringLiteral("cutSheetHeight"), unit);
  QComboBox* grain = sheetstock::sheetGrainBox(QStringLiteral("cutSheetGrain"));
  QComboBox* offcut = sheetstock::offcutBox(QStringLiteral("cutSheetOffcut"), offcuts);
  // What it has now, to change only what is changed here.
  const QJsonObject storedOffcut = m_answer.value(QStringLiteral("offcut")).toObject();
  width->setLength(sheetstock::storedSize(m_answer, false));
  height->setLength(sheetstock::storedSize(m_answer, true));
  grain->setCurrentIndex(std::max(0, grain->findData(m_answer.value(QStringLiteral("grain")).toString())));
  sheetstock::chooseOffcut(offcut, offcuts, storedOffcut);
  const auto fields = [&] {
    const QJsonObject from = sheetstock::offcutOf(offcut, offcuts);
    return QJsonObject{{QStringLiteral("width"), width->length()},
                       {QStringLiteral("height"), height->length()},
                       {QStringLiteral("grain"), grain->currentData().toString()},
                       {QStringLiteral("offcut"), from.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(from)}};
  };
  const QJsonObject stored = fields();
  form->addRow(sheetstock::widthWords(), width);
  form->addRow(sheetstock::heightWords(), height);
  form->addRow(sheetstock::grainWords(), grain);
  form->addRow(sheetstock::offcutWords(), offcut);
  QLabel* wrong = sheetstock::problemLabel(QStringLiteral("cutSheetProblem"));
  form->addRow(wrong);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  form->addRow(buttons);
  const auto update = [width, height, wrong, ok] {
    const QString problem = width->problem();
    ok->setEnabled(sheetstock::showProblem(wrong, problem.isEmpty() ? height->problem() : problem));
  };
  connect(width, &LengthField::lengthChanged, &dialog, update);
  connect(height, &LengthField::lengthChanged, &dialog, update);
  qDebug().noquote() << QStringLiteral("Cut sheet material dialog opened");
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const QJsonObject chosen = fields();
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_cut_sheet")},
                      {QStringLiteral("drawing"), m_drawing}};
  const qsizetype bare = command.size();
  for (auto it = chosen.begin(); it != chosen.end(); ++it) {
    if (it.value() != stored.value(it.key())) {
      command.insert(it.key(), it.value());
    }
  }
  if (command.size() > bare) {
    run(command);
  }
}

void DrawingWorkspace::fillCutSheetPanel() {
  m_panelTitle->setText(tr("Cut Sheet"));
  const QJsonObject sheet = m_answer.value(QStringLiteral("sheets")).toArray().at(0).toObject();
  m_form->addRow(tr("Material"), panelValue(sheet.value(QStringLiteral("size")).toString()));
  m_form->addRow(tr("Scale"), panelValue(QStringLiteral("1:1")));
  const qsizetype parts = sheet.value(QStringLiteral("views")).toArray().size();
  m_form->addRow(tr("Components"), panelValue(QString::number(parts)));
  // How much of the sheet they cover (mitcad#7222).
  if (parts > 0) {
    QLabel* used = panelValue(tr("%1 %").arg(qRound(100.0 * m_answer.value(QStringLiteral("used")).toDouble())));
    used->setObjectName(QStringLiteral("cutSheetUsed"));
    m_form->addRow(tr("Used"), used);
  }
  for (const QJsonValue& warning : sheet.value(QStringLiteral("warnings")).toArray()) {
    auto* said = new QLabel(userText(warning.toString()));
    said->setWordWrap(true);
    setWarningStyleSheet(said);
    m_form->addRow(said);
  }
  auto* add = new QPushButton(tr("Add Components…"));
  add->setObjectName(QStringLiteral("cutSheetAddParts"));
  connect(add, &QPushButton::clicked, this, [this] { afterEvent([this] { addParts(); }); });
  m_form->addRow(QString(), add);
  auto* material = new QPushButton(tr("Material…"));
  material->setObjectName(QStringLiteral("cutSheetMaterial"));
  connect(material, &QPushButton::clicked, this,
          [this] { afterEvent([this] { editCutSheet(); }); });
  m_form->addRow(QString(), material);
  // Nesting, the cutting paths and the program (mitcad#2553).
  addCuttingRows();
}

void DrawingWorkspace::fillPartPanel(int id) {
  const SheetView* view = m_sheetView->view(id);
  if (view == nullptr) {
    fillCutSheetPanel();
    return;
  }
  const QJsonObject json = view->json;
  m_panelTitle->setText(tr("Component %1").arg(id));
  if (!view->error.isEmpty()) {
    auto* why = new QLabel(view->error);
    why->setWordWrap(true);
    setErrorStyleSheet(why);
    m_form->addRow(why);
  }
  m_form->addRow(tr("Body"), panelValue(view->label));
  // The planar face it lies on: the largest, or one of the body's; a coped
  // end's template (mitcad#7286) lies on none.
  const bool coped = json.value(QStringLiteral("coped")).isString();
  QList<QPair<QString, QString>> faces{{QString(), tr("Largest Planar Face")}};
  for (const QJsonValue& value : json.value(QStringLiteral("faces")).toArray()) {
    const QJsonObject face = value.toObject();
    const QString name = face.value(QStringLiteral("face")).toString();
    const double area = face.value(QStringLiteral("area")).toDouble();
    const QString unit = m_host.model().lengthUnit();
    faces.append({name, QStringLiteral("%1 (%2)").arg(
                            name, readoutArea(area, unit, QStringLiteral("%1 mm²").arg(area, 0, 'f', 0)))});
  }
  const bool own = json.value(QStringLiteral("own_face")).toBool();
  QComboBox* face = comboOf(faces, own ? json.value(QStringLiteral("face")).toString() : QString());
  face->setObjectName(QStringLiteral("cutPartFace"));
  face->setToolTip(tr("The planar face the component is seen along"));
  connect(face, &QComboBox::currentIndexChanged, this, [this, id, face] {
    const QString chosen = face->currentData().toString();
    editPart(id, {{QStringLiteral("face"), chosen.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen)}});
  });
  if (coped) {
    face->deleteLater();
    m_form->addRow(tr("Template"), panelValue(tr("The coped end unrolled at 1:1, to wrap round the tube")));
  } else {
    m_form->addRow(tr("Face"), face);
  }
  const QString shownTurn = QString::number(json.value(QStringLiteral("rotation")).toDouble(), 'g', 6);
  auto* rotation = new QLineEdit(shownTurn);
  rotation->setObjectName(QStringLiteral("cutPartRotation"));
  rotation->setToolTip(tr("How far the component is turned on the sheet, degrees counter-clockwise"));
  connect(rotation, &QLineEdit::editingFinished, this, [this, id, rotation, shownTurn] {
    const QString text = rotation->text().trimmed();
    if (text == shownTurn) {
      return;
    }
    const std::optional<double> degrees = parsePlainNumber(text);
    if (!degrees) {
      setStatus(tr("A rotation is a number of degrees, not %1.").arg(text), true);
      rotation->setText(shownTurn);
      return;
    }
    editPart(id, {{QStringLiteral("rotation"), *degrees}});
  });
  m_form->addRow(tr("Rotation (°)"), rotation);
  // Which way it may lie when the sheet is nested (mitcad#7222).
  QComboBox* grain = sheetstock::partGrainBox(QStringLiteral("cutPartGrain"));
  grain->setCurrentIndex(std::max(0, grain->findData(json.value(QStringLiteral("grain")).toString())));
  connect(grain, &QComboBox::activated, this, [this, id, grain] {
    const QString along = grain->currentData().toString();
    editPart(id, {{QStringLiteral("grain"), along.isEmpty() ? QJsonValue(QJsonValue::Null) : QJsonValue(along)}});
  });
  m_form->addRow(sheetstock::grainWords(), grain);
  auto* turns = new QWidget;
  auto* turnRow = new QHBoxLayout(turns);
  turnRow->setContentsMargins(0, 0, 0, 0);
  struct Turn {
    const char* text;
    double degrees;
    const char* name;
  };
  static const Turn kTurns[] = {{QT_TR_NOOP("Rotate 90° Left"), 90.0, "cutPartLeft"},
                                {QT_TR_NOOP("Rotate 90° Right"), -90.0, "cutPartRight"}};
  for (const Turn& quarter : kTurns) {
    auto* turn = new QPushButton(tr(quarter.text));
    turn->setObjectName(QString::fromLatin1(quarter.name));
    const double degrees = quarter.degrees;
    connect(turn, &QPushButton::clicked, this,
            [this, id, degrees] { editPart(id, {{QStringLiteral("turn"), degrees}}); });
    turnRow->addWidget(turn);
  }
  m_form->addRow(turns);
  auto* copy = new QPushButton(tr("Add Copy"));
  copy->setObjectName(QStringLiteral("cutPartAddCopy"));
  copy->setToolTip(tr("Adds another component of the same body and face"));
  connect(copy, &QPushButton::clicked, this, [this, id] { addCopy(id); });
  m_form->addRow(QString(), copy);
  // What is wrong with where it is.
  QStringList wrong;
  if (json.value(QStringLiteral("off_sheet")).toBool()) {
    wrong << tr("It leaves the sheet.");
  }
  QStringList others;
  for (const QJsonValue& other : json.value(QStringLiteral("overlaps")).toArray()) {
    others << QString::number(other.toInt());
  }
  if (!others.isEmpty()) {
    wrong << tr("It overlaps component %1.").arg(others.join(QStringLiteral(", ")));
  }
  if (!wrong.isEmpty()) {
    auto* said = new QLabel(wrong.join(QLatin1Char(' ')));
    said->setWordWrap(true);
    setWarningStyleSheet(said); // it is placed, but wrongly
    m_form->addRow(said);
  }
}

// The first row's buttons right of the sheets' tabs show their icons only
// when the row has no room for their words, so that they never cover the
// tabs in a small window (mitcad#1841: Sheet… lay over the third tab on
// Windows); their tooltips say what they are.
void DrawingWorkspace::fitBarRow() {
  if (m_barRow == nullptr || m_bar == nullptr || m_sheetButton == nullptr || m_addRevision == nullptr ||
      m_snapGridButton == nullptr) {
    return;
  }
  QList<QToolButton*> buttons;
  for (QToolButton* b : {m_sheetButton, m_addRevision, m_snapGridButton}) {
    if (!b->isHidden()) {
      buttons.append(b);
    }
  }
  buttons.append(m_barActions);
  for (QToolButton* b : std::as_const(buttons)) {
    b->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  }
  const QMargins margins = m_bar->layout()->contentsMargins();
  const int room = m_bar->width() - margins.left() - margins.right();
  if (m_barRow->minimumSize().width() > room) {
    for (QToolButton* b : std::as_const(buttons)) {
      b->setToolButtonStyle(Qt::ToolButtonIconOnly);
    }
  }
}

// --- The sheet's items from the Drawings card (mitcad#2620) ------------------

void DrawingWorkspace::selectItem(int sheet, int view, int annotation) {
  if (!isOpen() || m_cutSheet || sheet < 0 || sheet >= m_tabs->count() - kFirstSheetTab ||
      (view == 0 && annotation == 0)) {
    return;
  }
  // The title block edited is kept, as with Done; a tool's picks go.
  if (!keepTitleBlock()) {
    return;
  }
  if (m_tool != nullptr) {
    setTool(nullptr);
  }
  qDebug().noquote() << QStringLiteral("Drawing item chosen: sheet %1, view %2, annotation %3")
                            .arg(sheet + 1)
                            .arg(view)
                            .arg(annotation);
  m_pendingView = view;
  m_pendingAnnotation = annotation;
  if (sheet != m_sheet) {
    // Selected when the sheet is shown (showSheet).
    switchSheet(sheet);
    return;
  }
  selectNow(view, annotation);
}

void DrawingWorkspace::selectItems(int sheet, const QList<int>& views, const QList<int>& annotations) {
  if (!isOpen() || m_cutSheet || sheet != m_sheet) {
    return;
  }
  const auto same = [](const QList<int>& a, const QList<int>& b) {
    return QSet<int>(a.begin(), a.end()) == QSet<int>(b.begin(), b.end());
  };
  if (same(views, m_sheetView->selectedViews()) && same(annotations, m_sheetView->selectedAnnotations())) {
    return;
  }
  // As for one: the title block edited is kept, a tool's picks go.
  if (!keepTitleBlock()) {
    return;
  }
  if (m_tool != nullptr) {
    setTool(nullptr);
  }
  m_pendingView = 0;
  m_pendingAnnotation = 0;
  qDebug().noquote() << QStringLiteral("Drawing items chosen: sheet %1, %2 views, %3 annotations")
                            .arg(sheet + 1)
                            .arg(views.size())
                            .arg(annotations.size());
  m_sheetView->selectItems(views, annotations, false);
}

void DrawingWorkspace::deleteItems(const QString& drawing, const QString& name, const QList<int>& views,
                                   const QList<int>& annotations, const QList<std::pair<int, int>>& sketches) {
  if (drawing.isEmpty() || (views.isEmpty() && annotations.isEmpty() && sketches.isEmpty())) {
    return;
  }
  const auto act = [this, drawing, name, views, annotations, sketches] {
    const bool open = isOpen() && drawing == m_drawing;
    if (open && m_tool != nullptr) {
      setTool(nullptr);
    }
    const qsizetype count = views.size() + annotations.size() + sketches.size();
    if (count > 1) {
      if (runDelete(drawing, name, annotations, views, count, sketches) && open) {
        m_sheetView->clearSelection();
      }
      return;
    }
    // One alone: its own step's name, as the sheet's Delete gives it.
    if (!annotations.isEmpty()) {
      if (open) {
        deleteAnnotation(annotations.first());
      } else {
        run({{QStringLiteral("cmd"), QStringLiteral("delete_drawing_annotation")},
             {QStringLiteral("drawing"), drawing},
             {QStringLiteral("annotation"), annotations.first()}});
      }
      return;
    }
    if (!sketches.isEmpty()) {
      // Its view, which its row selects on the sheet, is let go: another
      // Delete is not for that (mitcad#8160).
      if (run({{QStringLiteral("cmd"), QStringLiteral("delete_drawing_sketch")},
               {QStringLiteral("drawing"), drawing},
               {QStringLiteral("view"), sketches.first().first},
               {QStringLiteral("sketch"), sketches.first().second}}) &&
          open) {
        m_sheetView->clearSelection();
      }
      return;
    }
    const int view = views.first();
    const SheetView* shown = open ? m_sheetView->view(view) : nullptr;
    if (shown != nullptr && !shown->callout) {
      deleteView(view);
    } else {
      run({{QStringLiteral("cmd"), QStringLiteral("delete_drawing_view")},
           {QStringLiteral("drawing"), drawing},
           {QStringLiteral("view"), view}});
    }
  };
  if (isOpen() && drawing == m_drawing) {
    if (keepTitleBlock()) {
      afterOpenSketch(QStringLiteral("Delete"), act);
    }
  } else {
    act();
  }
}

bool DrawingWorkspace::selectNow(int view, int annotation) {
  if (view != 0 && m_sheetView->view(view) != nullptr) {
    m_pendingView = 0;
    m_pendingAnnotation = 0;
    m_sheetView->selectView(view);
    return true;
  }
  if (annotation != 0 && m_sheetView->annotation(annotation) != nullptr) {
    m_pendingView = 0;
    m_pendingAnnotation = 0;
    m_sheetView->selectAnnotation(annotation);
    return true;
  }
  return false;
}

bool DrawingWorkspace::setItemHidden(const QString& drawing, int view, int annotation, bool hidden) {
  QJsonObject command{{QStringLiteral("drawing"), drawing}, {QStringLiteral("hidden"), hidden}};
  if (view != 0) {
    command.insert(QStringLiteral("cmd"), QStringLiteral("edit_drawing_view"));
    command.insert(QStringLiteral("view"), view);
  } else if (annotation != 0) {
    command.insert(QStringLiteral("cmd"), QStringLiteral("edit_drawing_annotation"));
    command.insert(QStringLiteral("annotation"), annotation);
  } else {
    return false;
  }
  return run(command);
}

void DrawingWorkspace::selectionFollowed() {
  // One selection on the sheet (mitcad#7453): an item of its own selected
  // lets the paper space's drafting entities go, after the event.
  if (m_sheetView->selectionSize() > 0 && sheetSelectionShown()) {
    afterEvent([this] {
      if (isOpen() && m_sheetView->selectionSize() > 0) {
        clearSheetSelection();
      }
    });
  }
  fillPanel();
  tellSelection();
}

void DrawingWorkspace::tellSelection() {
  m_toldViews = m_sheetView->selectedViews();
  m_toldAnnotations = m_sheetView->selectedAnnotations();
  emit selectionShown(m_toldViews, m_toldAnnotations);
}

void DrawingWorkspace::addHiddenRow(const QString& text, int view, int annotation) {
  auto* said = new QLabel(text);
  said->setObjectName(QStringLiteral("drawingItemHidden"));
  said->setWordWrap(true);
  m_form->addRow(said);
  auto* show = new QPushButton(tr("Show on Sheet"));
  show->setObjectName(QStringLiteral("drawingItemShow"));
  show->setToolTip(tr("Draws it on the sheet again, as it was"));
  show->setAutoDefault(false);
  const QString drawing = m_drawing;
  connect(show, &QPushButton::clicked, this, [this, drawing, view, annotation] {
    // After the click: the model's change rebuilds the panel.
    afterEvent([this, drawing, view, annotation] { setItemHidden(drawing, view, annotation, false); });
  });
  m_form->addRow(QString(), show);
}

} // namespace mitcad::drawings
