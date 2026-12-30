// SPDX-License-Identifier: MIT
#include "ResultRows.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QAccessible>
#include <QAccessibleWidget>
#include <QAction>
#include <QApplication>
#include <QClipboard>
#include <QColor>
#include <QContextMenuEvent>
#include <QEvent>
#include <QFocusEvent>
#include <QFont>
#include <QFontMetrics>
#include <QFontMetricsF>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QLabel>
#include <QMenu>
#include <QMargins>
#include <QMouseEvent>
#include <QPaintEvent>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPointer>
#include <QPushButton>
#include <QRect>
#include <QRectF>
#include <QResizeEvent>
#include <QScrollArea>
#include <QSizePolicy>
#include <QStyle>
#include <QStyleOptionToolButton>
#include <QStylePainter>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "AlignedValues.hpp"
#include "../mcp/LogNames.hpp"
#include "Dialogs.hpp"
#include "GlassCard.hpp"
#include "KeyNames.hpp"
#include "LengthUnits.hpp"
#include "Theme.hpp"
#include "UiSizes.hpp"

namespace mitcad {

namespace {

// A row's value: the label as text (its accessible text, its size hint and
// the logged places are the whole value's), painted on the card's decimal
// axis while its row is on one line (mitcad#4540, AlignedValues): a number
// split at its separator in tabular digits, other text from the block's
// left edge as the label paints it.
class ResultValueLabel : public QLabel {
public:
  explicit ResultValueLabel(const QString& text) : QLabel(text) {}

  // The card's block to paint on; none: painted as a plain label (the value
  // under its name).
  void setBlock(const std::optional<AlignedBlock>& block) {
    const bool same = block.has_value() == m_block.has_value() &&
                      (!block || (block->axis == m_block->axis && block->unitStart == m_block->unitStart &&
                                  block->width == m_block->width));
    if (!same) {
      m_block = block;
      update();
    }
  }

protected:
  void paintEvent(QPaintEvent* event) override {
    if (!m_block || !splitAlignedValue(text())) {
      QLabel::paintEvent(event);
      return;
    }
    QPainter painter(this);
    painter.setPen(QPen(palette().brush(foregroundRole()), 1.0));
    drawAlignedValue(&painter, QRectF(contentsRect()), text(), font(), *m_block);
  }

private:
  std::optional<AlignedBlock> m_block;
};

// `text`'s width on one line in `label`, its margins counted, as the label
// lays it out.
int textWidth(const QLabel* label, const QString& text) {
  const QFontMetrics metrics(label->font());
  const QMargins margins = label->contentsMargins();
  const QRect bounds = metrics.boundingRect(QRect(0, 0, QWIDGETSIZE_MAX, QWIDGETSIZE_MAX),
                                            Qt::AlignLeft | Qt::TextSingleLine, text);
  return bounds.width() + margins.left() + margins.right() + 2 * label->margin();
}

// A name's width on one line.
int oneLineWidth(const QLabel* label) { return textWidth(label, label->text()); }

// The narrowest a name wraps to at its spaces: its widest word.
int widestWord(const QLabel* label) {
  int widest = 0;
  for (const QString& word : label->text().split(QLatin1Char(' '), Qt::SkipEmptyParts)) {
    widest = std::max(widest, textWidth(label, word));
  }
  return widest;
}

// The columns every row of a card shares (mitcad#4540): one name column for
// the pair's values and every group (a group's indent counted, so that its
// names end where the pair's do), and one block of values on a decimal
// axis, measured over every row, a folded group's too (its axis does not
// move as it folds), each value in its own font (the main value's larger
// type). The name column is as wide as the longest name where the values
// fit beside it; where they do not, narrower, a longer name wrapped at its
// spaces inside it (a pick's "Total boundary length" in the Floating
// panel's default width), down to the widest word of any name. Read from
// the labels as they are now; measured again after invalidate() (a label's
// font or text changed).
class ResultColumns {
public:
  explicit ResultColumns(const QWidget* card) : m_card(card) {}
  void add(const QLabel* name, const QLabel* value, int indent) {
    m_rows.push_back({name, value, indent});
    m_valid = false;
  }
  void invalidate() const { m_valid = false; }
  // Where the names end on one line each, from the card's rows' left edge.
  int wantedColumn() const {
    measure();
    return m_wanted;
  }
  // Where the names end in a card `width` wide, `gap` between the names and
  // the values: the names on one line each where the values fit beside
  // them, else as far as the values leave room for, never narrower than a
  // name's widest word.
  int nameColumn(int width, int gap) const {
    measure();
    return std::min(m_wanted, std::max(m_least, width - gap - m_valueWidth));
  }
  // The values' block, from its left edge.
  const AlignedBlock& block() const {
    measure();
    return m_block;
  }
  // The room the values take beside the names: the block, or a value's
  // own text where that is wider.
  int valueWidth() const {
    measure();
    return m_valueWidth;
  }
  // Every row's value beside its name in a card `width` wide, `gap` between
  // the names and the values, a long name wrapped where it must.
  bool fits(int width, int gap) const {
    measure();
    return m_least + gap + m_valueWidth <= width;
  }

private:
  struct Entry {
    QPointer<const QLabel> name;
    QPointer<const QLabel> value;
    int indent = 0;
  };
  void measure() const {
    if (m_valid) {
      return;
    }
    m_wanted = 0;
    m_least = 0;
    int text = 0;
    std::vector<AlignedWidths> values;
    for (const Entry& entry : m_rows) {
      if (entry.name) {
        m_wanted = std::max(m_wanted, entry.indent + oneLineWidth(entry.name));
        m_least = std::max(m_least, entry.indent + widestWord(entry.name));
      }
      if (entry.value) {
        values.push_back(measureAlignedValue(entry.value->text(), entry.value->font()));
        text = std::max(text, entry.value->sizeHint().width());
      }
    }
    // The units' gap: a space of the card's own type.
    const double gap = m_card ? QFontMetricsF(m_card->font()).horizontalAdvance(QLatin1Char(' ')) : 4.0;
    m_block = layoutAlignedBlock(values, gap);
    m_valueWidth = std::max(text, static_cast<int>(std::ceil(m_block.width)));
    m_valid = true;
  }

