// SPDX-License-Identifier: MIT
#include "ResultRows.hpp"

#include <algorithm>
#include <cstddef>
#include <functional>
#include <memory>
#include <utility>
#include <vector>

#include <QAction>
#include <QClipboard>
#include <QEvent>
#include <QFont>
#include <QGuiApplication>
#include <QLabel>
#include <QMenu>
#include <QMouseEvent>
#include <QPointer>
#include <QResizeEvent>
#include <QSizePolicy>
#include <QToolButton>
#include <QVBoxLayout>
#include <QtLogging>

#include "Dialogs.hpp"
#include "GlassCard.hpp"
#include "LengthUnits.hpp"
#include "Theme.hpp"

namespace mitcad {

// A row of a name and its value: side by side, the name in its group's
// column; where the width is too small for both, the value on a line of
// its own under its name, indented, so that neither is cut. Its size hints
// say the height it needs at its width, the value's line under the name
// included (mitcad#2956, GitHub mitcad/Mitcad#960): a container that lays
// out by the hints rather than by heightForWidth gave a value under its
// name one line, and the next row covered it at Windows' text size 175 %.
// The names of a group's rows share one column (Column); a name too long
// for it at the width there is keeps its own width, its value after it on
// its line (mitcad#3723).
class ValueLine : public QWidget {
public:
  // The name column of a group's rows at a width: as wide as its widest
  // name where every value fits beside it; where one does not, the widest
  // name that keeps as many rows on one line as any narrower column does,
  // a longer name past it with its value after it (mitcad#3723: Measure's
  // "Total boundary length" put a pick's Area under its name in the
  // panel's default width). Read from the labels as they are now, so that
  // a changed font or text counts.
  class Column {
  public:
    void add(const QLabel* name, const QLabel* value) { m_rows.push_back({name, value}); }
    // The widest name: the column the rows want.
    int widest() const {
      int widest = 0;
      for (const Entry& entry : m_rows) {
        if (entry.name) {
          widest = std::max(widest, entry.name->sizeHint().width());
        }
      }
      return widest;
    }
    // The column at `width`, `gap` between a name and its value.
    int at(int width, int gap) const {
      std::vector<int> names;
      for (const Entry& entry : m_rows) {
        if (entry.name) {
          names.push_back(entry.name->sizeHint().width());
        }
      }
      if (names.empty()) {
        return 0;
      }
      std::sort(names.begin(), names.end());
      names.erase(std::unique(names.begin(), names.end()), names.end());
      // A narrower column never puts more rows under their names: the
      // fewest are those of the narrowest; the widest column with as few.
      const int fewest = misfits(names.front(), width, gap);
      for (auto it = names.rbegin(); it != names.rend(); ++it) {
        if (misfits(*it, width, gap) <= fewest) {
          return *it;
        }
      }
      return names.back();
    }

  private:
    struct Entry {
      QPointer<const QLabel> name;
      QPointer<const QLabel> value;
    };
    // The rows whose value does not fit beside their name in `column`.
    int misfits(int column, int width, int gap) const {
      int count = 0;
      for (const Entry& entry : m_rows) {
        if (entry.name && entry.value &&
            std::max(column, entry.name->sizeHint().width()) + gap + entry.value->sizeHint().width() > width) {
          ++count;
        }
      }
      return count;
    }
    std::vector<Entry> m_rows;
  };

