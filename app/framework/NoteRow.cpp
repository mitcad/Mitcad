// SPDX-License-Identifier: MIT
#include "NoteRow.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <functional>
#include <limits>
#include <numeric>
#include <optional>
#include <utility>
#include <vector>

#include <QAbstractItemView>
#include <QCursor>
#include <QEnterEvent>
#include <QEvent>
#include <QFont>
#include <QFocusEvent>
#include <QFontMetrics>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QIcon>
#include <QImage>
#include <QLabel>
#include <QMouseEvent>
#include <QPaintEvent>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPoint>
#include <QPolygonF>
#include <QPushButton>
#include <QScrollBar>
#include <QRectF>
#include <QRegion>
#include <QSize>
#include <QSizeF>
#include <QSizePolicy>
#include <QStyle>
#include <QStringList>
#include <QStyleOptionViewItem>
#include <QTableWidget>
#include <QTableWidgetItem>
#include <QVBoxLayout>

#include "../browser/DecimalAlignDelegate.hpp"
#include "Command.hpp"
#include "FlowLayout.hpp"
#include "Icons.hpp"
#include "PanelIcons.hpp"
#include "Theme.hpp"
#include "UiSizes.hpp"

namespace mitcad {
namespace {

constexpr int kButtonGap = 6; // between the text buttons and between their lines

// The note's text: wrapped, or on one line elided in the middle (so a
// count at its end stays), the whole text its tooltip (mitcad#655: 3D
// Print's Materials summary).
class NoteText : public QLabel {
public:
  void setOneLine(bool oneLine) {
    m_oneLine = oneLine;
    setWordWrap(!oneLine);
    updateGeometry();
    update();
  }

  QSize minimumSizeHint() const override {
    QSize size = QLabel::minimumSizeHint();
    if (m_oneLine) {
      size.setWidth(fontMetrics().horizontalAdvance(QStringLiteral("…")) + 8);
    }
    return size;
  }

  QSize sizeHint() const override {
    QSize size = QLabel::sizeHint();
    if (m_oneLine) {
      size.setWidth(minimumSizeHint().width());
    }
    return size;
  }

protected:
  void paintEvent(QPaintEvent* event) override {
    if (!m_oneLine) {
      QLabel::paintEvent(event);
      return;
    }
    const QRect area = contentsRect();
    const QString shown = fontMetrics().elidedText(text(), Qt::ElideMiddle, area.width());
    setToolTip(shown == text() ? QString() : text());
    QPainter painter(this);
    style()->drawItemText(&painter, area, Qt::AlignLeft | Qt::AlignVCenter, palette(), isEnabled(), shown,
                          foregroundRole());
  }

private:
  bool m_oneLine = false;
};


// A link (mitcad#655): underlined in the link colour, on a row of its own
// as wide as the note, wrapped at its words where the row is narrow: never
// cut, never wider than the panel.
class LinkButton : public QPushButton {
public:
  LinkButton() {
    setFlat(true);
    setCursor(Qt::PointingHandCursor);
    QSizePolicy policy(QSizePolicy::Preferred, QSizePolicy::Preferred);
    policy.setHeightForWidth(true);
    setSizePolicy(policy);
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics(linkFont());
    return QSize(metrics.horizontalAdvance(text()) + 2, metrics.height() + 4);
  }

  QSize minimumSizeHint() const override {
    // As narrow as its longest word.
    const QFontMetrics metrics(linkFont());
    int widest = 0;
    for (const QString& word : text().split(QLatin1Char(' '), Qt::SkipEmptyParts)) {
      widest = std::max(widest, metrics.horizontalAdvance(word));
    }
    return QSize(widest + 2, metrics.height() + 4);
  }

  bool hasHeightForWidth() const override { return true; }

  int heightForWidth(int width) const override {
    const QFontMetrics metrics(linkFont());
    const QRect bounds = metrics.boundingRect(QRect(0, 0, std::max(1, width - 2), 100000),
                                              Qt::AlignLeft | Qt::TextWordWrap, text());
    return bounds.height() + 4;
  }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setFont(linkFont());
    painter.setPen(palette().color(isEnabled() ? QPalette::Link : QPalette::PlaceholderText));
    painter.drawText(rect().adjusted(1, 2, -1, -2), Qt::AlignLeft | Qt::AlignTop | Qt::TextWordWrap, text());
  }

private:
  QFont linkFont() const {
    QFont underlined = font();
    underlined.setUnderline(true);
    return underlined;
  }
};

// A line chart (mitcad#3354, NoteChart.hpp; app/simulate/README.md,
// "Charts in panels"): the grid in the window's line color, the axes, their
// ticks' numbers and titles in the secondary text's, the curve and its
// points in the text's; the y axis' title over the plot, the x axis' under
// its numbers. As wide as the row, a fixed height that grows with the text.
class ChartView : public QWidget {
public:
  ChartView() {
    setObjectName(QStringLiteral("note_chart"));
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }

  void setChart(const NoteChart& chart) {
    m_chart = chart;
    setAccessibleName(chartLog(chart));
    updateGeometry();
    update();
  }

  QSize sizeHint() const override { return QSize(uiRoomSize(240), uiRoomSize(170) + legendHeight()); }
  QSize minimumSizeHint() const override { return QSize(uiRoomSize(140), uiRoomSize(170) + legendHeight()); }

protected:
  void paintEvent(QPaintEvent*) override {
    if (m_chart.isEmpty()) {
      return;
    }
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing, true);
    const QFontMetrics metrics(font());
    const ChartAxes axes = chartAxes(m_chart, 6);
    const double xStep = axes.x.size() > 1 ? axes.x[1] - axes.x[0] : 1.0;
    const double yStep = axes.y.size() > 1 ? axes.y[1] - axes.y[0] : 1.0;
    const auto tickText = [&axes](double tick, double step) {
      return axes.logarithmic ? chartLogTickText(tick) : chartTickText(tick, step);
    };
    const auto xText = [&axes, &tickText](double tick, double step) {
      return axes.frequencies ? chartFrequencyText(tick) : tickText(tick, step);
    };
    int labelWidth = 0;
    for (const double tick : axes.y) {
      labelWidth = std::max(labelWidth, metrics.horizontalAdvance(tickText(tick, yStep)));
    }
    const int line = metrics.height();
    const int lastLabel = metrics.horizontalAdvance(xText(axes.x.back(), xStep));
    const QRectF plot(QPointF(labelWidth + 6, line + 6),
                      QPointF(width() - 1 - lastLabel / 2.0 - 2, height() - legendHeight() - 1 - 2 * line - 6));
    if (plot.width() < 10 || plot.height() < 10) {
      return;
    }
    const QColor gridColor = themeColor(ColorRole::Line, palette());
    const QColor inkColor = themeColor(quietTextRole(), palette());
    const QColor curveColor = themeColor(ColorRole::Text, palette());
    // The grid and the numbers.
    painter.setFont(font());
    drawMap(painter, axes, plot);
    double free = -std::numeric_limits<double>::infinity(); // the end of the last name of an axis of frequencies
    for (const double tick : axes.x) {
      const double x = chartPlace(QPointF(tick, axes.y.front()), axes, plot).x();
      painter.setPen(QPen(gridColor, 1.0));
      painter.drawLine(QPointF(x, plot.top()), QPointF(x, plot.bottom()));
      painter.setPen(inkColor);
      const QString text = xText(tick, xStep);
      const double half = metrics.horizontalAdvance(text) / 2.0;
      if (axes.frequencies) {
        // All its lines, and the names that have room.
        if (x - half < free) {
          continue;
        }
        free = x + half + 6.0;
      }
      painter.drawText(QRectF(x - half - 2, plot.bottom() + 3, 2 * half + 4, line), Qt::AlignCenter, text);
    }
    for (const double tick : axes.y) {
      const double y = chartPlace(QPointF(axes.x.front(), tick), axes, plot).y();
      painter.setPen(QPen(gridColor, 1.0));
      painter.drawLine(QPointF(plot.left(), y), QPointF(plot.right(), y));
      painter.setPen(inkColor);
      painter.drawText(QRectF(0, y - line / 2.0, labelWidth + 2, line), Qt::AlignRight | Qt::AlignVCenter,
                       tickText(tick, yStep));
    }
    // The axes at the ranges' starts, and their titles.
    painter.setPen(QPen(inkColor, 1.0));
    painter.drawLine(plot.bottomLeft(), plot.bottomRight());
    painter.drawLine(plot.bottomLeft(), plot.topLeft());
    painter.drawText(QRectF(0, 0, width(), line + 2), Qt::AlignLeft | Qt::AlignVCenter,
                     metrics.elidedText(m_chart.yTitle, Qt::ElideRight, width()));
    painter.drawText(QRectF(plot.left(), height() - legendHeight() - line - 1, plot.width(), line + 1),
                     Qt::AlignRight | Qt::AlignVCenter,
                     metrics.elidedText(m_chart.xTitle, Qt::ElideRight, static_cast<int>(plot.width())));
    // The curve and its points.
    QPolygonF curve;
    for (const QPointF& point : m_chart.points) {
      if (std::isfinite(point.x()) && std::isfinite(point.y())) {
        curve << chartPlace(point, axes, plot);
      }
    }
    painter.setPen(QPen(curveColor, 1.5, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    painter.drawPolyline(curve);
    painter.setBrush(curveColor);
    painter.setPen(Qt::NoPen);
    for (const QPointF& place : std::as_const(curve)) {
      painter.drawEllipse(place, 2.5, 2.5);
    }
    // Several curves (mitcad#6123): told apart by their dashes, not by
    // color; the last one solid and wide. Their names under the chart.
    int named = 0;
    std::vector<QPointF> marked; // every mark's place, and its name
    QStringList markNames;
    for (std::size_t i = 0; i < m_chart.series.size(); ++i) {
      const NoteChartSeries& series = m_chart.series[i];
      const QPen pen = seriesPen(i, curveColor);
      painter.setBrush(Qt::NoBrush);
      painter.setPen(pen);
      // What lies outside a range that is given is cut off.
      painter.save();
      if (m_chart.yRange.second > m_chart.yRange.first) {
        painter.setClipRect(plot);
      }
      QPolygonF lineOf;
      for (const QPointF& point : series.points) {
        if (std::isfinite(point.x()) && std::isfinite(point.y())) {
          lineOf << chartPlace(point, axes, plot);
        } else if (m_chart.frequencies || m_chart.gaps) {
          painter.drawPolyline(lineOf);
          lineOf.clear();
        }
      }
      painter.drawPolyline(lineOf);
      painter.restore();
      painter.setPen(QPen(curveColor, 1.5));
      for (std::size_t k = 0; k < series.marks.size(); ++k) {
        const QPointF& mark = series.marks[k];
        if (std::isfinite(mark.x()) && std::isfinite(mark.y())) {
          marked.push_back(chartPlace(mark, axes, plot));
          markNames << series.markNames.value(static_cast<qsizetype>(k));
          painter.drawEllipse(marked.back(), 4.0, 4.0);
        }
      }
      if (series.name.isEmpty()) {
        continue;
      }
      const double y = height() - legendHeight() + barHeight() + (named + 0.5) * line + 2.0;
      const double sample = 28.0;
      if (series.points.empty() && !series.marks.empty()) {
        painter.drawEllipse(QPointF(plot.left() + sample / 2.0, y), 4.0, 4.0);
      } else {
        painter.setPen(pen);
        painter.drawLine(QPointF(plot.left(), y), QPointF(plot.left() + sample, y));
      }
      painter.setPen(curveColor);
      const double from = plot.left() + sample + 6.0;
      const double room = std::max(0.0, width() - from);
      painter.drawText(QRectF(from, y - line / 2.0, room, line), Qt::AlignLeft | Qt::AlignVCenter,
                       metrics.elidedText(series.name, Qt::ElideRight, static_cast<int>(room)));
      ++named;
    }
    // The marks' names (mitcad#6852: a peak's mode), where there is room.
    std::vector<QSizeF> sizes;
    for (const QString& name : std::as_const(markNames)) {
      sizes.push_back(name.isEmpty() ? QSizeF() : QSizeF(metrics.horizontalAdvance(name) + 2.0, line));
    }
    const std::vector<QRectF> places = chartNamePlaces(marked, sizes, plot);
    painter.setPen(curveColor);
    for (std::size_t k = 0; k < places.size(); ++k) {
      if (!places[k].isEmpty()) {
        painter.drawText(places[k], Qt::AlignCenter, markNames.at(static_cast<qsizetype>(k)));
      }
    }
  }

private:
  // The cells of a map, each to halfway to its neighbors, and the bar of
  // their colors under the chart (mitcad#7998).
  void drawMap(QPainter& painter, const ChartAxes& axes, const QRectF& plot) const {
    const NoteChartMap& map = m_chart.map;
    if (map.isEmpty()) {
      return;
    }
    const bool dark = isDarkPalette(palette());
    const auto edges = [](const std::vector<double>& at) {
      std::vector<double> out{at.front()};
      for (std::size_t i = 1; i < at.size(); ++i) {
        out.push_back((at[i - 1] + at[i]) / 2.0);
      }
      out.push_back(at.back());
      return out;
    };
    std::vector<double> across;
    std::vector<double> up;
    for (const double x : map.x) {
      across.push_back(chartPlace(QPointF(x, axes.y.front()), axes, plot).x());
    }
    for (const double y : map.y) {
      up.push_back(chartPlace(QPointF(axes.x.front(), y), axes, plot).y());
    }
    const std::vector<double> xs = edges(across);
    const std::vector<double> ys = edges(up);
    painter.save();
    painter.setRenderHint(QPainter::Antialiasing, false);
    painter.setClipRect(plot);
    for (std::size_t j = 0; j < map.y.size(); ++j) {
      for (std::size_t i = 0; i < map.x.size(); ++i) {
        const QColor color = map.color(map.values[j * map.x.size() + i], dark);
        if (color.isValid()) {
          painter.fillRect(QRectF(QPointF(xs[i], ys[j]), QPointF(xs[i + 1], ys[j + 1])).normalized().adjusted(0, 0, 1, 1),
                           color);
        }
      }
    }
    painter.setClipping(false);
    const QFontMetrics metrics(font());
    const int line = metrics.height();
    const double top = height() - legendHeight() + 4.0;
    const int lowWidth = metrics.horizontalAdvance(map.lowText);
    const int highWidth = metrics.horizontalAdvance(map.highText);
    const QRectF bar(plot.left() + lowWidth + 6.0, top + 2.0,
                     std::max(0.0, plot.width() - lowWidth - highWidth - 12.0), line - 4.0);
    const int steps = std::max(1, static_cast<int>(bar.width()));
    for (int k = 0; k < steps; ++k) {
      const double value = map.low + (map.high - map.low) * (k + 0.5) / steps;
      painter.fillRect(QRectF(bar.left() + k, bar.top(), 1.0, bar.height()), map.color(value, dark));
    }
    painter.setPen(themeColor(ColorRole::Text, palette()));
    painter.drawText(QRectF(plot.left(), top, lowWidth + 2.0, line), Qt::AlignLeft | Qt::AlignVCenter, map.lowText);
    painter.drawText(QRectF(bar.right() + 6.0, top, highWidth + 2.0, line), Qt::AlignLeft | Qt::AlignVCenter,
                     map.highText);
    painter.restore();
  }

  // The room of a map's color bar under the chart.
  int barHeight() const { return m_chart.map.isEmpty() ? 0 : QFontMetrics(font()).height() + 6; }

  // The room under the chart: a map's color bar, then the curves' names, a
  // line each.
  int legendHeight() const {
    const auto named = std::count_if(m_chart.series.begin(), m_chart.series.end(),
                                     [](const NoteChartSeries& series) { return !series.name.isEmpty(); });
    return barHeight() + (named == 0 ? 0 : static_cast<int>(named) * QFontMetrics(font()).height() + 4);
  }

  QPen seriesPen(std::size_t index, const QColor& color) const {
    if (index + 1 == m_chart.series.size()) {
      return QPen(color, 2.0, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin);
    }
    const Qt::PenStyle styles[] = {Qt::DashLine, Qt::DotLine, Qt::DashDotLine, Qt::DashDotDotLine};
    QPen pen(color, index < 4 ? 1.25 : 2.0, styles[index % 4]);
    pen.setCapStyle(Qt::FlatCap);
    return pen;
  }

  NoteChart m_chart;
};

// A dimensioned figure (mitcad#6571, NoteFigure.hpp; app/COMMANDS.md,
// "Figures in panels"): the parts in the buttons' surface, what the command
// makes in the preview's color of added material, outlines and the fields'
// sizes in the text's color, the reference sizes in the quiet text's. As
// wide as the row, its height that of the figure at the panel's width.
class FigureView : public QWidget {
public:
  FigureView() {
    setObjectName(QStringLiteral("note_figure"));
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  }