  QPointer<const QWidget> m_card;
  std::vector<Entry> m_rows;
  mutable bool m_valid = false;
  mutable int m_wanted = 0; // the names on one line each
  mutable int m_least = 0;  // the names wrapped at their widest words
  mutable AlignedBlock m_block;
  mutable int m_valueWidth = 0;
};

} // namespace

// A row of a name and its value. While the whole card fits (ResultColumns),
// its name in the card's one name column and its value beside it on the
// card's decimal axis (mitcad#4540), a name longer than the column there is
// wrapped at its spaces inside it, its value beside its first line; where
// the card is too narrow even for that, every row of the card has its
// value on a line of its own under its name, indented, so that neither is
// cut, never some rows one way and some the other. Its size hints say the height it needs at its width, the value's
// line under the name included (mitcad#2956, GitHub mitcad/Mitcad#960): a
// container that lays out by the hints rather than by heightForWidth gave a
// value under its name one line, and the next row covered it at Windows'
// text size 175 %.
class ValueLine : public QWidget {
public:
  // `indent`: how far right of the card's rows its line starts (a group's
  // rows under their header's arrow).
  ValueLine(QLabel* name, ResultValueLabel* value, int indent, QWidget* parent)
      : QWidget(parent), m_name(name), m_value(value), m_indent(indent) {
    name->setParent(this);
    // A long name wraps inside the card's name column (ResultColumns).
    name->setWordWrap(true);
    value->setParent(this);
    QSizePolicy policy(QSizePolicy::Preferred, QSizePolicy::Preferred);
    policy.setHeightForWidth(true);
    setSizePolicy(policy);
  }
  void setColumns(std::shared_ptr<const ResultColumns> columns) {
    m_columns = std::move(columns);
    m_height = heightForWidth(this->width());
    updateGeometry();
    place();
  }
  // The value under its name now.
  bool stacked() const { return !fits(width()); }
  // Its name wrapped in the card's name column, its value beside it.
  bool wrapped() const { return fits(width()) && nameWidth(width()) < oneLineWidth(m_name); }
  // Its name whole: each word on a line in its width, the lines its height.
  bool nameWhole() const {
    return m_name->width() >= widestWord(m_name) && m_name->height() >= nameHeight(m_name->width());
  }
  // Where its value's block starts in the card's decimal column, from its
  // value label's left edge; none while stacked.
  std::optional<AlignedBlock> block() const {
    if (!m_columns || stacked()) {
      return std::nullopt;
    }
    return m_columns->block();
  }
  // `hovered` called with true as the pointer comes over the row (its name,
  // its value or the gap between them) and with false as it leaves the row
  // or the row hides (mitcad#1979). Read from the moves themselves too, so
  // that posted moves (the UI tests' driver) count as the pointer's do.
  void watchHover(std::function<void(bool)> hovered) {
    m_hovered = std::move(hovered);
    for (QWidget* watched : {static_cast<QWidget*>(this), static_cast<QWidget*>(m_name),
                             static_cast<QWidget*>(m_value)}) {
      watched->setMouseTracking(true);
      watched->installEventFilter(this);
    }
  }
  // `clicked` called when the row (its name, its value or the gap between
  // them) is clicked with the left button (mitcad#2638), the pointing hand
  // over it.
  void watchClick(std::function<void(Qt::KeyboardModifiers)> clicked) {
    m_clicked = std::move(clicked);
    for (QWidget* watched : {static_cast<QWidget*>(this), static_cast<QWidget*>(m_name),
                             static_cast<QWidget*>(m_value)}) {
      watched->setCursor(Qt::PointingHandCursor);
      watched->installEventFilter(this); // once: Qt moves a repeated one to the front
    }
  }
  // In an answer with row commands (mitcad#7579): Tab reaches the row, a
  // click does not, and a screen reader has it as a list item that `press`
  // chooses.
  void setKeyboard(std::function<void()> press) {
    m_press = std::move(press);
    setFocusPolicy(Qt::TabFocus);
  }
  bool keyboard() const { return static_cast<bool>(m_press); }
  void press() {
    if (const std::function<void()> call = m_press) { // the row may go with it
      call();
    }
  }
  bool chosen() const { return m_chosen; }
  void setChosen(bool chosen) {
    if (chosen == m_chosen) {
      return;
    }
    m_chosen = chosen;
    if (keyboard() && QAccessible::isActive()) {
      QAccessible::State changed;
      changed.selected = true;
      QAccessibleStateChangeEvent event(this, changed);
      QAccessible::updateAccessibility(&event);
    }
  }
  // As high as it is laid out at its width now: one line, or two with the
  // value under its name.
  QSize sizeHint() const override { return {wantedNameWidth() + kGap + valueWidth(), shownHeight()}; }
  QSize minimumSizeHint() const override {
    return {std::max(widestWord(m_name), kIndent + m_value->sizeHint().width()), shownHeight()};
  }
  bool hasHeightForWidth() const override { return true; }
  int heightForWidth(int width) const override { return fits(width) ? lineHeight(width) : stackedHeight(width); }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QWidget::resizeEvent(event);
    // The value goes under its name or back beside it, or the name wraps
    // or unwraps: the height the hints say changes with it.
    const int high = heightForWidth(width());
    if (high != m_height) {
      m_height = high;
      updateGeometry();
    }
    place();
  }
  bool event(QEvent* event) override {
    // A label's size changed (its font, its text): a widget without a
    // layout of its own is sent this; the card's columns, its hints and
    // places again.
    if (event->type() == QEvent::LayoutRequest) {
      if (m_columns) {
        m_columns->invalidate();
      }
      m_height = heightForWidth(width());
      updateGeometry();
      place();
    }
    return QWidget::event(event);
  }
  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::Enter:
    case QEvent::MouseMove:
      setHovered(true);
      break;
    case QEvent::Leave:
    case QEvent::Hide:
      // A move from its name to its value leaves only the name.
      if (watched == this) {
        setHovered(false);
      }
      break;
    case QEvent::MouseButtonRelease:
      if (m_clicked && static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton) {
        m_clicked(static_cast<QMouseEvent*>(event)->modifiers());
        return true;
      }
      break;
    default:
      break;
    }
    return QWidget::eventFilter(watched, event);
  }

private:
  static constexpr int kGap = 12;
  static constexpr int kIndent = 12;

  // Its name's place beside its value at `width`: the card's name column
  // there from its own left edge; its own name's width on one line before
  // it has the card's columns.
  int nameWidth(int width) const {
    return m_columns ? m_columns->nameColumn(width + m_indent, kGap) - m_indent : oneLineWidth(m_name);
  }
  // As wide as it wants to be: its name on one line in the card's column.
  int wantedNameWidth() const {
    return m_columns ? std::max(oneLineWidth(m_name), m_columns->wantedColumn() - m_indent) : oneLineWidth(m_name);
  }
  int valueWidth() const { return m_columns ? m_columns->valueWidth() : m_value->sizeHint().width(); }
  bool fits(int width) const {
    if (m_columns) {
      return m_columns->fits(width + m_indent, kGap);
    }
    return nameWidth(width) + kGap + valueWidth() <= width;
  }
  // Its name's height `width` wide, wrapped at its spaces where it must.
  int nameHeight(int width) const { return m_name->heightForWidth(std::max(1, width)); }
  int oneLineHeight() const { return nameHeight(QWIDGETSIZE_MAX); }
  int lineHeight(int width) const {
    return std::max(nameHeight(nameWidth(width)), std::max(oneLineHeight(), m_value->sizeHint().height()));
  }
  int stackedHeight(int width) const { return nameHeight(width) + m_value->sizeHint().height(); }
  int shownHeight() const { return heightForWidth(width()); }
  void place() {
    const int w = width();
    if (fits(w)) {
      const int h = lineHeight(w);
      const int name = nameWidth(w);
      m_name->setGeometry(0, 0, name, h);
      // Beside the name's first line where the name wraps.
      const int valueHeight = std::min(h, std::max(oneLineHeight(), m_value->sizeHint().height()));
      m_value->setGeometry(name + kGap, 0, std::max(0, w - name - kGap), valueHeight);
      m_value->setBlock(block());
    } else {
      const int high = nameHeight(w);
      m_name->setGeometry(0, 0, w, high);
      m_value->setGeometry(kIndent, high, std::max(0, w - kIndent), m_value->sizeHint().height());
      m_value->setBlock(std::nullopt);
    }
  }

  void setHovered(bool on) {
    if (on != m_on && m_hovered) {
      m_on = on;
      m_hovered(on);
    }
  }

  QLabel* m_name;
  ResultValueLabel* m_value;
  int m_indent = 0;
  std::shared_ptr<const ResultColumns> m_columns; // shared by the card's rows
  int m_height = 0; // its height at the width it has: one line, a wrapped name, or the value under its name
  std::function<void(bool)> m_hovered;
  std::function<void(Qt::KeyboardModifiers)> m_clicked;
  std::function<void()> m_press; // setKeyboard's
  bool m_on = false;
  bool m_chosen = false;
};

namespace {

// A row that the keyboard reaches (ValueLine::setKeyboard), as a screen
// reader has it: one list item with the whole row's name, its labels no items
// of their own.
class RowInterface : public QAccessibleWidget {
public:
  explicit RowInterface(ValueLine* line) : QAccessibleWidget(line, QAccessible::ListItem), m_line(line) {}

  int childCount() const override { return 0; }
  QAccessibleInterface* child(int /*index*/) const override { return nullptr; }
  QAccessible::State state() const override {
    QAccessible::State now = QAccessibleWidget::state();
    now.selectable = true;
    now.selected = m_line->chosen();
    return now;
  }
  QStringList actionNames() const override {
    return QStringList{QAccessibleActionInterface::pressAction()} + QAccessibleWidget::actionNames();
  }
  void doAction(const QString& name) override {
    if (name == QAccessibleActionInterface::pressAction()) {
      m_line->press();
    } else {
      QAccessibleWidget::doAction(name);
    }
  }

private:
  ValueLine* m_line;
};

// (A ValueLine has no meta object of its own: Qt asks for it as a QWidget.)
QAccessibleInterface* rowFactory(const QString& className, QObject* object) {
  auto* line = className == QLatin1String("QWidget") ? dynamic_cast<ValueLine*>(object) : nullptr;
  return line != nullptr && line->keyboard() ? new RowInterface(line) : nullptr;
}

void installRowFactory() {
  static bool installed = false;
  if (!installed) {
    installed = true;
    QAccessible::installFactory(&rowFactory);
  }
}

// The keys a row or a header takes in an answer with row commands: not the
// window's shortcuts (the view's arrow keys), and never Enter and Esc.
bool rowKey(const QKeyEvent& key, bool header) {
  const Qt::KeyboardModifiers held = key.modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier);
  switch (key.key()) {
  case Qt::Key_Up:
  case Qt::Key_Down:
  case Qt::Key_Home:
  case Qt::Key_End:
    return held == Qt::NoModifier;
  case Qt::Key_Space:
    return held == Qt::NoModifier || (!header && (held == Qt::ShiftModifier || held == Qt::ControlModifier));
  case Qt::Key_Menu:
    return !header;
  case Qt::Key_F10:
    return !header && held == Qt::ShiftModifier;
  default:
    return false;
  }
}