  ValueLine(QLabel* name, QLabel* value, QWidget* parent) : QWidget(parent), m_name(name), m_value(value) {
    name->setParent(this);
    value->setParent(this);
    QSizePolicy policy(QSizePolicy::Preferred, QSizePolicy::Preferred);
    policy.setHeightForWidth(true);
    setSizePolicy(policy);
  }
  void setColumn(std::shared_ptr<const Column> column) {
    m_column = std::move(column);
    m_stacked = !fits(this->width());
    updateGeometry();
    place();
  }
  // The value under its name now.
  bool stacked() const { return !fits(width()); }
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
  void watchClick(std::function<void()> clicked) {
    m_clicked = std::move(clicked);
    for (QWidget* watched : {static_cast<QWidget*>(this), static_cast<QWidget*>(m_name),
                             static_cast<QWidget*>(m_value)}) {
      watched->setCursor(Qt::PointingHandCursor);
      watched->installEventFilter(this); // once: Qt moves a repeated one to the front
    }
  }
  // As high as it is laid out at its width now: one line, or two with the
  // value under its name.
  QSize sizeHint() const override {
    return {std::max(widest(), m_name->sizeHint().width()) + kGap + m_value->sizeHint().width(), shownHeight()};
  }
  QSize minimumSizeHint() const override {
    return {std::max(m_name->sizeHint().width(), kIndent + m_value->sizeHint().width()), shownHeight()};
  }
  bool hasHeightForWidth() const override { return true; }
  int heightForWidth(int width) const override { return fits(width) ? lineHeight() : stackedHeight(); }

protected:
  void resizeEvent(QResizeEvent* event) override {
    QWidget::resizeEvent(event);
    // The value goes under its name or back beside it: the height the
    // hints say changes with it.
    const bool stacked = !fits(width());
    if (stacked != m_stacked) {
      m_stacked = stacked;
      updateGeometry();
    }
    place();
  }
  bool event(QEvent* event) override {
    // A label's size changed (its font, its text): a widget without a
    // layout of its own is sent this; its hints and places again.
    if (event->type() == QEvent::LayoutRequest) {
      m_stacked = !fits(width());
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
        m_clicked();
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

  int widest() const { return m_column ? m_column->widest() : 0; }
  // Its name's place on one line at `width`: the group's column there, or
  // its own name's width where that is longer (mitcad#3723).
  int nameWidth(int width) const {
    return std::max(m_column ? m_column->at(width, kGap) : 0, m_name->sizeHint().width());
  }
  bool fits(int width) const { return nameWidth(width) + kGap + m_value->sizeHint().width() <= width; }
  int lineHeight() const { return std::max(m_name->sizeHint().height(), m_value->sizeHint().height()); }
  int stackedHeight() const { return m_name->sizeHint().height() + m_value->sizeHint().height(); }
  int shownHeight() const { return m_stacked ? stackedHeight() : lineHeight(); }
  void place() {
    const int w = width();
    if (fits(w)) {
      const int h = lineHeight();
      const int name = nameWidth(w);
      m_name->setGeometry(0, 0, name, h);
      m_value->setGeometry(name + kGap, 0, w - name - kGap, h);
    } else {
      const int nameHeight = m_name->sizeHint().height();
      m_name->setGeometry(0, 0, w, nameHeight);
      m_value->setGeometry(kIndent, nameHeight, std::max(0, w - kIndent), m_value->sizeHint().height());
    }
  }

  void setHovered(bool on) {
    if (on != m_on && m_hovered) {
      m_on = on;
      m_hovered(on);
    }
  }

  QLabel* m_name;
  QLabel* m_value;
  std::shared_ptr<const Column> m_column; // shared by its group's rows
  bool m_stacked = false; // the value under its name at the width it has
  std::function<void(bool)> m_hovered;
  std::function<void()> m_clicked;
  bool m_on = false;
};

namespace {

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
QLabel* lineLabel(const QString& text) {
  auto* label = new QLabel(text);
  label->setTextFormat(Qt::PlainText);
  label->setWordWrap(false);
  label->setAlignment(Qt::AlignLeft | Qt::AlignVCenter);
  label->setContextMenuPolicy(Qt::CustomContextMenu);
  return label;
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
  if (floating) {
    setFrameShape(QFrame::NoFrame);
    setStyleSheet(QStringLiteral(
        "QFrame#commandResultRows { background: rgba(128, 128, 128, 18); border: none; border-radius: %1px; }")
                      .arg(kControlRadius));
  } else {
    setStyleSheet(QString());
    setFrameShape(QFrame::StyledPanel);
  }
}

void ResultRows::set(const Inspection& result) {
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
  m_highlighted.clear(); // with the rows it was on
  if (result.values.empty() && result.groups.empty()) {
    setVisible(false);
    return;
  }
  m_content = new QWidget(this);
  followColumnWidth(m_content);
  auto* column = new QVBoxLayout(m_content);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(4);
  // The pair's values.
  if (!result.values.empty()) {
    auto* pair = new QWidget(m_content);
    followColumnWidth(pair);
    auto* rows = new QVBoxLayout(pair);
    rows->setContentsMargins(0, 0, 0, 0);
    rows->setSpacing(2);
    addRows(rows, result.values, -1);
    column->addWidget(pair);
  }
  // A group for each pick, under a header that folds it.
  for (std::size_t g = 0; g < result.groups.size(); ++g) {
    const Inspection::Group& group = result.groups[g];
    const int index = static_cast<int>(g);
    if (m_folded.size() <= g) {
      m_folded.resize(g + 1, false);
    }
    auto* header = new QToolButton(m_content);
    header->setObjectName(QStringLiteral("commandResultGroup%1").arg(index + 1));
    header->setText(group.title);
    header->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
    header->setAutoRaise(true);
    header->setCheckable(true);
    header->setFocusPolicy(Qt::NoFocus);
    header->setProperty(kResultPlaceProperty, QStringLiteral("Panel %1 result group %2").arg(m_command).arg(index + 1));
    QFont bold = header->font();
    bold.setBold(true);
    header->setFont(bold);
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
    rows->setContentsMargins(18, 0, 0, 0);
    rows->setSpacing(2);
    addRows(rows, group.values, index);
    column->addWidget(body);
    m_headers.push_back(header);
    m_bodies.push_back(body);
    QObject::connect(header, &QToolButton::clicked, this, [this, index](bool open) {
      fold(index, !open);
      qDebug().noquote() << QStringLiteral("Panel %1 result group %2 %3")
                                .arg(m_command)
                                .arg(index + 1)
                                .arg(open ? QStringLiteral("unfolded") : QStringLiteral("folded"));
    });
    fold(index, m_folded[g]);
  }
  static_cast<QVBoxLayout*>(layout())->addWidget(m_content);
  setVisible(true);
  logRows(m_command, result);
}

void ResultRows::logRows(const QString& command, const Inspection& result) {
  // What the rows say, for the UI tests.
  const auto listed = [](const std::vector<Inspection::Value>& values) {
    QStringList entries;
    for (const Inspection::Value& value : values) {
      entries << QStringLiteral("%1 = %2").arg(value.name, value.value);
    }
    return entries.join(QStringLiteral(", "));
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
  m_folded[index] = folded;
  m_headers[index]->setChecked(!folded);
  m_headers[index]->setArrowType(folded ? Qt::RightArrow : Qt::DownArrow);
  m_bodies[index]->setVisible(!folded);
}

void ResultRows::addRows(QVBoxLayout* column, const std::vector<Inspection::Value>& values, int group) {
  std::vector<ValueLine*> lines;
  auto names = std::make_shared<ValueLine::Column>();
  for (const Inspection::Value& value : values) {
    Row row;
    row.key = group < 0 ? value.name : QStringLiteral("%1 %2").arg(group + 1).arg(value.name);
    row.value = value.value;
    row.group = group;
    row.name = lineLabel(value.name);
    row.text = lineLabel(value.value);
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
    row.line = new ValueLine(row.name, row.text, column->parentWidget());
    column->addWidget(row.line);
    // A row with a link shows what it points at when clicked (mitcad#2638).
    if (!value.link.isEmpty() && m_rowClicked) {
      const QString clickedKey = row.key;
      const QString link = value.link;
      row.line->watchClick([this, clickedKey, link] {
        qDebug().noquote() << QStringLiteral("Panel %1 result %2 clicked: %3").arg(m_command, clickedKey, link);
        if (m_rowClicked) {
          m_rowClicked(link);
        }
      });
    }
    // A row with places paints them while the pointer is over it
    // (mitcad#1979); a row of Measure's readout draws its line or callout
    // hovered (mitcad#3551).
    if ((!value.places.isEmpty() || value.hover) && m_rowHovered) {
      const QString hoveredKey = row.key;
      row.line->watchHover([this, hoveredKey](bool on) {
        if (m_rowHovered) {
          m_rowHovered(hoveredKey, on);
        }
      });
    }
    lines.push_back(row.line);
    names->add(row.name, row.text);
    const QString key = row.key;
    const QString text = row.value;
    for (QLabel* label : {row.name, row.text}) {
      QObject::connect(label, &QWidget::customContextMenuRequested, this,
                       [this, key, text, label](const QPoint& point) { menu(key, text, label->mapToGlobal(point)); });
    }
    m_rows.push_back(row);
  }
  // The names in one column, narrower where a long name would put another
  // row's value under its name (mitcad#3723).
  for (ValueLine* line : lines) {
    line->setColumn(names);
  }
}

void ResultRows::setHighlighted(const QString& key) {
  if (key == m_highlighted) {
    return;
  }
  m_highlighted = key;
  const QColor fill = themeColor(ColorRole::HoverFill, palette());
  for (Row& row : m_rows) {
    const bool on = !key.isEmpty() && row.key == key;
    if (on) {
      QPalette shown = row.line->palette();
      shown.setColor(QPalette::Window, fill);
      row.line->setPalette(shown);
    }
    row.line->setAutoFillBackground(on);
    row.line->update();
  }
  qDebug().noquote() << (key.isEmpty() ? QStringLiteral("Panel %1 result highlight none").arg(m_command)
                                       : QStringLiteral("Panel %1 result %2 highlighted").arg(m_command, key));
}

void ResultRows::menu(const QString& key, const QString& value, const QPoint& global) {
  // No parent, and this guarded: the panel may close while the menu's own
  // event loop runs.
  const QPointer<ResultRows> self(this);
  QMenu menu;
  QAction* copy = menu.addAction(tr("Copy"));
  qDebug().noquote() << QStringLiteral("Context menu: Copy");
  if (execMenu(&menu, global) != copy || self.isNull()) {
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

QStringList ResultRows::places() const {
  QStringList lines;
  if (m_rows.empty() || !isVisible()) {
    return lines;
  }
  QStringList stacked;
  QStringList cut;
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
    // Its name and its value each whole.
    for (const QLabel* label : {row.name, row.text}) {
      const int needed = label->sizeHint().width();
      if (label->width() < needed) {
        cut << QStringLiteral("%1 (%2 of %3)").arg(row.key).arg(needed).arg(label->width());
        break;
      }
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