  void setFigure(const NoteFigure& figure) {
    m_figure = figure;
    setAccessibleName(figure.title);
    updateGeometry();
    update();
  }

  QSize sizeHint() const override { return QSize(uiRoomSize(240), wantedHeight()); }
  QSize minimumSizeHint() const override { return QSize(uiRoomSize(140), wantedHeight()); }

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setFont(font());
    const NoteFigureColors colors{themeColor(ColorRole::Raised, palette()), themeColor(ColorRole::PreviewAdd, palette()),
                                  themeColor(ColorRole::Text, palette()), themeColor(quietTextRole(), palette())};
    paintFigure(painter, QRectF(rect()).adjusted(1, 1, -1, -1), m_figure, colors);
  }

private:
  int wantedHeight() const {
    const QRectF& bounds = m_figure.bounds;
    if (bounds.width() <= 0.0) {
      return 0;
    }
    return static_cast<int>(std::lround(uiRoomSize(260) * bounds.height() / bounds.width())) + 2;
  }

  NoteFigure m_figure;
};

// The numbers of a table's columns on their decimal axes (mitcad#6998,
// NoteTable::decimalAxis). A column fits its contents, so each cell asks for
// the width of the column's whole block: the widest integer part and the
// longest fraction may stand on different lines.
class TableNumbers : public DecimalAlignDelegate {
public:
  explicit TableNumbers(QAbstractItemView* view) : DecimalAlignDelegate(view, {}) {}

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QSize size = DecimalAlignDelegate::sizeHint(option, index);
    size.setWidth(std::max(size.width(), blockWidth(index.column(), option.font)));
    return size;
  }
};