// Calls `hovered` with true as the pointer comes over a group's header and
// with false as it leaves it or the header hides (mitcad#3702), read from
// the moves themselves too, as ValueLine::watchHover reads them, so that
// posted moves (the UI tests' driver) count as the pointer's do. Owned by
// the header.
class HeaderHover : public QObject {
public:
  HeaderHover(QWidget* header, std::function<void(bool)> hovered) : QObject(header), m_hovered(std::move(hovered)) {
    header->setMouseTracking(true);
    header->installEventFilter(this);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::Enter:
      set(true);
      break;
    case QEvent::MouseMove: {
      const auto* widget = static_cast<const QWidget*>(watched);
      set(widget->rect().contains(static_cast<QMouseEvent*>(event)->position().toPoint()));
      break;
    }
    case QEvent::Leave:
    case QEvent::Hide:
      set(false);
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  void set(bool on) {
    if (on != m_on) {
      m_on = on;
      m_hovered(on);
    }
  }

  std::function<void(bool)> m_hovered;
  bool m_on = false;
};

QString at(const QWidget* widget) {
  const QPoint point = GlassCard::mapToHost(widget, widget->rect().center());
  return QStringLiteral("%1,%2").arg(point.x()).arg(point.y());
}

// A box of the answer as wide as its column gives it, with no minimum width
// of its own there (mitcad#2956): a column narrower than a child's minimum
// width (the panel squeezes rather than growing past its page, mitcad#198)
// gives a child with a height for width the height for that wider minimum,
// where more values fit beside their names, and the rows laid out at the
// real width were cut in height, the stretch under the panel's rows taking
// the rest (at Windows' text size 175 %, GitHub mitcad/Mitcad#960).
void followColumnWidth(QWidget* box) {
  box->setSizePolicy(QSizePolicy::Ignored, box->sizePolicy().verticalPolicy());
}

// A label of one line: never wrapped, its text whole (a row's width is
// checked and logged, not cut by eliding).
template <class Label = QLabel> Label* lineLabel(const QString& text) {
  auto* label = new Label(text);
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(false);
  label->setAlignment(Qt::AlignLeft | Qt::AlignVCenter);
  label->setContextMenuPolicy(Qt::CustomContextMenu);
  return label;
}

// The title that sorts the rows. The card draws the ring of its keyboard
// focus, as the groups' headers have it (ResultRows::paintFocus): the
// style's own focus frame is left out (mitcad#7584).
class SortTitle : public QToolButton {
public:
  using QToolButton::QToolButton;

protected:
  void paintEvent(QPaintEvent* /*event*/) override {
    QStylePainter painter(this);
    QStyleOptionToolButton option;
    initStyleOption(&option);
    option.state &= ~QStyle::State_HasFocus;
    painter.drawComplexControl(QStyle::CC_ToolButton, option);
  }
};

// A group's rows indented under its header's arrow.
constexpr int kGroupIndent = 18;

// Whether the card is drawn on a dark surface (mitcad#4674): the palette
// of the first of it and its ancestors whose window is opaque, else the
// application's. Not a translucent window's: the Floating box's sheet
// tinted the card's window a translucent mid gray, which read as light on
// a dark panel, and the highlighted row took the light theme's HoverFill
// under the dark theme's light text.
bool drawnDark(const QWidget* card) {
  for (const QWidget* up = card; up != nullptr; up = up->parentWidget()) {
    const QPalette& palette = up->palette();
    if (palette.color(QPalette::Window).alpha() == 255) {
      return isDarkPalette(palette);
    }
  }
  return isDarkTheme();
}

} // namespace

ResultRows::ResultRows(const QString& command, QWidget* parent) : QFrame(parent), m_command(command) {
  setObjectName(QStringLiteral("commandResultRows"));
  followColumnWidth(this);
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(8, 6, 8, 6);
  layout->setSpacing(0);
  setVisible(false);
}

void ResultRows::setFloatingStyle(bool floating) {
  // The Floating box is painted (paintEvent), not a style sheet
  // (mitcad#4674): a sheet set here gave every widget under it a fixed copy
  // of its palette when it was polished, so that a row's colors no longer
  // reached its labels, a theme change no longer reached the rows, and the
  // sheet's translucent mid gray read as a light window.
  m_floating = floating;
  setFrameShape(floating ? QFrame::NoFrame : QFrame::StyledPanel);
  update();
}

void ResultRows::paintEvent(QPaintEvent* event) {
  if (!m_floating) {
    QFrame::paintEvent(event);
  } else {
    // A rounded, lightly tinted box of the controls' radius, no border.
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(Qt::NoPen);
    painter.setBrush(QColor(128, 128, 128, 18));
    painter.drawRoundedRect(QRectF(rect()), kControlRadius, kControlRadius);
  }
  paintFocus();
}