// A table (mitcad#6123, NoteTable.hpp; app/simulate/README.md, "Tables in
// panels"): the lines' names stay at the left while the columns scroll
// sideways; as high as its lines, at most kMostLines of them in sight.
class TableView : public QTableWidget {
public:
  TableView() {
    setObjectName(QStringLiteral("note_table"));
    m_numbers = new TableNumbers(this);
    setItemDelegate(m_numbers);
    setEditTriggers(QAbstractItemView::NoEditTriggers);
    setSelectionMode(QAbstractItemView::NoSelection);
    setHorizontalScrollMode(QAbstractItemView::ScrollPerPixel);
    setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
    setFocusPolicy(Qt::TabFocus); // the arrow keys scroll it
    setWordWrap(false);
    setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
    horizontalHeader()->setHighlightSections(false);
    verticalHeader()->setHighlightSections(false);
    verticalHeader()->setDefaultAlignment(Qt::AlignLeft | Qt::AlignVCenter);
    verticalHeader()->setSectionResizeMode(QHeaderView::Fixed);
    // The line under the pointer, over its name or its cells, and the one
    // the arrow keys are on (mitcad#6149).
    for (QWidget* part : {viewport(), verticalHeader()->viewport()}) {
      part->setMouseTracking(true);
      part->installEventFilter(this);
    }
    connect(this, &QTableWidget::currentCellChanged, this, [this](int row, int, int, int) {
      if (hasFocus()) {
        tell(row);
      }
    });
  }

  // Told the line the pointer or the keyboard is on, -1 for none.
  std::function<void(int)> onLine;

  // The pointer or the keyboard is on no line any more.
  void endLine() { tell(-1); }

  // A line's middle, in the table's coordinates; null while it is scrolled
  // out of sight.
  QPoint lineCenter(int line) const {
    const QRect cell = visualRect(model()->index(line, 0));
    const QPoint at(viewport()->width() / 2, cell.center().y());
    return cell.isValid() && viewport()->rect().contains(at) ? viewport()->mapTo(this, at) : QPoint();
  }

  // The points of tableDecimalAxis in the table's coordinates, as the cells
  // are painted.
  std::vector<QPoint> decimalAxis(int column) const {
    std::vector<QPoint> points;
    for (int row = 0; row < rowCount(); ++row) {
      const QTableWidgetItem* cell = item(row, column);
      const QRect area = visualRect(model()->index(row, column));
      if (cell == nullptr || !area.isValid()) {
        continue;
      }
      const std::optional<DecimalAlignDelegate::Placement> place = m_numbers->placement(
          cell->text(), column, font(), area.width(), Qt::Alignment::fromInt(cell->textAlignment()));
      if (place) {
        points.push_back(viewport()->mapTo(this, QPoint(area.left() + place->axisX, area.center().y())));
      }
    }
    return points;
  }