void ResultRows::set(const Inspection& result) {
  const bool shown = m_content != nullptr;
  // The keyboard stays in the rows (mitcad#7579): with this box while they
  // are made again, or Qt gives it to the panel's next field.
  const KeyboardPlace keyboard = keyboardPlace();
  if (keyboard.at != KeyboardPlace::At::None) {
    setFocus(Qt::OtherFocusReason);
  }
  if (m_content != nullptr) {
    // Later: a row's menu may be open (its own event loop) as the answer
    // changes.
    m_content->hide();
    layout()->removeWidget(m_content);
    m_content->deleteLater();
    m_content = nullptr;
  }
  m_rows.clear();
  m_headers.clear();
  m_bodies.clear();
  m_nameTitle = nullptr;
  m_sortTitle = nullptr;
  m_highlighted.clear(); // with the rows it was on
  m_commandButtons.clear();
  m_actionButtons.clear();
  m_chosen.clear();
  m_answer = result;
  if (result.values.empty() && result.groups.empty()) {
    m_answer = Inspection();
    setVisible(false);
    // The rows gone, for the UI tests (mitcad#5069: Measure's picks cleared
    // by a click on empty space).
    if (shown) {
      qDebug().noquote() << QStringLiteral("Panel %1 result none").arg(m_command);
    }
    return;
  }
  m_content = new QWidget(this);
  followColumnWidth(m_content);
  auto* column = new QVBoxLayout(m_content);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(4);
  // The rows in the order shown: a sortable answer's reversed while its
  // header says smallest first (mitcad#5423).
  Inspection ordered = result;
  if (result.sortable && m_reversed) {
    std::reverse(ordered.values.begin(), ordered.values.end());
  }
  // What the rows alone would not say (mitcad#7242).
  if (!result.summary.isEmpty()) {
    auto* summary = new QLabel(result.summary, m_content);
    summary->setObjectName(QStringLiteral("commandResultSummary"));
    summary->setTextFormat(Qt::PlainText);
    summary->setWordWrap(true);
    followColumnWidth(summary);
    column->addWidget(summary);
    qDebug().noquote() << QStringLiteral("Panel %1 result summary: %2").arg(m_command, result.summary);
  }
  // The column titles above the rows (mitcad#5423: Interference's Pair and
  // Volume), the second one sorting the rows where they sort.
  if (result.columns.size() == 2 && !result.values.empty()) {
    auto* header = new QWidget(m_content);
    followColumnWidth(header);
    auto* line = new QHBoxLayout(header);
    line->setContentsMargins(0, 0, 0, 0);
    line->setSpacing(8);
    m_nameTitle = lineLabel(result.columns.at(0));
    QFont bold = m_nameTitle->font();
    bold.setBold(true);
    m_nameTitle->setFont(bold);
    line->addWidget(m_nameTitle, 1);
    if (result.sortable) {
      m_sortTitle = new SortTitle(header);
      m_sortTitle->setObjectName(QStringLiteral("commandResultSort"));
      m_sortTitle->setText(result.columns.at(1));
      m_sortTitle->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
      m_sortTitle->setArrowType(m_reversed ? Qt::UpArrow : Qt::DownArrow);
      m_sortTitle->setAutoRaise(true);
      // A stop of Tab before the list (mitcad#7584).
      m_sortTitle->setFocusPolicy(takesKeyboard() ? Qt::TabFocus : Qt::NoFocus);
      if (takesKeyboard()) {
        m_sortTitle->installEventFilter(this);
      }
      // The order for a screen reader, which reads the title as its name.
      m_sortTitle->setAccessibleDescription(m_reversed ? tr("Smallest first") : tr("Largest first"));
      m_sortTitle->setFont(bold);
      m_sortTitle->setToolTip(m_reversed ? tr("Smallest first; click for the largest first")
                                         : tr("Largest first; click for the smallest first"));
      m_sortTitle->setProperty(kResultPlaceProperty,
                               QStringLiteral("Panel %1 result header %2").arg(m_command, result.columns.at(1)));
      QObject::connect(m_sortTitle, &QToolButton::clicked, this, [this] {
        // Laid out again in the other order, the highlighted row kept; the
        // button goes with the rows it heads (deleted later, after this).
        m_reversed = !m_reversed;
        qDebug().noquote() << QStringLiteral("Panel %1 result sorted: %2")
                                  .arg(m_command, m_reversed ? QStringLiteral("smallest first")
                                                             : QStringLiteral("largest first"));
        const QString kept = m_highlighted;
        const QStringList chosen = m_chosen;
        const Inspection answer = m_answer;
        set(answer);
        setChosen(chosen);
        if (!kept.isEmpty()) {
          setHighlighted(kept);
        }
      });
      line->addWidget(m_sortTitle, 0, Qt::AlignRight);
    } else {
      QLabel* title = lineLabel(result.columns.at(1));
      title->setFont(bold);
      line->addWidget(title, 0, Qt::AlignRight);
    }
    column->addWidget(header);
  }
  // The pair's values.
  if (!ordered.values.empty()) {
    auto* pair = new QWidget(m_content);
    followColumnWidth(pair);
    auto* rows = new QVBoxLayout(pair);
    rows->setContentsMargins(0, 0, 0, 0);
    rows->setSpacing(2);
    addRows(rows, ordered.values, -1);
    column->addWidget(pair);
  }
  // A group for each pick, under a header that folds it.
  for (std::size_t g = 0; g < result.groups.size(); ++g) {
    const Inspection::Group& group = result.groups[g];
    const int index = static_cast<int>(g);
    if (m_folded.size() <= g) {
      m_folded.resize(g + 1, false);
    }
    m_folded[g] = m_foldedBy.value(foldKey(group, index), group.folded);
    auto* header = new QToolButton(m_content);
    header->setObjectName(QStringLiteral("commandResultGroup%1").arg(index + 1));
    header->setText(group.title);
    header->setCheckable(true);
    header->setFocusPolicy(takesKeyboard() ? Qt::TabFocus : Qt::NoFocus);
    if (takesKeyboard()) {
      header->installEventFilter(this);
    }
    header->setProperty(kResultPlaceProperty, QStringLiteral("Panel %1 result group %2").arg(m_command).arg(index + 1));
    // A flat section heading with its folding arrow, no box while unfolded
    // (mitcad#5665).
    setSectionHeadingStyle(header);
    column->addWidget(header, 0, Qt::AlignLeft);
    // A group with places paints them while the pointer is over its header
    // (mitcad#3702: a chain's curves), keyed "group <n>".
    if (!group.places.isEmpty() && m_rowHovered) {
      const QString hoveredKey = QStringLiteral("group %1").arg(index + 1);
      new HeaderHover(header, [this, hoveredKey](bool on) {
        if (m_rowHovered) {
          m_rowHovered(hoveredKey, on);
        }
      });
    }
    auto* body = new QWidget(m_content);
    followColumnWidth(body);
    auto* rows = new QVBoxLayout(body);
    // Indented under its header's arrow.
    rows->setContentsMargins(kGroupIndent, 0, 0, 0);
    rows->setSpacing(2);
    addRows(rows, group.values, index);
    // The commands of its rows, folded with them (mitcad#7242).
    auto* buttons = new QHBoxLayout;
    buttons->setContentsMargins(0, 4, 0, 0);
    buttons->setSpacing(6);
    if (addCommandButtons(buttons, index) > 0) {
      buttons->addStretch(1);
      rows->addLayout(buttons);
    } else {
      delete buttons;
    }
    column->addWidget(body);
    m_headers.push_back(header);
    m_bodies.push_back(body);
    const QString remembered = foldKey(group, index);
    QObject::connect(header, &QToolButton::clicked, this, [this, index, remembered](bool open) {
      m_foldedBy.insert(remembered, !open);
      fold(index, !open);
      qDebug().noquote() << QStringLiteral("Panel %1 result group %2 %3")
                                .arg(m_command)
                                .arg(index + 1)
                                .arg(open ? QStringLiteral("unfolded") : QStringLiteral("folded"));
    });
    fold(index, m_folded[g]);
  }
  // Buttons under the rows (mitcad#5423: Interference's Isolate), never the
  // panel's default: Enter stays OK's.
  const bool listCommands = std::any_of(result.rowCommands.cbegin(), result.rowCommands.cend(),
                                        [](const Inspection::RowCommand& command) { return command.group < 0; });
  if (!result.actions.empty() || listCommands) {
    auto* buttons = new QWidget(m_content);
    followColumnWidth(buttons);
    auto* line = new QHBoxLayout(buttons);
    line->setContentsMargins(0, 4, 0, 0);
    line->setSpacing(6);
    for (std::size_t i = 0; i < result.actions.size(); ++i) {
      const Inspection::Action& action = result.actions[i];
      auto* button = new QPushButton(action.label, buttons);
      button->setObjectName(QStringLiteral("commandResultAction%1").arg(i + 1));
      button->setToolTip(action.tooltip);
      button->setAutoDefault(false);
      button->setDefault(false);
      const int index = static_cast<int>(i);
      const QString label = action.label;
      QObject::connect(button, &QPushButton::clicked, this, [this, index, label] {
        qDebug().noquote() << QStringLiteral("Panel %1 result action %2 clicked").arg(m_command, label);
        if (m_actionClicked) {
          m_actionClicked(index);
        }
      });
      line->addWidget(button);
      if (takesKeyboard()) {
        button->installEventFilter(this); // its Tab
      }
      m_actionButtons.push_back(button);
    }
    addCommandButtons(line, -1);
    line->addStretch(1);
    column->addWidget(buttons);
  }
  // One name column and one decimal axis for every row of the card, the
  // pair's and each group's, folded ones included (mitcad#4540).
  auto columns = std::make_shared<ResultColumns>(this);
  for (const Row& row : m_rows) {
    columns->add(row.name, row.text, row.group < 0 ? 0 : kGroupIndent);
  }
  for (const Row& row : m_rows) {
    row.line->setColumns(columns);
  }
  static_cast<QVBoxLayout*>(layout())->addWidget(m_content);
  updateCommandButtons();
  setVisible(true);
  if (takesKeyboard()) {
    // Made under this box while it was shown, it is hidden until the layout's
    // queued show, and its rows and buttons no stops until then
    // (mitcad#7579).
    m_content->show();
  }
  logRows(m_command, ordered);
  restoreKeyboard(keyboard);
}

QString ResultRows::foldKey(const Inspection::Group& group, int index) {
  return group.key.isEmpty() ? QString::number(index) : group.key;
}

int ResultRows::addCommandButtons(QHBoxLayout* line, int group) {
  int added = 0;
  for (const Inspection::RowCommand& command : m_answer.rowCommands) {
    if (command.group != group) {
      continue;
    }
    // Never the panel's default: Enter stays OK's.
    auto* button = new QPushButton(command.label);
    button->setObjectName(QStringLiteral("commandResult_") + command.id);
    button->setAutoDefault(false);
    button->setDefault(false);
    button->setProperty(kResultPlaceProperty,
                        QStringLiteral("Panel %1 result button %2").arg(m_command, command.label));
    QObject::connect(button, &QPushButton::clicked, this, [this, command] { runCommand(command, targetsOf(command)); });
    line->addWidget(button);
    button->installEventFilter(this); // its Tab
    m_commandButtons.push_back({button, command});
    ++added;
  }
  return added;
}

QStringList ResultRows::targetsOf(const Inspection::RowCommand& command) const {
  QStringList offering;
  QStringList chosen;
  for (const Row& row : m_rows) {
    if (!row.commands.contains(command.id)) {
      continue;
    }
    offering << row.key;
    if (m_chosen.contains(row.key)) {
      chosen << row.key;
    }
  }
  const QStringList targets = m_chosen.isEmpty() ? offering : chosen;
  return targets.size() == 1 || (command.several && !m_chosen.isEmpty()) ? targets : QStringList();
}