  void setTable(const NoteTable& table) {
    m_numbers->setColumns({});
    clear();
    int columns = static_cast<int>(table.columns.size());
    for (const NoteTable::Line& line : table.lines) {
      columns = std::max(columns, static_cast<int>(line.cells.size()));
    }
    setColumnCount(columns);
    setRowCount(static_cast<int>(table.lines.size()));
    horizontalHeader()->setVisible(!table.columns.isEmpty());
    if (!table.columns.isEmpty()) {
      setHorizontalHeaderLabels(table.columns);
    }
    // One column of values takes the panel's width.
    horizontalHeader()->setStretchLastSection(columns == 1);
    verticalHeader()->setDefaultSectionSize(fontMetrics().height() + 6);
    for (int row = 0; row < rowCount(); ++row) {
      const NoteTable::Line& line = table.lines[static_cast<std::size_t>(row)];
      auto* name = new QTableWidgetItem(line.name);
      if (line.marked) {
        QFont bold = font();
        bold.setBold(true);
        name->setFont(bold);
      }
      name->setToolTip(line.tooltip);
      setVerticalHeaderItem(row, name);
      for (int column = 0; column < columns; ++column) {
        auto* cell = new QTableWidgetItem(line.cells.value(column));
        cell->setTextAlignment(Qt::AlignRight | Qt::AlignVCenter);
        cell->setToolTip(line.tooltip);
        setItem(row, column, cell);
      }
    }
    if (table.decimalAxis) {
      std::vector<int> numbers(static_cast<std::size_t>(columns));
      std::iota(numbers.begin(), numbers.end(), 0);
      m_numbers->setColumns(std::move(numbers));
      // As wide as the blocks now measured.
      horizontalHeader()->resizeSections(QHeaderView::ResizeToContents);
    }
    setAccessibleName(tableLog(table));
    updateGeometry();
    tell(-1);
  }

  QSize sizeHint() const override { return QSize(uiRoomSize(240), wantedHeight()); }
  QSize minimumSizeHint() const override { return QSize(uiRoomSize(140), wantedHeight()); }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == viewport() || watched == verticalHeader()->viewport()) {
      if (event->type() == QEvent::MouseMove) {
        tell(verticalHeader()->logicalIndexAt(qRound(static_cast<QMouseEvent*>(event)->position().y())));
      } else if (event->type() == QEvent::Leave) {
        tell(-1);
      }
      return false;
    }
    return QTableWidget::eventFilter(watched, event);
  }

  void focusOutEvent(QFocusEvent* event) override {
    QTableWidget::focusOutEvent(event);
    tell(-1);
  }

private:
  void tell(int line) {
    if (line == m_line) {
      return;
    }
    m_line = line;
    if (onLine) {
      onLine(line);
    }
  }

  TableNumbers* m_numbers = nullptr;
  int m_line = -1;
  static constexpr int kMostLines = 14;
  int wantedHeight() const {
    const int lines = std::min(rowCount(), kMostLines);
    const int header = horizontalHeader()->isVisibleTo(this) ? horizontalHeader()->sizeHint().height() : 0;
    // Room for the scroll bar where there are several columns.
    const int bar = columnCount() > 1 ? horizontalScrollBar()->sizeHint().height() : 0;
    return header + lines * verticalHeader()->defaultSectionSize() + bar + 2 * frameWidth();
  }
};

} // namespace

NoteRow::NoteRow(QWidget* parent) : QWidget(parent) {
  // Moves over the row reach it (hovered, mitcad#1643).
  setMouseTracking(true);
  auto* column = new QVBoxLayout(this);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(2);
  // The text and the icon buttons on a line, the text buttons under it.
  m_textRow = new QHBoxLayout;
  m_textRow->setContentsMargins(0, 0, 0, 0);
  m_textRow->setSpacing(4);
  m_label = new NoteText;
  m_label->setObjectName(QStringLiteral("note_text"));
  m_label->setWordWrap(true);
  m_label->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_textRow->addWidget(m_label, 1);
  column->addLayout(m_textRow);
  // A notice under the text's line (mitcad#1062), hidden without one.
  m_noticeLabel = new QLabel;
  m_noticeLabel->setObjectName(QStringLiteral("note_notice"));
  m_noticeLabel->setWordWrap(true);
  m_noticeLabel->setTextFormat(Qt::RichText);
  m_noticeLabel->setTextInteractionFlags(Qt::TextSelectableByMouse);
  m_noticeLabel->hide();
  column->addWidget(m_noticeLabel);
  // A table under the notice (mitcad#6123), hidden without one.
  auto* tableView = new TableView;
  tableView->onLine = [this](int line) { emit tableLineHovered(line); };
  m_tableView = tableView;
  m_tableView->hide();
  column->addWidget(m_tableView);
  // A chart under the notice (mitcad#3354), hidden without one.
  m_chartView = new ChartView;
  m_chartView->hide();
  column->addWidget(m_chartView);
  // A figure under the chart (mitcad#6571), hidden without one.
  m_figureView = new FigureView;
  m_figureView->hide();
  column->addWidget(m_figureView);
  // The text buttons in lines of their own, hidden without any: no gap
  // under a note that has none (mitcad#655). A button that does not fit
  // beside the one before it starts a new line (mitcad#7196).
  m_buttonsWidget = new QWidget;
  new FlowLayout(m_buttonsWidget, kButtonGap);
  m_buttonsWidget->hide();
  column->addWidget(m_buttonsWidget);
  // Links without a button before them, each on a row of its own under
  // the buttons (mitcad#655: 3D Print's own settings of bodies).
  m_links = new QVBoxLayout;
  m_links->setContentsMargins(0, 0, 0, 0);
  m_links->setSpacing(0);
  column->addLayout(m_links);
}

bool NoteRow::setNote(const QString& text, const QStringList& actions, const QStringList& icons, bool oneLine,
                      const QString& notice, NoticeLevel level) {
  if (text == m_text && actions == m_actions && icons == m_icons && oneLine == m_oneLine && notice == m_notice &&
      level == m_noticeLevel) {
    return false;
  }
  if (notice != m_notice || level != m_noticeLevel) {
    m_notice = notice;
    m_noticeLevel = level;
    // As the panel's message (docs/ui-conventions.md): an error or a
    // warning in the level's box with its icon and word; else plain grey.
    if (isProblem(level)) {
      // Both colours follow the palette (mitcad#1152).
      const QString format = QStringLiteral("QLabel { color: %1; background: %2; border-radius: 6px; "
                                            "padding: 4px 6px; }");
      if (level == NoticeLevel::Error) {
        setErrorStyleSheet(m_noticeLabel, format, ColorRole::ErrorFill);
      } else {
        setWarningStyleSheet(m_noticeLabel, format, ColorRole::WarningFill);
      }
      QString shown = notice.toHtmlEscaped();
      shown.replace(QLatin1Char('\n'), QStringLiteral("<br>"));
      m_noticeLabel->setText(
          QStringLiteral("%1&nbsp;<b>%2:</b> %3").arg(noticeIconHtml(level), noticeLevelWord(level), shown));
    } else {
      setRoleStyleSheet(m_noticeLabel, quietTextRole(),
                        QStringLiteral("QLabel { color: %1; background: transparent; }"));
      m_noticeLabel->setText(notice.toHtmlEscaped());
    }
    m_noticeLabel->setProperty("noticeLevel", noticeLevelName(level));
    m_noticeLabel->setAccessibleName(noticeLevelText(level, notice));
    m_noticeLabel->setVisible(!notice.isEmpty());
  }
  m_text = text;
  if (oneLine != m_oneLine) {
    m_oneLine = oneLine;
    static_cast<NoteText*>(m_label)->setOneLine(oneLine);
  }
  m_label->setText(text);
  m_label->setVisible(!text.isEmpty());
  if (actions != m_actions || icons != m_icons) {
    m_actions = actions;
    m_icons = icons;
    for (QPushButton* button : m_buttons) {
      button->hide();
      button->deleteLater();
    }
    m_buttons.clear();
    bool below = false;
    for (int i = 0; i < actions.size(); ++i) {
      const QString icon = icons.value(i);
      QPushButton* button = icon == linkActionIcon() ? new LinkButton : new QPushButton;
      button->setAutoDefault(false);
      button->setFocusPolicy(Qt::NoFocus);
      button->setObjectName(QStringLiteral("note_action_%1").arg(i));
      connect(button, &QPushButton::clicked, this, [this, i] { emit actionClicked(i); });
      if (icon.isEmpty() || icon == linkActionIcon()) {
        button->setToolTip(m_actionTooltip);
      }
      if (icon == linkActionIcon()) {
        // A link on a row of its own under the buttons, the note's width
        // (mitcad#655: 3D Print's import line under Import from Slicer…,
        // opening Details; Assign materials…).
        button->setText(actions.at(i));
        m_links->addWidget(button);
      } else if (icon.isEmpty()) {
        button->setText(actions.at(i));
        // Never clipped: as wide as its text.
        button->setMinimumWidth(button->sizeHint().width());
        m_buttonsWidget->layout()->addWidget(button);
        below = true;
      } else {
        // A small icon on the text's line, the action its tooltip.
        button->setIcon(themeIcon(icon));
        button->setIconSize(iconSizeIn(this, 16, 16)); // a panel's note at its size (mitcad#7665)
        button->setFlat(true);
        button->setToolTip(actions.at(i));
        button->setAccessibleName(actions.at(i));
        m_textRow->addWidget(button, 0, Qt::AlignTop);
      }
      m_buttons.push_back(button);
    }
    m_buttonsWidget->setVisible(below);
  }
  return true;
}

void NoteRow::setBesideLabelIn(QFormLayout* form) {
  m_labelForm = form;
  updateGeometry();
}