void ResultRows::runCommand(const Inspection::RowCommand& command, const QStringList& keys) {
  if (keys.isEmpty()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Panel %1 result command %2: %3")
                            .arg(m_command, command.label, keys.join(QStringLiteral(", ")));
  if (m_rowCommand) {
    m_rowCommand(command.id, keys);
  }
}

void ResultRows::updateCommandButtons() {
  for (const CommandButton& entry : m_commandButtons) {
    const bool on = !targetsOf(entry.command).isEmpty();
    entry.button->setEnabled(on);
    QString tip = entry.command.tooltip;
    if (!on) {
      const QString next =
          entry.command.several
              //: %1 a key's name, such as Ctrl.
              ? tr("Choose the rows first; %1+click chooses several.").arg(nativeModifierText(Qt::ControlModifier))
              : tr("Choose one row first.");
      tip = tip.isEmpty() ? next : tip + QLatin1Char('\n') + next;
    }
    entry.button->setToolTip(tip);
  }
}

void ResultRows::setChosen(const QStringList& keys) {
  if (keys == m_chosen) {
    return;
  }
  const bool several = keys.size() > 1 || m_chosen.size() > 1;
  m_chosen = keys;
  for (const Row& row : m_rows) {
    row.line->setChosen(m_chosen.contains(row.key));
  }
  updateCommandButtons();
  if (several) {
    paintHighlight();
    qDebug().noquote() << QStringLiteral("Panel %1 result rows chosen: %2")
                              .arg(m_command, keys.isEmpty() ? QStringLiteral("none") : keys.join(QStringLiteral(", ")));
  }
}

void ResultRows::logRows(const QString& command, const Inspection& result) {
  // What the rows say, for the UI tests. A smaller line can hold a linked
  // design's name and the user's note: marked for a report's log
  // (mitcad#7579).
  const auto listed = [](const std::vector<Inspection::Value>& values) {
    QStringList entries;
    for (const Inspection::Value& value : values) {
      entries << QStringLiteral("%1 = %2%3")
                     .arg(value.name, value.value,
                          value.detail.isEmpty()
                              ? QString()
                              : QStringLiteral(" [%1]").arg(logname::text(withPlainSpaces(value.detail))));
    }
    // (A value of two lines on one.)
    return entries.join(QStringLiteral(", ")).replace(QLatin1Char('\n'), QStringLiteral(", "));
  };
  if (!result.values.empty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 result values: %2").arg(command, listed(result.values));
  }
  for (const Inspection::Group& group : result.groups) {
    qDebug().noquote() << QStringLiteral("Panel %1 result %2: %3").arg(command, group.title, listed(group.values));
  }
}

void ResultRows::fold(int group, bool folded) {
  const auto index = static_cast<std::size_t>(group);
  if (index >= m_headers.size()) {
    return;
  }
  // The keyboard in a row or a button of the group goes to its header.
  if (const QWidget* focus = window()->focusWidget();
      folded && takesKeyboard() && focus != nullptr && m_bodies[index]->isAncestorOf(focus)) {
    m_headers[index]->setFocus(Qt::OtherFocusReason);
  }
  m_folded[index] = folded;
  m_headers[index]->setChecked(!folded);
  m_headers[index]->setArrowType(folded ? Qt::RightArrow : Qt::DownArrow);
  m_bodies[index]->setVisible(!folded);
}

void ResultRows::addRows(QVBoxLayout* column, const std::vector<Inspection::Value>& values, int group) {
  for (const Inspection::Value& value : values) {
    Row row;
    row.key = group < 0 ? value.name : QStringLiteral("%1 %2").arg(group + 1).arg(value.name);
    row.value = value.value;
    row.group = group;
    row.parameter = !value.parameter.isEmpty();
    row.commands = value.commands;
    row.name = lineLabel(value.name);
    auto* shown = lineLabel<ResultValueLabel>(value.value);
    row.text = shown;
    row.text->setObjectName(QStringLiteral("commandResultValue"));
    // The name its place is logged under (places()): the UI tests' driver
    // finds the row by it to scroll it into the panel's view before the
    // pointer goes there (0.80.0 on macOS).
    row.text->setProperty(kResultPlaceProperty, QStringLiteral("Panel %1 result %2").arg(m_command, row.key));
    if (value.main) {
      // The main value in a larger type (a font in points or in pixels).
      QFont font = row.text->font();
      if (font.pointSizeF() > 0) {
        font.setPointSizeF(font.pointSizeF() * 1.35);
      } else if (font.pixelSize() > 0) {
        font.setPixelSize(static_cast<int>(font.pixelSize() * 1.35));
      }
      font.setBold(true);
      row.text->setFont(font);
      QFont name = row.name->font();
      name.setBold(true);
      row.name->setFont(name);
    }
    if (!value.tip.isEmpty()) {
      row.name->setToolTip(value.tip);
      row.text->setToolTip(value.tip);
    }
    // A legend's class (mitcad#2638): a square of its color before the
    // name, the name as it is.
    if (value.swatch.isValid()) {
      row.name->setTextFormat(Qt::RichText);
      row.name->setText(QStringLiteral("<span style='color:%1'>&#9632;</span> %2")
                            .arg(value.swatch.name(), value.name.toHtmlEscaped()));
    }
    row.line = new ValueLine(row.name, shown, group < 0 ? 0 : kGroupIndent, column->parentWidget());
    column->addWidget(row.line);
    // A row with an emphasis or marks is chosen by a click (mitcad#5423:
    // Interference's pair, its overlap stronger and its bodies selected).
    const bool choosable = !value.emphasis.IsNull() || !value.marks.isEmpty();
    row.choosable = choosable;
    // A row with a link shows what it points at when clicked (mitcad#2638).
    if (!value.link.isEmpty() && m_rowClicked) {
      const QString clickedKey = row.key;
      const QString link = value.link;
      row.line->watchClick([this, clickedKey, link](Qt::KeyboardModifiers) {
        qDebug().noquote() << QStringLiteral("Panel %1 result %2 clicked: %3").arg(m_command, clickedKey, link);
        if (m_rowClicked) {
          m_rowClicked(link);
        }
      });
    } else if (choosable && m_rowChosen) {
      const QString clickedKey = row.key;
      row.line->watchClick([this, clickedKey](Qt::KeyboardModifiers keys) {
        qDebug().noquote() << QStringLiteral("Panel %1 result %2 clicked").arg(m_command, clickedKey);
        choose(clickedKey, keys.testFlag(Qt::ControlModifier) || keys.testFlag(Qt::ShiftModifier));
      });
    }
    // The keyboard's way to the row and its commands (mitcad#7579).
    if (takesKeyboard()) {
      installRowFactory();
      const QString pressedKey = row.key;
      row.line->setObjectName(QStringLiteral("commandResultRow"));
      row.line->setKeyboard([this, pressedKey] { choose(pressedKey, false); });
      row.line->installEventFilter(this);
      QStringList said{value.name, value.value};
      if (!value.detail.isEmpty()) {
        said << value.detail;
      }
      row.line->setAccessibleName(said.join(QStringLiteral(", ")).replace(QLatin1Char('\n'), QStringLiteral(", ")));
      row.line->setAccessibleDescription(value.tip);
    }
    // A row with places paints them while the pointer is over it
    // (mitcad#1979); a row of Measure's readout draws its line or callout
    // hovered (mitcad#3551); a row with an emphasis draws it stronger
    // (mitcad#5423).
    if ((!value.places.isEmpty() || value.hover || choosable) && m_rowHovered) {
      const QString hoveredKey = row.key;
      row.line->watchHover([this, hoveredKey](bool on) {
        if (m_rowHovered) {
          m_rowHovered(hoveredKey, on);
        }
      });
    }
    const QString key = row.key;
    const QString text = row.value;
    const bool parameter = row.parameter;
    std::vector<QLabel*> labels{row.name, row.text};
    // Its smaller line (mitcad#7242): a note may be long, so it wraps.
    if (!value.detail.isEmpty()) {
      auto* detail = new QLabel(value.detail, column->parentWidget());
      detail->setObjectName(QStringLiteral("commandResultDetail"));
      detail->setTextFormat(Qt::PlainText);
      detail->setWordWrap(true);
      detail->setContentsMargins(0, 0, 0, 4);
      detail->setContextMenuPolicy(Qt::CustomContextMenu);
      if (!value.tip.isEmpty()) {
        detail->setToolTip(value.tip);
      }
      setRoleStyleSheet(detail, ColorRole::TextSecondary);
      followColumnWidth(detail);
      column->addWidget(detail);
      row.detail = detail;
      labels.push_back(detail);
    }
    for (QLabel* label : labels) {
      QObject::connect(label, &QWidget::customContextMenuRequested, this,
                       [this, key, text, parameter, label](const QPoint& point) {
                         menu(key, text, parameter, label->mapToGlobal(point));
                       });
    }
    m_rows.push_back(row);
  }
}

void ResultRows::setHighlighted(const QString& key) {
  if (key == m_highlighted) {
    return;
  }
  m_highlighted = key;
  paintHighlight();
  qDebug().noquote() << (key.isEmpty() ? QStringLiteral("Panel %1 result highlight none").arg(m_command)
                                       : QStringLiteral("Panel %1 result %2 highlighted").arg(m_command, key));
}

void ResultRows::paintHighlight() {
  // HoverFill and its partner Text as one pair (mitcad#4674,
  // docs/ui-conventions.md "The role table"), both of the surface the card
  // is drawn on: the row's labels (the value painted on the decimal axis
  // too, by its foreground role) take the row's text color, so that they
  // never keep another theme's text on the fill. A row not highlighted
  // inherits its palette again.
  const bool dark = drawnDark(this);
  const QColor fill = themeColor(ColorRole::HoverFill, dark);
  const QColor text = themeColor(ColorRole::Text, dark);
  for (Row& row : m_rows) {
    const bool on = (!m_highlighted.isEmpty() && row.key == m_highlighted) ||
                    (m_chosen.size() > 1 && m_chosen.contains(row.key));
    if (on) {
      QPalette shown;
      shown.setColor(QPalette::Window, fill);
      shown.setColor(QPalette::WindowText, text);
      row.line->setPalette(shown);
    } else if (row.line->testAttribute(Qt::WA_SetPalette)) {
      row.line->setPalette(QPalette());
    }
    row.line->setAutoFillBackground(on);
    row.line->update();
    if (on) {
      // What the highlighted row is drawn in, for the UI tests (mitcad#4780):
      // the pair wanted, the surface it is of, and the colors its fill and
      // its labels actually took.
      const auto hex = [](const QColor& color) { return color.name(QColor::HexArgb); };
      qDebug().noquote() << QStringLiteral("Panel %1 result %2 highlight: HoverFill %3, Text %4 of the %5 surface; "
                                           "drawn fill %6%7, name %8, value %9")
                                .arg(m_command, row.key, hex(fill), hex(text),
                                     dark ? QStringLiteral("dark") : QStringLiteral("light"),
                                     hex(row.line->palette().color(row.line->backgroundRole())),
                                     row.line->autoFillBackground() ? QString() : QStringLiteral(" (not filled)"),
                                     hex(row.name->palette().color(row.name->foregroundRole())),
                                     hex(row.text->palette().color(row.text->foregroundRole())));
    }
  }
}

// The keyboard in an answer with row commands (mitcad#7579).

void ResultRows::choose(const QString& key, bool beside) {
  const auto row = std::find_if(m_rows.cbegin(), m_rows.cend(), [&key](const Row& each) { return each.key == key; });
  if (row != m_rows.cend() && row->choosable && m_rowChosen) {
    m_rowChosen(key, beside && takesKeyboard());
  }
}

const ResultRows::Row* ResultRows::rowOf(const QObject* line) const {
  const auto row = std::find_if(m_rows.cbegin(), m_rows.cend(), [line](const Row& each) { return each.line == line; });
  return line != nullptr && row != m_rows.cend() ? &*row : nullptr;
}

bool ResultRows::isHeader(const QObject* widget) const {
  return (m_sortTitle != nullptr && widget == m_sortTitle) ||
         std::any_of(m_headers.cbegin(), m_headers.cend(),
                     [widget](const QToolButton* header) { return header == widget; });
}

const ResultRows::Row* ResultRows::tabRow(int group) const {
  const Row* first = nullptr;
  const Row* chosen = nullptr;
  for (const Row& row : m_rows) {
    if (row.group != group || !row.line->isVisibleTo(this)) {
      continue;
    }
    if (row.key == m_keyboardRow) {
      return &row;
    }
    first = first == nullptr ? &row : first;
    chosen = chosen == nullptr && m_chosen.contains(row.key) ? &row : chosen;
  }
  return chosen != nullptr ? chosen : first;
}

std::vector<ResultRows::TabStop> ResultRows::tabStops() const {
  std::vector<TabStop> stops;
  if (!takesKeyboard() || m_content == nullptr) {
    return stops;
  }
  const auto addRow = [this, &stops](int group) {
    if (const Row* row = tabRow(group)) {
      stops.push_back({row->line, QStringLiteral("result %1").arg(row->key)});
    }
  };
  const auto addButton = [this, &stops](QPushButton* button) {
    if (button->isEnabled() && button->isVisibleTo(this)) {
      stops.push_back({button, button->text()});
    }
  };
  const auto addCommands = [this, &addButton](int group) {
    for (const CommandButton& entry : m_commandButtons) {
      if (entry.command.group == group) {
        addButton(entry.button);
      }
    }
  };
  if (m_sortTitle != nullptr) {
    stops.push_back({m_sortTitle, QStringLiteral("header %1").arg(m_sortTitle->text())});
  }
  addRow(-1);
  for (std::size_t g = 0; g < m_headers.size(); ++g) {
    const int group = static_cast<int>(g);
    stops.push_back({m_headers[g], QStringLiteral("group %1").arg(group + 1)});
    addRow(group);
    addCommands(group);
  }
  for (QPushButton* button : m_actionButtons) {
    addButton(button);
  }
  addCommands(-1);
  return stops;
}

std::vector<QWidget*> ResultRows::keyboardOrder() const {
  std::vector<QWidget*> order;
  const auto addRows = [this, &order](int group) {
    for (const Row& row : m_rows) {
      if (row.group == group && row.line->isVisibleTo(this)) {
        order.push_back(row.line);
      }
    }
  };
  addRows(-1);
  for (std::size_t g = 0; g < m_headers.size(); ++g) {
    order.push_back(m_headers[g]);
    addRows(static_cast<int>(g));
  }
  return order;
}

bool ResultRows::eventFilter(QObject* watched, QEvent* event) {
  auto* stop = qobject_cast<QWidget*>(watched);
  const bool header = isHeader(watched);
  const Row* row = header ? nullptr : rowOf(watched);
  if (stop == nullptr || !takesKeyboard()) {
    return QFrame::eventFilter(watched, event);
  }
  switch (event->type()) {
  case QEvent::FocusIn: {
    if (row != nullptr) {
      m_keyboardRow = row->key;
    }
    const Qt::FocusReason reason = static_cast<QFocusEvent*>(event)->reason();
    if ((row != nullptr || header) && !m_restoring &&
        (reason == Qt::TabFocusReason || reason == Qt::BacktabFocusReason || reason == Qt::OtherFocusReason)) {
      reveal(stop);
    }
    update();
    break;
  }
  case QEvent::FocusOut:
    update(); // the ring
    break;
  case QEvent::Move:
  case QEvent::Resize:
    if (stop->hasFocus()) {
      update();
    }
    break;
  case QEvent::ShortcutOverride:
    if ((row != nullptr || header) && rowKey(*static_cast<QKeyEvent*>(event), header)) {
      event->accept();
      return true;
    }
    break;
  case QEvent::KeyPress:
    if (pressKey(stop, *static_cast<QKeyEvent*>(event))) {
      return true;
    }
    break;
  case QEvent::ContextMenu:
    // What the system sends for its own menu key.
    if (row != nullptr && static_cast<QContextMenuEvent*>(event)->reason() == QContextMenuEvent::Keyboard) {
      event->accept();
      openRowMenu(*row);
      return true;
    }
    break;
  default:
    break;
  }
  return QFrame::eventFilter(watched, event);
}

bool ResultRows::pressKey(QWidget* stop, const QKeyEvent& key) {
  const Qt::KeyboardModifiers held =
      key.modifiers() & ~Qt::KeyboardModifiers(Qt::ShiftModifier | Qt::KeypadModifier);
  if ((key.key() == Qt::Key_Tab || key.key() == Qt::Key_Backtab) && held == Qt::NoModifier) {
    return m_tabPressed &&
           m_tabPressed(stop, key.key() == Qt::Key_Backtab || key.modifiers().testFlag(Qt::ShiftModifier));
  }
  const bool header = isHeader(stop);
  const Row* row = header ? nullptr : rowOf(stop);
  if ((row == nullptr && !header) || !rowKey(key, header)) {
    return false;
  }
  switch (key.key()) {
  case Qt::Key_Space: {
    if (row == nullptr) {
      return false; // the header's own: it folds or unfolds the group, or sorts the rows
    }
    if (!key.isAutoRepeat() && row->choosable) {
      const QString chosen = row->key;
      qDebug().noquote() << QStringLiteral("Panel %1 result %2 chosen with the keyboard").arg(m_command, chosen);
      choose(chosen, key.modifiers().testFlag(Qt::ShiftModifier) || key.modifiers().testFlag(Qt::ControlModifier));
    }
    return true;
  }
  case Qt::Key_Menu:
  case Qt::Key_F10:
    openRowMenu(*row);
    return true;
  default:
    break;
  }
  const std::vector<QWidget*> order = keyboardOrder();
  const auto at = std::find(order.cbegin(), order.cend(), stop);
  if (at == order.cend()) {
    // The sorting title, above them all.
    if (stop == m_sortTitle && !order.empty() && key.key() != Qt::Key_Up) {
      (key.key() == Qt::Key_End ? order.back() : order.front())->setFocus(Qt::OtherFocusReason);
    }
    return true;
  }
  auto next = at;
  if (key.key() == Qt::Key_Home) {
    next = order.cbegin();
  } else if (key.key() == Qt::Key_End) {
    next = order.cend() - 1;
  } else if (key.key() == Qt::Key_Up) {
    next = at == order.cbegin() ? at : at - 1;
  } else {
    next = at + 1 == order.cend() ? at : at + 1;
  }
  if (next != at) {
    (*next)->setFocus(Qt::OtherFocusReason);
  }
  return true;
}

void ResultRows::openRowMenu(const Row& row) {
  // Copies: the rows may be made again while the menu is open.
  const QString key = row.key;
  const QString value = row.value;
  const bool parameter = row.parameter;
  menu(key, value, parameter, row.line->mapToGlobal(QPoint(kGroupIndent, row.line->height())));
}

void ResultRows::reveal(const QWidget* stop) const {
  const QRect area = stopArea(stop);
  for (QWidget* above = parentWidget(); above != nullptr; above = above->parentWidget()) {
    auto* page = qobject_cast<QScrollArea*>(above);
    if (page == nullptr || page->widget() == nullptr) {
      continue;
    }
    // Its end, then its start: what does not fit shows from the start.
    const QPoint start = mapTo(page->widget(), area.topLeft());
    page->ensureVisible(start.x(), start.y() + area.height(), 0, kControlRadius);
    page->ensureVisible(start.x(), start.y(), 0, kControlRadius);
    return;
  }
}

QRect ResultRows::stopArea(const QWidget* stop) const {
  QRect area(stop->mapTo(this, QPoint(0, 0)), stop->size());
  if (const Row* row = rowOf(stop); row != nullptr && row->detail != nullptr) {
    area = area.united(QRect(row->detail->mapTo(this, QPoint(0, 0)), row->detail->size()));
  }
  return area;
}

void ResultRows::paintFocus() {
  const QWidget* focus = QApplication::focusWidget();
  if (focus == nullptr || (rowOf(focus) == nullptr && !isHeader(focus)) || !focus->isVisibleTo(this)) {
    return;
  }
  // The value fields' focus ring, outside the row: clear of its text and of
  // the fill a chosen or hovered row has.
  constexpr double kRing = 1.5;
  constexpr double kOut = 3.25; // a whole pixel of it at 100 %
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(QPen(accentColor(surfacePalette(this)), kRing));
  painter.setBrush(Qt::NoBrush);
  constexpr double kRadius = kControlRadius / 2.0;
  painter.drawRoundedRect(QRectF(stopArea(focus)).adjusted(-kOut, -kRing / 2.0, kOut, kRing / 2.0), kRadius, kRadius);
}

QString ResultRows::groupKeyOf(int group) const {
  return group < 0 || static_cast<std::size_t>(group) >= m_answer.groups.size()
             ? QString()
             : foldKey(m_answer.groups[static_cast<std::size_t>(group)], group);
}

ResultRows::KeyboardPlace ResultRows::keyboardPlace() const {
  KeyboardPlace place;
  // The window's, not the application's: a dialog of the command may have
  // been the active window until now.
  const QWidget* focus = window()->focusWidget();
  if (!takesKeyboard() || m_content == nullptr || focus == nullptr || !m_content->isAncestorOf(focus)) {
    return place;
  }
  if (const Row* row = rowOf(focus)) {
    place.at = KeyboardPlace::At::Row;
    place.key = row->name->text();
    place.groupKey = groupKeyOf(row->group);
    for (const Row& each : m_rows) {
      if (&each == row) {
        break;
      }
      place.index += each.group == row->group ? 1 : 0;
    }
    return place;
  }
  for (std::size_t g = 0; g < m_headers.size(); ++g) {
    if (m_headers[g] == focus) {
      place.at = KeyboardPlace::At::Header;
      place.groupKey = groupKeyOf(static_cast<int>(g));
      return place;
    }
  }
  place.at = KeyboardPlace::At::Button;
  place.key = focus->objectName();
  for (const CommandButton& entry : m_commandButtons) {
    if (entry.button == focus) {
      place.groupKey = groupKeyOf(entry.command.group);
    }
  }
  return place;
}

void ResultRows::restoreKeyboard(const KeyboardPlace& place) {
  if (place.at == KeyboardPlace::At::None) {
    return;
  }
  const std::vector<TabStop> stops = tabStops();
  if (stops.empty()) {
    clearFocus(); // the window's keys as before Tab came here
    return;
  }
  if (place.at == KeyboardPlace::At::Button) {
    for (const TabStop& stop : stops) {
      if (stop.widget->objectName() == place.key) {
        giveKeyboard(stop.widget);
        return;
      }
    }
  }
  // The row or the header it was, else the row that took its place, else the
  // group's header, else the first under the sorting title.
  int group = place.groupKey.isEmpty() ? -1 : -2;
  for (std::size_t g = 0; g < m_headers.size(); ++g) {
    if (!place.groupKey.isEmpty() && groupKeyOf(static_cast<int>(g)) == place.groupKey) {
      group = static_cast<int>(g);
    }
  }
  if (place.at != KeyboardPlace::At::Header) {
    QWidget* nearest = nullptr;
    int index = 0;
    for (const Row& row : m_rows) {
      if (row.group != group || !row.line->isVisibleTo(this)) {
        continue;
      }
      if (place.at == KeyboardPlace::At::Row && row.name->text() == place.key) {
        nearest = row.line;
        break;
      }
      if (index++ <= place.index) {
        nearest = row.line;
      }
    }
    if (nearest != nullptr) {
      giveKeyboard(nearest);
      return;
    }
  }
  const std::vector<QWidget*> order = keyboardOrder();
  giveKeyboard(group >= 0      ? m_headers[static_cast<std::size_t>(group)]
               : order.empty() ? stops.front().widget
                               : order.front());
}

void ResultRows::giveKeyboard(QWidget* stop) {
  m_restoring = true;
  stop->setFocus(Qt::OtherFocusReason);
  m_restoring = false;
  // In sight once the new rows are laid out.
  QTimer::singleShot(0, this, [this, stop = QPointer<QWidget>(stop)] {
    if (stop && stop->hasFocus() && (rowOf(stop) != nullptr || isHeader(stop))) {
      reveal(stop);
    }
  });
}

void ResultRows::changeEvent(QEvent* event) {
  QFrame::changeEvent(event);
  switch (event->type()) {
  case QEvent::PaletteChange:
  case QEvent::ApplicationPaletteChange:
  case QEvent::StyleChange:
  case QEvent::ParentChange:
    // The theme changed with a row highlighted: its pair of the new theme,
    // once the new palette has reached the card's ancestors.
    if ((!m_highlighted.isEmpty() || m_chosen.size() > 1) && !m_highlightPending) {
      m_highlightPending = true;
      QTimer::singleShot(0, this, [this] {
        m_highlightPending = false;
        paintHighlight();
      });
    }
    break;
  default:
    break;
  }
}

void ResultRows::menu(const QString& key, const QString& value, bool parameter, const QPoint& global) {
  // No parent, and this guarded: the panel may close while the menu's own
  // event loop runs.
  const QPointer<ResultRows> self(this);
  QMenu menu;
  // What can be done with the row (mitcad#7242), done to every chosen row
  // that offers it when this one is chosen too.
  std::vector<std::pair<QAction*, std::pair<Inspection::RowCommand, QStringList>>> commands;
  const auto clicked =
      std::find_if(m_rows.cbegin(), m_rows.cend(), [&key](const Row& row) { return row.key == key; });
  if (clicked != m_rows.cend()) {
    for (const Inspection::RowCommand& command : m_answer.rowCommands) {
      if (!clicked->commands.contains(command.id)) {
        continue;
      }
      QStringList keys{key};
      if (command.several && m_chosen.contains(key)) {
        keys = targetsOf(command);
      }
      QAction* action = menu.addAction(command.label);
      action->setToolTip(command.tooltip);
      commands.push_back({action, {command, keys}});
    }
  }
  QStringList offered;
  for (const auto& [action, what] : commands) {
    offered << what.first.label;
  }
  if (!commands.empty()) {
    menu.addSeparator();
  }
  QAction* copy = menu.addAction(tr("Copy"));
  offered << QStringLiteral("Copy");
  QAction* copyAll = nullptr;
  const QString whole = m_answer.copyText;
  if (!whole.isEmpty()) {
    copyAll = menu.addAction(tr("Copy All"));
    offered << QStringLiteral("Copy All");
  }
  // The value as a parameter later features use (mitcad#4708, Measure).
  QAction* make = nullptr;
  if (parameter && m_rowParameter) {
    make = menu.addAction(tr("Make Parameter…"));
    offered << QStringLiteral("Make Parameter…");
  }
  qDebug().noquote() << QStringLiteral("Context menu: %1").arg(offered.join(QStringLiteral(" | ")));
  QAction* chosen = execMenu(&menu, global);
  if (self.isNull()) {
    return;
  }
  if (make != nullptr && chosen == make) {
    qDebug().noquote() << QStringLiteral("Panel %1 result %2: Make Parameter…").arg(m_command, key);
    if (m_rowParameter) {
      m_rowParameter(key);
    }
    return;
  }
  for (const auto& [action, what] : commands) {
    if (chosen == action) {
      runCommand(what.first, what.second);
      return;
    }
  }
  if (copyAll != nullptr && chosen == copyAll) {
    if (QClipboard* clipboard = QGuiApplication::clipboard()) {
      clipboard->setText(whole);
    }
    qDebug().noquote() << QStringLiteral("Panel %1 result copied all: %2 lines")
                              .arg(m_command)
                              .arg(whole.count(QLatin1Char('\n')) + 1);
    return;
  }
  if (chosen != copy) {
    return;
  }
  // The design's unit only (mitcad#4288): Measure's other unit is shown,
  // not copied.
  const QString copied = withoutOtherUnit(value);
  if (QClipboard* clipboard = QGuiApplication::clipboard()) {
    clipboard->setText(copied);
  }
  qDebug().noquote() << QStringLiteral("Panel %1 result copied %2: %3").arg(m_command, key, copied);
}

std::optional<ResultRows::ValuePlace> ResultRows::valuePlace(const QString& key) const {
  for (const Row& row : m_rows) {
    if (row.key != key) {
      continue;
    }
    const std::optional<AlignedBlock> block = row.line->block();
    if (!block || !row.text->isVisible()) {
      return std::nullopt;
    }
    const AlignedPlace place = placeAlignedValue(*block, measureAlignedValue(row.text->text(), row.text->font()));
    const int left = row.text->mapTo(this, row.text->contentsRect().topLeft()).x();
    ValuePlace shown;
    shown.left = left;
    if (place.number) {
      shown.integer = left + static_cast<int>(std::lround(place.integerX));
      shown.axis = left + static_cast<int>(std::lround(place.axisX));
      if (place.unitX >= 0.0) {
        shown.unit = left + static_cast<int>(std::lround(place.unitX));
      }
    }
    return shown;
  }
  return std::nullopt;
}

QStringList ResultRows::places() const {
  QStringList lines;
  if (m_rows.empty() || !isVisible()) {
    return lines;
  }
  QStringList stacked;
  QStringList cut;
  QStringList axes;    // the decimal axis' x of the rows on it
  QStringList units;   // their units' x
  QStringList aligned; // their keys
  QStringList wrapped; // the rows whose names wrap in the name column
  int shown = 0;
  for (const Row& row : m_rows) {
    const QString name = QStringLiteral("Panel %1 result %2").arg(m_command, row.key);
    if (!row.text->isVisible()) {
      lines << name + QStringLiteral(" out of sight");
      continue;
    }
    ++shown;
    lines << QStringLiteral("%1 at %2").arg(name, at(row.text));
    if (row.line->stacked()) {
      stacked << row.key;
      // How far it is from one line: its name column and its value against
      // the line's width.
      lines << QStringLiteral("Panel %1 result widths %2: name column and value %3 of %4, value %5")
                   .arg(m_command, row.key)
                   .arg(row.line->sizeHint().width())
                   .arg(row.line->width())
                   .arg(row.text->sizeHint().width());
    }
    // Its line as high as its name and value need at its width, the value
    // under its name included (mitcad#2956).
    const int high = row.line->heightForWidth(row.line->width());
    if (row.line->height() < high) {
      cut << QStringLiteral("%1 height (%2 of %3)").arg(row.key).arg(high).arg(row.line->height());
      // Where the height was lost: each box from the row up to the panel,
      // its height, what it asks for at its width and its minimum.
      QStringList chain;
      const QWidget* stop = parentWidget() != nullptr ? parentWidget()->parentWidget() : nullptr;
      for (const QWidget* box = row.line; box != nullptr && box != stop;
           box = box->parentWidget()) {
        chain << QStringLiteral("%1 %2x%3 hfw %4 hint %5 min %6 hasHfw %7")
                     .arg(QString::fromLatin1(box->metaObject()->className()))
                     .arg(box->width())
                     .arg(box->height())
                     .arg(box->hasHeightForWidth() ? box->heightForWidth(box->width()) : -1)
                     .arg(box->sizeHint().height())
                     .arg(box->minimumSizeHint().height())
                     .arg(box->hasHeightForWidth() ? 1 : 0);
      }
      lines << QStringLiteral("Panel %1 result heights %2: %3").arg(m_command, row.key, chain.join(QStringLiteral("; ")));
    }
    // Its name and its value each whole, the name wrapped at its spaces
    // where the card's column is narrower than it.
    if (!row.line->nameWhole()) {
      cut << QStringLiteral("%1 name (%2x%3)").arg(row.key).arg(row.name->width()).arg(row.name->height());
    } else if (row.text->width() < row.text->sizeHint().width()) {
      cut << QStringLiteral("%1 (%2 of %3)").arg(row.key).arg(row.text->sizeHint().width()).arg(row.text->width());
    }
    if (row.line->wrapped()) {
      wrapped << row.key;
    }
    // Its value on the card's decimal axis (mitcad#4540).
    if (const std::optional<ValuePlace> place = valuePlace(row.key); place && place->axis >= 0) {
      const int y = row.text->height() / 2;
      const QPoint origin = row.text->mapTo(this, QPoint(0, 0));
      axes << QString::number(GlassCard::mapToHost(row.text, QPoint(place->axis - origin.x(), y)).x());
      if (place->unit >= 0) {
        units << QString::number(GlassCard::mapToHost(row.text, QPoint(place->unit - origin.x(), y)).x());
      }
      aligned << row.key;
    }
  }
  // The column titles (mitcad#5423), the sorting one clicked by the tests.
  for (const QWidget* title : {static_cast<const QWidget*>(m_nameTitle), static_cast<const QWidget*>(m_sortTitle)}) {
    if (title != nullptr && title->isVisible()) {
      const auto* label = qobject_cast<const QLabel*>(title);
      const auto* button = qobject_cast<const QToolButton*>(title);
      const QString text = label != nullptr ? label->text() : button != nullptr ? button->text() : QString();
      lines << QStringLiteral("Panel %1 result header %2 at %3").arg(m_command, text, at(title));
    }
  }
  for (std::size_t g = 0; g < m_headers.size(); ++g) {
    const QToolButton* header = m_headers[g];
    lines << QStringLiteral("Panel %1 result group %2 at %3%4")
                 .arg(m_command)
                 .arg(g + 1)
                 .arg(at(header), m_folded[g] ? QStringLiteral(" (folded)") : QString());
    if (header->width() < header->sizeHint().width()) {
      cut << QStringLiteral("group %1 (%2 of %3)").arg(g + 1).arg(header->sizeHint().width()).arg(header->width());
    }
  }
  if (!aligned.isEmpty()) {
    // One x each for a card on one axis (mitcad#4540).
    axes.removeDuplicates();
    units.removeDuplicates();
    lines << QStringLiteral("Panel %1 result decimal axis x %2, units x %3: %4")
                 .arg(m_command, axes.join(QStringLiteral(" ")),
                      units.isEmpty() ? QStringLiteral("none") : units.join(QStringLiteral(" ")),
                      aligned.join(QStringLiteral(", ")));
  }
  if (!wrapped.isEmpty()) {
    lines << QStringLiteral("Panel %1 result names wrapped in the name column: %2")
                 .arg(m_command, wrapped.join(QStringLiteral(", ")));
  }
  QStringList fit;
  if (!stacked.isEmpty()) {
    fit << QStringLiteral("under their names: %1").arg(stacked.join(QStringLiteral(", ")));
  }
  if (!cut.isEmpty()) {
    fit << QStringLiteral("cut: %1").arg(cut.join(QStringLiteral(", ")));
  }
  lines << QStringLiteral("Panel %1 result: %2 rows, %3")
               .arg(m_command)
               .arg(shown)
               .arg(fit.isEmpty() ? QStringLiteral("one line each") : fit.join(QStringLiteral("; ")));
  return lines;
}

} // namespace mitcad