int NoteRow::buttonLineWidth() const {
  if (m_buttonsWidget->isHidden()) {
    return 0;
  }
  int width = 0;
  const QLayout* buttons = m_buttonsWidget->layout();
  for (int i = 0; i < buttons->count(); ++i) {
    if (const QLayoutItem* item = buttons->itemAt(i); !item->isEmpty()) {
      width += (width > 0 ? kButtonGap : 0) + item->sizeHint().width();
    }
  }
  return width;
}

QSize NoteRow::sizeHint() const { return QWidget::sizeHint().expandedTo(QSize(buttonLineWidth(), 0)); }

QSize NoteRow::minimumSizeHint() const {
  QSize size = QWidget::minimumSizeHint();
  if (m_labelForm != nullptr && m_labelForm->rowWrapPolicy() == QFormLayout::WrapLongRows) {
    // The form's spacing too: it tests a field's least width against its own
    // width without it (IconFlowLayout, CommandPanel.cpp).
    if (const int line = buttonLineWidth(); line > 0) {
      size = size.expandedTo(QSize(line + std::max(0, m_labelForm->horizontalSpacing()), 0));
    }
  }
  return size;
}

void NoteRow::setUnavailable(const QList<int>& actions) {
  for (std::size_t i = 0; i < m_buttons.size(); ++i) {
    const bool on = !actions.contains(static_cast<int>(i));
    if (m_buttons[i]->isEnabled() != on) {
      m_buttons[i]->setEnabled(on);
    }
  }
}

bool NoteRow::setChart(const NoteChart& chart) {
  if (chart == m_chart) {
    return false;
  }
  m_chart = chart;
  static_cast<ChartView*>(m_chartView)->setChart(chart);
  m_chartView->setVisible(!chart.isEmpty());
  return true;
}

QImage noteChartImage(const NoteChart& chart, int width, double ratio) {
  ChartView view;
  view.setPalette(themePalette(false));
  view.setChart(chart);
  // Twice as high as in a panel, whose curves are drawn small.
  view.resize(width, view.sizeHint().height() + uiRoomSize(170));
  QImage image(view.size() * ratio, QImage::Format_ARGB32_Premultiplied);
  image.setDevicePixelRatio(ratio);
  image.fill(Qt::white);
  view.render(&image, QPoint(), QRegion(), QWidget::DrawChildren);
  return image;
}

bool NoteRow::setFigure(const NoteFigure& figure) {
  if (figure == m_figure) {
    return false;
  }
  m_figure = figure;
  static_cast<FigureView*>(m_figureView)->setFigure(figure);
  m_figureView->setVisible(!figure.isEmpty());
  return true;
}

bool NoteRow::setTable(const NoteTable& table) {
  if (table == m_table) {
    return false;
  }
  m_table = table;
  static_cast<TableView*>(m_tableView)->setTable(table);
  m_tableView->setVisible(!table.isEmpty());
  return true;
}

std::vector<QPoint> NoteRow::tableDecimalAxis(int column) const {
  std::vector<QPoint> points = static_cast<const TableView*>(m_tableView)->decimalAxis(column);
  for (QPoint& point : points) {
    point = m_tableView->mapTo(this, point);
  }
  return points;
}

NoteRow::~NoteRow() {
  // The table outlives this part of the row: nothing is told any more.
  static_cast<TableView*>(m_tableView)->onLine = nullptr;
}

QPoint NoteRow::tableLineCenter(int line) const {
  const auto* view = static_cast<const TableView*>(m_tableView);
  const QPoint at = view->isVisibleTo(this) ? view->lineCenter(line) : QPoint();
  return at.isNull() ? at : view->mapTo(this, at);
}

// The pointer over the row: by its entering or by a move over it (the row
// tracks the mouse, so that a move over its label or buttons reaches it,
// as the panel's message does), until it leaves.
void NoteRow::enterEvent(QEnterEvent* event) {
  QWidget::enterEvent(event);
  setHovered(true);
}

void NoteRow::mouseMoveEvent(QMouseEvent* event) {
  QWidget::mouseMoveEvent(event);
  setHovered(true);
}

void NoteRow::leaveEvent(QEvent* event) {
  QWidget::leaveEvent(event);
  setHovered(false);
}

void NoteRow::endHover() {
  static_cast<TableView*>(m_tableView)->endLine();
  setHovered(false);
}

void NoteRow::setHovered(bool on) {
  if (on == m_hovered) {
    return;
  }
  m_hovered = on;
  emit hovered(on);
}

} // namespace mitcad
