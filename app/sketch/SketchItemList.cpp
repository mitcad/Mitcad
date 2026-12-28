// SPDX-License-Identifier: MIT
#include "SketchItemList.hpp"

#include <QAction>
#include <QApplication>
#include <QContextMenuEvent>
#include <QCursor>
#include <QDebug>
#include <QEvent>
#include <QFont>
#include <QFontMetrics>
#include <QFrame>
#include <QGuiApplication>
#include <QJsonObject>
#include <QKeyEvent>
#include <QLabel>
#include <QListWidgetItem>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPixmap>
#include <QResizeEvent>
#include <QScreen>
#include <QScrollBar>
#include <QSet>
#include <QStringList>
#include <QStyle>
#include <QStyledItemDelegate>
#include <QStyleOptionViewItem>
#include <QVBoxLayout>
#include <QWindow>
#include <QtLogging>

#include <algorithm>
#include <cstddef>
#include <functional>
#include <memory>
#include <utility>
#include <vector>

#include "../browser/FeatureStatus.hpp"
#include "../browser/TimelinePresentation.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/Selection.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../OcctViewer.hpp"
#include "ProjectionIcons.hpp"
#include "SketchController.hpp"
#include "SketchOverlay.hpp"
#include "SketchPickList.hpp"
#include "SketchTool.hpp"

namespace mitcad::sketch {

namespace {

constexpr int kKeyRole = Qt::UserRole;
constexpr int kItemsRole = Qt::UserRole + 1;
// A cell whose icon is drawn in its disabled colours (a step of inactive
// items, mitcad#1763).
constexpr int kDimmedRole = Qt::UserRole + 2;
// The step's kind (`rectangular_pattern`, ...; empty for an item alone),
// which tells a pattern's step (mitcad#2089) and an Equal Spacing step
// (mitcad#2099).
constexpr int kKindRole = Qt::UserRole + 3;
// The hover list's rows: no more in sight at once, the rest scroll.
constexpr int kMostRows = 12;
// A step of more items gets its rows' words only when its hover list shows
// them (mitcad#5495).
constexpr qsizetype kRowsAtOnce = 500;
// How long the hover list waits for the pointer to come over it after
// leaving its cell.
constexpr int kHideMs = 400;
// The gap between a cell and its hover list (mitcad#5801: right above it).
constexpr int kListGap = 4;

// Hears the application's pointer moves on its widgets, wherever the
// pointer is (the hover list's gap lies on the panel around the cells or
// on another panel), and hands on their places on the screen; installed
// on the application only while the hover list is open (mitcad#5801).
class PointerWatch : public QObject {
public:
  using Moved = std::function<void(const QPoint& global)>;

  PointerWatch(QObject* parent, Moved moved) : QObject(parent), m_moved(std::move(moved)) {}

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::MouseMove && watched->isWidgetType()) {
      m_moved(static_cast<QMouseEvent*>(event)->globalPosition().toPoint());
    } else if (event->type() == QEvent::Leave && watched->isWidgetType() &&
               static_cast<QWidget*>(watched)->isWindow()) {
      // Out of a window, where no move tells where it went (off the gap
      // straight out of the window): the system's pointer.
      m_moved(QCursor::pos());
    }
    return QObject::eventFilter(watched, event);
  }

private:
  Moved m_moved;
};

// Where a cell's icon is: in the middle of its cell, both ways
// (mitcad#1760). The delegate paints it there and logPlaces logs it.
QRect iconRect(const QRect& cell, const QSize& icon) {
  return {cell.left() + (cell.width() - icon.width()) / 2, cell.top() + (cell.height() - icon.height()) / 2,
          icon.width(), icon.height()};
}

// A selected cell as the timeline draws one (TimelineWidget's stripColors):
// a tint of the accent colour and its ring, which the icon in its own
// colours stays readable on (mitcad#1763; the style's full accent fill and
// its selected icon mode left the icon nearly invisible).
timeline::CellLook selectedLook(const QPalette& palette) {
  const QColor accent = accentColor(palette);
  QColor fill = accent;
  if (chromeStyle() == ChromeStyle::Floating) {
    fill.setAlphaF(0.24f);
  } else {
    fill.setAlphaF(isDarkPalette(palette) ? 0.30f : 0.18f);
  }
  timeline::CellLook look;
  look.fill = fill;
  look.outerRing = accent;
  return look;
}

// How CellDelegate draws a cell, in the words logged for it: "selected",
// "dimmed", both or "plain", then its icon's colours ("icon normal", or
// "icon disabled" for a dimmed cell or a disabled one).
QString cellLook(bool selected, bool dimmed, bool enabled) {
  QStringList look;
  if (selected) {
    look << QStringLiteral("selected");
  }
  if (dimmed) {
    look << QStringLiteral("dimmed");
  }
  if (look.isEmpty()) {
    look << QStringLiteral("plain");
  }
  look << ((dimmed || !enabled) ? QStringLiteral("icon disabled") : QStringLiteral("icon normal"));
  return look.join(QStringLiteral(", "));
}

// Paints a cell: the style's background (hover, focus) over the whole
// cell, the selection as the timeline's, and the icon in its middle in its
// own colours (a dimmed cell's icon was made in its disabled colours,
// badgedIcon). The list's default left-aligned decoration put it off the
// cell's middle. `painted` hears how each cell was drawn.
class CellDelegate : public QStyledItemDelegate {
public:
  using Painted = std::function<void(const QString& key, const QString& look)>;

  CellDelegate(QObject* parent, Painted painted) : QStyledItemDelegate(parent), m_painted(std::move(painted)) {}

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QStyleOptionViewItem cell(option);
    initStyleOption(&cell, index);
    const QIcon icon = cell.icon;
    const QSize size = cell.decorationSize;
    const bool selected = cell.state.testFlag(QStyle::State_Selected);
    const bool dimmed = index.data(kDimmedRole).toBool();
    cell.icon = QIcon();
    cell.text.clear();
    cell.features &= ~QStyleOptionViewItem::HasDecoration;
    cell.state &= ~QStyle::State_Selected;
    QStyle* style = cell.widget != nullptr ? cell.widget->style() : QApplication::style();
    style->drawControl(QStyle::CE_ItemViewItem, &cell, painter, cell.widget);
    if (selected) {
      timeline::paintCellFrame(*painter, QRectF(option.rect), selectedLook(cell.palette));
    }
    // Never the selected mode: the icon keeps its colours on the tint.
    const QIcon::Mode mode = cell.state.testFlag(QStyle::State_Enabled) ? QIcon::Normal : QIcon::Disabled;
    icon.paint(painter, iconRect(option.rect, size), Qt::AlignCenter, mode, QIcon::Off);
    if (m_painted) {
      m_painted(index.data(kKeyRole).toString(), cellLook(selected, dimmed, mode == QIcon::Normal));
    }
  }

private:
  Painted m_painted;
};

// The hover list's rows: a selected row's icon in its own colours, not the
// style's selected mode, which tints it into the selection's fill
// (mitcad#1763).
class RowDelegate : public QStyledItemDelegate {
public:
  using QStyledItemDelegate::QStyledItemDelegate;

protected:
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    QStyledItemDelegate::initStyleOption(option, index);
    if (option->state.testFlag(QStyle::State_Selected) && !option->icon.isNull()) {
      const qreal ratio = option->widget != nullptr ? option->widget->devicePixelRatioF() : qApp->devicePixelRatio();
      QIcon normal;
      normal.addPixmap(option->icon.pixmap(option->decorationSize, ratio, QIcon::Normal), QIcon::Selected);
      option->icon = normal;
    }
  }
};

// The worse of two levels: an error over a warning over information.
int rank(NoticeLevel level) {
  switch (level) {
  case NoticeLevel::Error:
    return 3;
  case NoticeLevel::Warning:
    return 2;
  case NoticeLevel::Information:
    return 1;
  default:
    return 0;
  }
}

// A curve's kind in words and its icon: the drawing tool's.
QString curveKind(const CurveData& curve) {
  if (curve.isLine()) {
    return curve.centerline ? SketchItemList::tr("Centerline") : SketchItemList::tr("Line");
  }
  if (curve.isCircle()) {
    return SketchItemList::tr("Circle");
  }
  if (curve.isArc()) {
    return SketchItemList::tr("Arc");
  }
  if (curve.type == QStringLiteral("ellipse")) {
    return SketchItemList::tr("Ellipse");
  }
  if (curve.type == QStringLiteral("elliptical_arc")) {
    return SketchItemList::tr("Elliptical Arc");
  }
  if (curve.type == QStringLiteral("fitted_spline")) {
    return SketchItemList::tr("Fit Point Spline");
  }
  if (curve.type == QStringLiteral("spline")) {
    return SketchItemList::tr("Control Point Spline");
  }
  if (curve.isConic()) {
    return SketchItemList::tr("Conic");
  }
  return SketchItemList::tr("Curve");
}

QString curveIcon(const CurveData& curve) {
  if (curve.isLine()) {
    return curve.centerline ? QStringLiteral("centerline") : QStringLiteral("line");
  }
  if (curve.isCircle()) {
    return QStringLiteral("circle");
  }
  if (curve.isArc()) {
    return QStringLiteral("arc-3pt");
  }
  if (curve.isEllipse()) {
    return QStringLiteral("ellipse");
  }
  if (curve.type == QStringLiteral("spline")) {
    return QStringLiteral("spline-control");
  }
  if (curve.isConic()) {
    return QStringLiteral("conic");
  }
  return QStringLiteral("spline-fit");
}

// A constraint's icon: its constraint command's.
QString constraintIcon(const QString& type) {
  // On a spline handle or a control polygon segment (mitcad#6573).
  for (const QString& on : {QStringLiteral("handle_"), QStringLiteral("segment_")}) {
    if (type.startsWith(on)) {
      return constraintIcon(type.mid(on.size()));
    }
  }
  if (type == QStringLiteral("horizontal") || type == QStringLiteral("vertical") ||
      type == QStringLiteral("horizontal_points") || type == QStringLiteral("vertical_points")) {
    return QStringLiteral("horizontal-vertical");
  }
  if (type == QStringLiteral("symmetric")) {
    return QStringLiteral("symmetry");
  }
  if (type == QStringLiteral("smooth")) {
    return QStringLiteral("curvature");
  }
  if (type == QStringLiteral("equal_spacing")) {
    return QStringLiteral("equal-spacing");
  }
  static const QSet<QString> own = {QStringLiteral("coincident"),    QStringLiteral("parallel"),
                                    QStringLiteral("perpendicular"), QStringLiteral("tangent"),
                                    QStringLiteral("equal"),         QStringLiteral("concentric"),
                                    QStringLiteral("collinear"),     QStringLiteral("midpoint")};
  return own.contains(type) ? type : QStringLiteral("constraint");
}

// The words after a curve's or a point's kind.
QString flagsText(bool construction, bool reference) {
  QStringList flags;
  if (reference) {
    flags << SketchItemList::tr("projected");
  }
  if (construction) {
    flags << SketchItemList::tr("construction");
  }
  return flags.join(QStringLiteral(", "));
}

} // namespace

QString curveWords(const CurveData& curve, bool projected) {
  const QString kind = curveKind(curve);
  const QString flags = flagsText(curve.construction, projected);
  return flags.isEmpty() ? kind : SketchItemList::tr("%1 (%2)").arg(kind, flags);
}

QString pointWords(const SketchModel& model, const PointData& point, bool projected) {
  QString kind = SketchItemList::tr("Point");
  bool center = false;
  if (point.id == model.originPoint()) {
    kind = SketchItemList::tr("Origin");
  } else if (const CurveData* owner = pointOwner(model, point.id, &center)) {
    //: A sketch point in the pick list: %1 is the curve's kind ("Line", "Arc").
    kind = center ? SketchItemList::tr("%1 center").arg(curveKind(*owner))
                  : SketchItemList::tr("%1 end").arg(curveKind(*owner));
  }
  const QString flags = flagsText(point.construction, projected);
  return flags.isEmpty() ? kind : SketchItemList::tr("%1 (%2)").arg(kind, flags);
}

SketchItemList::SketchItemList(SketchController& controller, QWidget* parent, Mode mode)
    : QListWidget(parent), m_c(controller), m_mode(mode), m_previewModel(std::make_unique<SketchModel>()) {
  setObjectName(mode == Mode::Preview ? QStringLiteral("sketchStepsPreviewList") : QStringLiteral("sketchItemList"));
  setAccessibleName(tr("Sketch steps"));
  // Cells left to right in the order they were made, onto the next line
  // when the panel is full, scrolling down for more.
  setViewMode(QListView::ListMode);
  setFlow(QListView::LeftToRight);
  setWrapping(true);
  setResizeMode(QListView::Adjust);
  setUniformItemSizes(true);
  setIconSize(uiIconSize(timeline::icon, timeline::icon));
  setGridSize(uiIconSize(timeline::cell, timeline::cell));
  setItemDelegate(new CellDelegate(this, [this](const QString& key, const QString& look) { logLook(key, look); }));
  setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  // The view's selection is the one selection: the cells only show it, so
  // a click or a key never changes them by itself.
  setSelectionMode(QAbstractItemView::ExtendedSelection);
  setEditTriggers(QAbstractItemView::NoEditTriggers);
  setDragEnabled(false);
  setMouseTracking(true);
  viewport()->setMouseTracking(true);
  setFocusPolicy(Qt::ClickFocus);
  setFrameShape(QFrame::NoFrame);
  // The panel's own background shows through, as under the timeline.
  viewport()->setAutoFillBackground(false);
  m_hideTimer.setSingleShot(true);
  m_hideTimer.setInterval(kHideMs);
  connect(&m_hideTimer, &QTimer::timeout, this, [this] {
    if (m_inCell || m_inHoverList) {
      return;
    }
    // The pointer resting in the gap between the cell and its list keeps
    // the list, however long it rests (mitcad#5801); its move off the gap
    // starts the wait again (pointerMoved). Not started again here: the
    // UI tests' sync waits while the timer runs.
    if (m_pointerKnown && onHoverPath(m_pointer)) {
      return;
    }
    hideHoverList();
  });
  TestSync::watch(&m_hideTimer);
  m_pointerWatch = new PointerWatch(this, [this](const QPoint& global) { pointerMoved(global); });
  if (mode == Mode::Preview) {
    // A sketch that is not edited (mitcad#5214): its cells from its own
    // model (showPreview), for reading only; no keyboard.
    setFocusPolicy(Qt::NoFocus);
  } else {
    connect(&m_c, &SketchController::changed, this, &SketchItemList::rebuild);
    connect(&m_c, &SketchController::viewRefreshed, this, &SketchItemList::showSelection);
  }
  connect(verticalScrollBar(), &QScrollBar::valueChanged, this, [this] {
    hideHoverList();
    schedulePlaces();
  });
  // Its places are logged again when it moves in the window.
  new PlaceWatcher(this, [this] { logPlaces(); });
}

SketchItemList::~SketchItemList() {
  // The hover list lives in the window, which outlives the list.
  if (m_hover) {
    m_hover->deleteLater();
  }
}

// One row of cells high (mitcad#1760): the list has no marker, so none of
// the timeline strip's band above its cells. The list shares the
// timeline's place in a stack; MainWindow::updateTimelinePlace lets only the
// page in sight size it, so the place is this high in sketch mode and the
// timeline's height outside it.
QSize SketchItemList::sizeHint() const {
  const int cell = gridSize().height();
  return {gridSize().width() * 16, cell};
}

QSize SketchItemList::minimumSizeHint() const {
  const int cell = gridSize().height();
  return {gridSize().width() * 4, cell};
}

void SketchItemList::resizeEvent(QResizeEvent* event) {
  // The rows that fit in the middle of the list's height, the rest of it
  // even above and below them: a place taller than a row (a docked panel
  // made taller) keeps the icons in the middle of the bar, as a cell keeps
  // its icon in its middle.
  const int cell = std::max(1, gridSize().height());
  const int rows = std::max(1, height() / cell);
  const int spare = std::max(0, height() - rows * cell);
  setViewportMargins(0, spare / 2, 0, spare - spare / 2);
  QListWidget::resizeEvent(event);
  schedulePlaces();
}

NoticeLevel SketchItemList::markOf(const QString& id, QString& why) const {
  const SketchModel& model = shownModel();
  if (m_shownConflicts.contains(id)) {
    why = tr("Conflicts with other constraints or dimensions");
    return NoticeLevel::Error;
  }
  // Redundant in part only (mitcad#1992): it still takes freedom away.
  if (model.partlyRedundant.contains(id)) {
    why = tr("Partly repeats the other constraints and dimensions; it still removes %n degree(s) of freedom",
             nullptr, model.partlyRedundant.value(id));
    return NoticeLevel::Information;
  }
  if (model.redundant.contains(id)) {
    why = tr("Follows from the other constraints and dimensions");
    return NoticeLevel::Warning;
  }
  QStringList warnings;
  for (std::size_t i = 0; i < model.warningEntities.size(); ++i) {
    if (model.warningEntities[i].contains(id) && static_cast<qsizetype>(i) < model.warnings.size()) {
      warnings << model.warnings.at(static_cast<qsizetype>(i));
    }
  }
  if (!warnings.isEmpty()) {
    why = warnings.join(QLatin1Char('\n'));
    return NoticeLevel::Warning;
  }
  if (model.unmetInactive.contains(id)) {
    why = tr("Not met by the geometry: activating it moves it");
    return NoticeLevel::Information;
  }
  return NoticeLevel::Hint;
}

QIcon SketchItemList::badgedIcon(const QString& name, NoticeLevel level, int count, const QSize& size,
                                 bool dimmed) const {
  const QIcon icon = themeIcon(name);
  const bool badge = isProblem(level) || level == NoticeLevel::Information;
  if (!badge && count < 2 && !dimmed) {
    return icon;
  }
  const qreal ratio = devicePixelRatioF();
  QPixmap pixmap(QSize(qRound(size.width() * ratio), qRound(size.height() * ratio)));
  pixmap.setDevicePixelRatio(ratio);
  pixmap.fill(Qt::transparent);
  QPainter painter(&pixmap);
  painter.setRenderHint(QPainter::Antialiasing);
  // Dimmed: the disabled colours at their opacity (themeIcon), under a
  // badge and a count in full colour. A colour of their own (setForeground)
  // does nothing for a cell that shows its icon only (mitcad#1763).
  icon.paint(&painter, QRect(QPoint(0, 0), size), Qt::AlignCenter, dimmed ? QIcon::Disabled : QIcon::Normal,
             QIcon::Off);
  if (badge) {
    const qreal side = size.width() * 0.5;
    paintNoticeBadge(painter, QRectF(size.width() - side, 0.0, side, side), level, palette().color(QPalette::Base));
  }
  if (count > 1) {
    // The count over the bottom right corner, in a pill of the selection's
    // colour.
    const QString text = count > 99 ? QStringLiteral("99+") : QString::number(count);
    QFont small = font();
    small.setBold(true);
    small.setPixelSize(std::max(7, qRound(size.height() * 0.42)));
    painter.setFont(small);
    const QFontMetrics metrics(small);
    const qreal height = metrics.height();
    const qreal width = std::max(height, static_cast<qreal>(metrics.horizontalAdvance(text)) + 4.0);
    const QRectF pill(size.width() - width, size.height() - height, width, height);
    painter.setPen(Qt::NoPen);
    painter.setBrush(palette().color(QPalette::Highlight));
    painter.drawRoundedRect(pill, height / 2.0, height / 2.0);
    painter.setPen(palette().color(QPalette::HighlightedText));
    painter.drawText(pill, Qt::AlignCenter, text);
  }
  painter.end();
  return QIcon(pixmap);
}

SketchItemList::ItemRow SketchItemList::pointRow(const PointData& point, const QString& originPoint) const {
  ItemRow row;
  row.id = point.id;
  row.icon = QStringLiteral("point");
  const bool origin = point.id == originPoint;
  row.text = origin ? tr("Origin") : tr("Point");
  const QString flags = flagsText(point.construction, point.reference);
  if (!flags.isEmpty()) {
    row.text = tr("%1 (%2)").arg(row.text, flags);
  }
  row.logged = QStringLiteral("%1 %2").arg(point.id, origin ? QStringLiteral("origin") : QStringLiteral("point"));
  if (point.construction) {
    row.logged += QStringLiteral(" construction");
  }
  return row;
}

SketchItemList::ItemRow SketchItemList::curveRow(const CurveData& curve) const {
  ItemRow row;
  row.id = curve.id;
  row.icon = curveIcon(curve);
  if (curve.axis == QStringLiteral("x")) {
    row.text = tr("X axis");
  } else if (curve.axis == QStringLiteral("y")) {
    row.text = tr("Y axis");
  } else {
    row.text = curveWords(curve, curve.reference);
  }
  row.logged = QStringLiteral("%1 %2").arg(curve.id, curve.type);
  if (curve.construction) {
    row.logged += QStringLiteral(" construction");
  }
  if (curve.centerline) {
    row.logged += QStringLiteral(" centerline");
  }
  return row;
}

SketchItemList::ItemRow SketchItemList::constraintRow(const ConstraintData& constraint) const {
  ItemRow row;
  row.id = constraint.id;
  row.icon = constraintIcon(constraint.type);
  row.text = constraintName(constraint.type);
  const QString inactive = SketchOverlay::inactiveTooltip(constraint.active, constraint.inactiveReason);
  if (!inactive.isEmpty()) {
    row.why = inactive;
  }
  row.dimmed = !constraint.active;
  row.logged = QStringLiteral("%1 %2").arg(constraint.id, constraint.type);
  if (!constraint.active) {
    row.logged += QStringLiteral(" inactive");
  }
  return row;
}

SketchItemList::ItemRow SketchItemList::dimensionRow(const DimensionData& dimension) const {
  ItemRow row;
  row.id = dimension.id;
  row.icon = QStringLiteral("dimension");
  // The value as the view shows it: R, Ø, fx:, the name, parentheses when
  // driven.
  const QString value = m_c.overlay().dimensionText(dimension);
  row.text = tr("Dimension %1").arg(value);
  const QString inactive = SketchOverlay::inactiveTooltip(dimension.active, dimension.inactiveReason);
  if (!inactive.isEmpty()) {
    row.why = inactive;
  }
  row.dimmed = !dimension.active;
  row.logged = QStringLiteral("%1 %2 %3").arg(dimension.id, dimension.type, value);
  if (!dimension.active) {
    row.logged += QStringLiteral(" inactive");
  }
  return row;
}

bool SketchItemList::itemRow(const QString& id, const QString& origin, ItemRow& row) const {
  const SketchModel& model = shownModel();
  if (const PointData* point = model.point(id)) {
    row = pointRow(*point, origin);
  } else if (const CurveData* curve = model.curve(id)) {
    row = curveRow(*curve);
  } else if (const ConstraintData* constraint = model.constraint(id)) {
    row = constraintRow(*constraint);
  } else if (const DimensionData* dimension = model.dimension(id)) {
    row = dimensionRow(*dimension);
  } else if (model.text(id) != nullptr) {
    // A text (mitcad#1750): what it is, not what it says.
    row = ItemRow();
    row.id = id;
    row.icon = QStringLiteral("text");
    row.text = tr("Text");
    row.logged = QStringLiteral("%1 text").arg(id);
  } else {
    return false;
  }
  // The inactive one's words stay unless a notice says more.
  QString why;
  row.level = markOf(id, why);
  if (row.level != NoticeLevel::Hint) {
    row.why = row.why.isEmpty() ? noticeLevelText(row.level, why)
                                : row.why + QLatin1Char('\n') + noticeLevelText(row.level, why);
    row.logged += QStringLiteral(" [%1]").arg(noticeLevelName(row.level));
  }
  return true;
}

bool SketchItemList::hasItem(const QString& id, bool& dimmed) const {
  const SketchModel& model = shownModel();
  dimmed = false;
  if (model.point(id) != nullptr || model.curve(id) != nullptr) {
    return true;
  }
  if (const ConstraintData* constraint = model.constraint(id)) {
    dimmed = !constraint->active;
    return true;
  }
  if (const DimensionData* dimension = model.dimension(id)) {
    dimmed = !dimension->active;
    return true;
  }
  return model.text(id) != nullptr;
}

std::vector<SketchItemList::ItemRow> SketchItemList::rowsOf(const Cell& cell) const {
  if (cell.items.size() == static_cast<std::size_t>(cell.ids.size())) {
    return cell.items;
  }
  const QString origin = shownModel().originPoint();
  std::vector<ItemRow> rows;
  rows.reserve(static_cast<std::size_t>(cell.ids.size()));
  for (const QString& id : cell.ids) {
    ItemRow row;
    if (itemRow(id, origin, row)) {
      // As cells() makes a small step's rows.
      if (cell.changed.contains(id)) {
        row.text = tr("Changed: %1").arg(row.text);
        row.logged += QStringLiteral(" changed");
      }
      rows.push_back(std::move(row));
    }
  }
  return rows;
}

void SketchItemList::describeStep(const QString& kind, Cell& cell) const {
  const SketchModel& model = shownModel();
  // The first curve and constraint the step made, for the kinds whose
  // name or icon depends on them; looked for only then (mitcad#5495: a
  // drawing's step of 50192 curves and points went through all of them).
  const bool curveNamed = kind == QStringLiteral("add_line") || kind == QStringLiteral("spline");
  const bool constraintNamed = kind == QStringLiteral("add_constraint");
  const CurveData* firstCurve = nullptr;
  const ConstraintData* firstConstraint = nullptr;
  for (const QString& id : cell.ids) {
    if (curveNamed && firstCurve == nullptr) {
      firstCurve = model.curve(id);
    }
    if (constraintNamed && firstConstraint == nullptr) {
      firstConstraint = model.constraint(id);
    }
    if ((!curveNamed || firstCurve != nullptr) && (!constraintNamed || firstConstraint != nullptr)) {
      break;
    }
  }
  struct Tool {
    const char* command;
    const char* iconName;
    QString title;
  };
  const std::vector<Tool> tools = {
      {"add_line", "line", tr("Line")},
      {"rectangle", "rectangle", tr("Rectangle")},
      {"add_rectangle", "rectangle", tr("Rectangle")},
      {"circle", "circle", tr("Circle")},
      {"add_circle", "circle", tr("Circle")},
      {"arc", "arc-3pt", tr("Arc")},
      {"polygon", "polygon", tr("Polygon")},
      {"slot", "slot", tr("Slot")},
      {"ellipse", "ellipse", tr("Ellipse")},
      {"spline", "spline-fit", tr("Spline")},
      {"add_point", "point", tr("Point")},
      {"add_text", "text", tr("Text")},
      {"add_code", "qr-code", tr("QR Code")},
      {"fillet", "sketch-fillet", tr("Sketch Fillet")},
      {"chamfer", "sketch-chamfer", tr("Sketch Chamfer")},
      {"trim", "trim", tr("Trim")},
      {"extend", "extend", tr("Extend")},
      {"extend_to_meet", "extend-to-meet", tr("Extend to Meet")},
      {"break", "sketch-break", tr("Break")},
      {"split", "sketch-split", tr("Split at Point")},
      {"offset", "offset", tr("Offset")},
      {"edit_offset", "offset", tr("Offset")},
      {"mirror", "mirror", tr("Mirror")},
      {"circular_pattern", "circular-pattern", tr("Circular Pattern")},
      {"rectangular_pattern", "rectangular-pattern", tr("Rectangular Pattern")},
      {"edit_pattern", "circular-pattern", tr("Pattern")},
      {"project", projectionicons::kProject, tr("Project")},
      {"project_again", projectionicons::kProjectAgain, tr("Project Again")},
      {"intersect", "sketch-intersect", tr("Intersect")},
      {"convert_projected", "convert-projected", tr("Convert to Unlinked Sketch Geometry")},
      {"freeze_projection", "fix", tr("Freeze Projection")},
      {"add_dimension", "dimension", tr("Sketch Dimension")},
      {"add_equal_spacing", "equal-spacing", tr("Equal Spacing")},
      {"edit_equal_spacing", "equal-spacing", tr("Equal Spacing")},
      {"paste", "paste", tr("Paste")},
      {"import_svg", "insert-svg", tr("Insert SVG")},
      {"import_points", "insert-points", tr("Insert Points")},
      {"import_dxf", "insert-dxf", tr("Insert DXF")},
      {"move", "move", tr("Move/Copy")},
      {"scale", "sketch-scale", tr("Sketch Scale")},
      {"axis", "line", tr("Sketch Axis")},
      {"insert_spline_point", "spline-fit", tr("Spline Point")},
      {"blend_curve", "blend-curve", tr("Blend Curve")},
      // Sketch blocks (mitcad#2110).
      {"create_block", "create-block", tr("Create Block")},
      {"insert_block", "insert-block", tr("Insert Block")},
      {"explode_block", "explode-block", tr("Explode Block")},
      {"edit_block", "edit-block", tr("Edit Block")},
      // Explode Text (mitcad#2163).
      {"explode_text", "explode-text", tr("Explode Text")},
      // Conic Curve and its Rho (mitcad#2236).
      {"conic", "conic", tr("Conic Curve")},
      {"set_rho", "conic", tr("Rho")},
      // Equation curves (mitcad#2237).
      {"equation_curve", "equation-curve", tr("Equation Curve")},
      {"edit_equation_curve", "equation-curve", tr("Edit Equation Curve")},
      // Remove Point on a spline (mitcad#2326).
      {"remove_spline_point", "spline-fit", tr("Remove Spline Point")},
      // Convert to Curve (mitcad#3633).
      {"convert_to_curve", "convert-to-curve", tr("Convert to Curve")},
      // A joint separated by its Coincident symbol's Delete (mitcad#5551).
      {"separate_point", "coincident", tr("Separate Joint")},
      // Simplify Spline (mitcad#5550).
      {"simplify_spline", "simplify-spline", tr("Simplify Spline")},
      // Sketch repair for imported outlines (mitcad#5835).
      {"join_open_ends", "stitch", tr("Join Open Ends")},
      {"close_with_line", "line", tr("Close with a Line")},
      {"remove_duplicates", "sketch-clean-up-projections", tr("Remove Duplicates")},
      {"merge_regions", "layer-merge", tr("Merge Regions")},
      {"fit_lines_and_arcs", "polyline", tr("Fit to Lines and Arcs")},
      {"check", "check-geometry", tr("Check Sketch")},
      {"clean_up", "mesh-repair", tr("Clean Up")},
      // Airfoils (mitcad#6184).
      {"airfoil", "airfoil", tr("Airfoil")},
      {"edit_airfoil", "airfoil", tr("Edit Airfoil")},
  };
  cell.name = tr("Sketch Step");
  cell.icon = QStringLiteral("sketch");
  for (const Tool& tool : tools) {
    if (kind == QLatin1String(tool.command)) {
      cell.name = tool.title;
      cell.icon = QString::fromLatin1(tool.iconName);
      break;
    }
  }
  if (kind == QStringLiteral("add_constraint") && firstConstraint != nullptr) {
    // A constraint: its own name and icon.
    cell.name = constraintName(firstConstraint->type);
    cell.icon = constraintIcon(firstConstraint->type);
  } else if (kind == QStringLiteral("add_line") && firstCurve != nullptr && firstCurve->centerline) {
    cell.name = tr("Centerline");
    cell.icon = QStringLiteral("centerline");
  } else if (kind == QStringLiteral("spline") && firstCurve != nullptr) {
    cell.name = curveKind(*firstCurve);
    cell.icon = curveIcon(*firstCurve);
  }
}

std::vector<SketchItemList::Cell> SketchItemList::cells() const {
  const SketchModel& model = shownModel();
  std::vector<SketchModel::StepData> steps = model.steps;
  if (steps.empty()) {
    // A model without steps: each item alone, in the order they were made.
    QStringList ids = model.order;
    if (ids.isEmpty()) {
      for (const PointData& point : model.points) {
        ids << point.id;
      }
      for (const CurveData& curve : model.curves) {
        ids << curve.id;
      }
      for (const ConstraintData& constraint : model.constraints) {
        ids << constraint.id;
      }
      for (const DimensionData& dimension : model.dimensions) {
        ids << dimension.id;
      }
    }
    for (const QString& id : std::as_const(ids)) {
      SketchModel::StepData alone;
      alone.items << id;
      steps.push_back(alone);
    }
  }
  // Once for all the rows (mitcad#4966): each lookup goes through every
  // point, and a drawing of 27,000 points took seconds at each reload.
  const QString origin = model.originPoint();
  std::vector<Cell> out;
  for (const SketchModel::StepData& step : steps) {
    Cell cell;
    cell.dimmed = true;
    // The cell's level and its words are its first item's of the highest
    // level; it is dimmed when every item is.
    const auto mark = [&cell](NoticeLevel level, const QString& why, bool dimmed) {
      if (rank(level) > rank(cell.level)) {
        cell.level = level;
        cell.why = why;
      }
      cell.dimmed = cell.dimmed && dimmed;
    };
    // A large step (mitcad#5495): its items' ids and marks only, a row
    // made for an item with a mark (its words are the cell's); the rows'
    // words when its hover list shows them (rowsOf).
    const bool brief = !step.id.isEmpty() && step.items.size() > kRowsAtOnce;
    if (brief) {
      cell.changed = step.changed;
    }
    for (const QString& id : step.items) {
      if (brief) {
        bool dimmed = false;
        if (!hasItem(id, dimmed)) {
          continue;
        }
        cell.ids << id;
        QString why;
        if (markOf(id, why) == NoticeLevel::Hint) {
          mark(NoticeLevel::Hint, QString(), dimmed);
          continue;
        }
        ItemRow row;
        if (itemRow(id, origin, row)) {
          mark(row.level, row.why, row.dimmed);
        }
        continue;
      }
      ItemRow row;
      if (itemRow(id, origin, row)) {
        // A curve a trim or an extension changed, which stays with the
        // step that made it.
        if (step.changed.contains(id)) {
          row.text = tr("Changed: %1").arg(row.text);
          row.logged += QStringLiteral(" changed");
        }
        mark(row.level, row.why, row.dimmed);
        cell.ids << id;
        cell.items.push_back(std::move(row));
      }
    }
    if (cell.ids.isEmpty()) {
      continue;
    }
    if (step.id.isEmpty()) {
      // An item alone: its own name and icon.
      const ItemRow& row = cell.items.front();
      cell.key = row.id;
      cell.name = row.text;
      cell.icon = row.icon;
      cell.logged = row.logged;
    } else {
      cell.key = step.id;
      cell.kind = step.kind;
      describeStep(step.kind, cell);
      cell.logged = QStringLiteral("%1 %2 x%3").arg(step.id, step.kind).arg(cell.ids.size());
      if (cell.level != NoticeLevel::Hint) {
        cell.logged += QStringLiteral(" [%1]").arg(noticeLevelName(cell.level));
      }
    }
    out.push_back(std::move(cell));
  }
  return out;
}

const SketchItemList::Cell* SketchItemList::cellOf(const QString& key) const {
  for (const Cell& cell : m_cells) {
    if (cell.key == key) {
      return &cell;
    }
  }
  return nullptr;
}

void SketchItemList::rebuild() {
  if (!showing()) {
    hideHoverList();
    clear();
    m_built = false;
    m_cells.clear();
    m_shown.clear();
    m_shownConflicts.clear();
    m_loggedSteps.clear();
    m_loggedPlaces.clear();
    m_loggedSelection.clear();
    m_loggedLooks.clear();
    return;
  }
  // A part of "sketch reload changed" (mitcad#4966), with MITCAD_LOG_TIMING.
  ScopedTiming timing("sketch item list");
  // A preview has no solve of its own: no conflicts (mitcad#5214).
  m_shownConflicts = m_mode == Mode::Preview ? QStringList() : m_c.conflicts();
  std::vector<Cell> fresh = cells();
  timing.setDetail(QStringLiteral("%1 cells").arg(static_cast<qulonglong>(fresh.size())));
  // What each cell shows, its hover list with it.
  QStringList shown;
  for (const Cell& cell : fresh) {
    QStringList line{cell.logged, cell.icon, cell.name, cell.why, cell.dimmed ? QStringLiteral("dimmed") : QString()};
    for (const ItemRow& row : cell.items) {
      line << row.logged << row.text << row.why;
    }
    // A large step without its rows (mitcad#5495): its items, and those it
    // changed; their rows are made from the model when shown.
    if (cell.items.size() != static_cast<std::size_t>(cell.ids.size())) {
      line << cell.ids.join(QLatin1Char(' ')) << cell.changed.join(QLatin1Char(' '));
    }
    shown << line.join(QLatin1Char('\t'));
  }
  // A reload that changed none of them (a drag's step, a selection) keeps
  // the cells as they are.
  if (m_built && shown == m_shown) {
    showSelection();
    return;
  }
  m_built = true;
  m_shown = shown;
  m_cells = std::move(fresh);
  const int scrolled = verticalScrollBar()->value();
  m_marking = true;
  clear();
  QStringList logged;
  // The new cells' looks are logged as they are painted again.
  m_loggedLooks.clear();
  for (const Cell& cell : m_cells) {
    const int made = static_cast<int>(cell.ids.size());
    auto* entry =
        new QListWidgetItem(badgedIcon(cell.icon, cell.level, made, iconSize(), cell.dimmed), QString(), this);
    entry->setData(kKeyRole, cell.key);
    entry->setData(kDimmedRole, cell.dimmed);
    entry->setData(kKindRole, cell.kind);
    entry->setData(kItemsRole, cell.ids);
    // The name in the hover list's title (its tooltip) and for screen
    // readers; never as text in the cell.
    entry->setData(Qt::AccessibleTextRole, cell.name);
    if (m_mode == Mode::Preview) {
      // No hover list in a preview: the name as the cell's tooltip.
      entry->setToolTip(cell.why.isEmpty() ? cell.name : cell.name + QLatin1Char('\n') + cell.why);
    }
    entry->setSizeHint(gridSize());
    logged << cell.logged;
  }
  m_marking = false;
  verticalScrollBar()->setValue(scrolled);
  const QString line = logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(", "));
  if (line != m_loggedSteps) {
    m_loggedSteps = line;
    qDebug().noquote() << QStringLiteral("%1s: %2").arg(word(), line);
  }
  // The hover list follows its step, or goes with it.
  if (m_hover && m_hover->isVisible()) {
    if (const Cell* cell = cellOf(m_hoverKey)) {
      fillHoverList(*cell);
      placeHoverList(m_hoverCell);
    } else {
      hideHoverList();
    }
  }
  m_loggedSelection.clear();
  showSelection();
  schedulePlaces();
}

void SketchItemList::showSelection() {
  // A preview shows no selection: the view's is of another sketch, or none
  // (mitcad#5214).
  if (!m_c.isActive() || m_mode == Mode::Preview) {
    return;
  }
  // A refused edit's blocking items (setConflict) come without a reload:
  // their badges with them.
  if (m_c.conflicts() != m_shownConflicts) {
    rebuild();
    return;
  }
  QSet<QString> selected;
  for (const SelectionItem& picked : m_c.host().selection()) {
    if (picked.owner == m_c.uid()) {
      selected.insert(picked.name);
    }
  }
  m_marking = true;
  QStringList marked;
  QListWidgetItem* first = nullptr;
  for (int i = 0; i < count(); ++i) {
    QListWidgetItem* cell = item(i);
    const QStringList ids = cell->data(kItemsRole).toStringList();
    const bool on = std::any_of(ids.cbegin(), ids.cend(), [&selected](const QString& id) { return selected.contains(id); });
    cell->setSelected(on);
    if (on) {
      marked << cell->data(kKeyRole).toString();
      if (first == nullptr) {
        first = cell;
      }
    }
  }
  if (m_hover && m_hoverRows != nullptr) {
    for (int i = 0; i < m_hoverRows->count(); ++i) {
      QListWidgetItem* row = m_hoverRows->item(i);
      row->setSelected(selected.contains(row->data(kKeyRole).toString()));
    }
  }
  m_marking = false;
  const QString line = marked.isEmpty() ? QStringLiteral("none") : marked.join(QStringLiteral(", "));
  if (line != m_loggedSelection) {
    m_loggedSelection = line;
    qDebug().noquote() << QStringLiteral("Sketch steps selected: %1").arg(line);
    // What the view selected comes into sight here too.
    if (first != nullptr) {
      scrollToItem(first, QAbstractItemView::EnsureVisible);
    }
  }
  logUnpaintedLooks();
}

void SketchItemList::schedulePlaces() {
  // Once the list has laid out its cells (it does so on the next turn).
  TestSync::singleShot(0, this, [this] { logPlaces(); });
}

void SketchItemList::logPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible() || !showing()) {
    return;
  }
  QStringList lines;
  // The bar it is in (mitcad#1760): the timeline's card (Floating) or
  // panel (Docked), whose place it takes.
  // Above the timeline (mitcad#5214): the card of the steps, or the
  // preview's card.
  const QWidget* bar = this;
  while (bar->parentWidget() != nullptr && bar->objectName() != QLatin1String("timelineDock") &&
         bar->objectName() != QLatin1String("sketchStepsAbove") &&
         bar->objectName() != QLatin1String("sketchStepsPreview")) {
    bar = bar->parentWidget();
  }
  const auto rectText = [](const QWidget* part, const QRect& area) {
    const QPoint at = GlassCard::mapToHost(part, area.topLeft());
    return QStringLiteral("%1,%2 %3x%4").arg(at.x()).arg(at.y()).arg(area.width()).arg(area.height());
  };
  lines << QStringLiteral("%1s bar at %2").arg(word(), rectText(bar, bar->rect()));
  const QRect inSight = viewport()->rect();
  for (int i = 0; i < count(); ++i) {
    const QRect cell = visualItemRect(item(i));
    if (!inSight.contains(cell.center())) {
      continue;
    }
    const QString key = item(i)->data(kKeyRole).toString();
    const QPoint at = GlassCard::mapToHost(viewport(), cell.center());
    lines << QStringLiteral("%1 %2 at %3,%4").arg(word(), key).arg(at.x()).arg(at.y());
    lines << QStringLiteral("%1 %2 icon at %3").arg(word(), key, rectText(viewport(), iconRect(cell, iconSize())));
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedPlaces) {
    m_loggedPlaces = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
  // Shown now: the cells' looks too where it is never painted.
  logUnpaintedLooks();
}

void SketchItemList::logUnpaintedLooks() {
  // An exposed window paints its cells, and the delegate logs each as it
  // draws it.
  const QWindow* handle = window()->windowHandle();
  if (!isVisible() || !showing() || (handle != nullptr && handle->isExposed())) {
    return;
  }
  for (int i = 0; i < count(); ++i) {
    const QListWidgetItem* cell = item(i);
    const bool enabled = isEnabled() && cell->flags().testFlag(Qt::ItemIsEnabled);
    logLook(cell->data(kKeyRole).toString(), cellLook(cell->isSelected(), cell->data(kDimmedRole).toBool(), enabled));
  }
}

void SketchItemList::logLook(const QString& key, const QString& look) {
  // A plain cell only once it was drawn otherwise (selected, dimmed).
  const auto logged = m_loggedLooks.constFind(key);
  if (logged == m_loggedLooks.cend() ? look.startsWith(QLatin1String("plain")) : logged.value() == look) {
    return;
  }
  m_loggedLooks.insert(key, look);
  qDebug().noquote() << QStringLiteral("%1 %2 drawn: %3").arg(word(), key, look);
}

// ---------------------------------------------------------------------------
// The hover list

void SketchItemList::showHoverList(const QString& key, const QRect& cellRect) {
  const Cell* cell = cellOf(key);
  if (cell == nullptr) {
    hideHoverList();
    return;
  }
  if (m_hover && m_hover->isVisible() && key == m_hoverKey) {
    return;
  }
  makeHoverFrame();
  m_hoverKey = key;
  m_hoverCell = cellRect;
  const std::vector<ItemRow> shownRows = fillHoverList(*cell);
  placeHoverList(cellRect);
  m_hover->show();
  m_hover->raise();
  // Where the pointer goes from the cell (mitcad#5801).
  m_pointerKnown = false;
  qApp->installEventFilter(m_pointerWatch);
  QStringList rows;
  for (const ItemRow& row : shownRows) {
    rows << row.logged;
  }
  qDebug().noquote() << QStringLiteral("Sketch step %1 hover list: %2: %3")
                            .arg(key, cell->name, rows.join(QStringLiteral(", ")));
  m_loggedRowPlaces.clear();
  TestSync::singleShot(0, this, [this] { logRowPlaces(); });
}

void SketchItemList::makeHoverFrame() {
  // The window the cells are in: the design window, or the timeline's own
  // window (Timeline in Separate Window, the steps in its place or above
  // it, mitcad#5801); a card of native glass, a window of its own, counts
  // as the window it is over.
  QWidget* host = GlassCard::hostWindow(this);
  // A child of the design window, raised over its other children, as the
  // message history is: above every floating card (mitcad#1763: as a child
  // of the view the message band's card lay over its lower rows, which the
  // pointer then never reached) and every docked panel (mitcad#5801: right
  // above a cell beneath the Browser), and no window of its own, so that
  // the pointer goes onto its rows. With native glass the cards are
  // windows of their own (GlassCard::setWindowed): it is then a tool window
  // over them, as they are over the main window; so too over a timeline in
  // a window of its own, whose room above the cells is too low for it.
  const bool windowed = glassActive() || host != GlassCard::hostWindow(&m_c.viewer().viewWidget());
  if (m_hover && (m_hoverHost != host || m_hover->isWindow() != windowed)) {
    // Made for another window: made again for this one.
    m_hover->hide();
    m_hover->deleteLater();
    m_hover = nullptr;
    m_hoverTitle = nullptr;
    m_hoverRows = nullptr;
  }
  if (!m_hover) {
    m_hoverHost = host;
    auto* frame = windowed ? new QFrame(host, Qt::Tool | Qt::FramelessWindowHint | Qt::NoDropShadowWindowHint)
                           : new QFrame(host);
    if (frame->isWindow()) {
      frame->setAttribute(Qt::WA_ShowWithoutActivating); // the keys stay with the main window
    }
    frame->setObjectName(QStringLiteral("sketchStepItems"));
    frame->setFrameShape(QFrame::StyledPanel);
    frame->setAutoFillBackground(true);
    frame->setBackgroundRole(QPalette::ToolTipBase);
    frame->setForegroundRole(QPalette::ToolTipText);
    frame->setMouseTracking(true);
    auto* layout = new QVBoxLayout(frame);
    layout->setContentsMargins(6, 4, 6, 6);
    layout->setSpacing(4);
    m_hoverTitle = new QLabel(frame);
    m_hoverTitle->setObjectName(QStringLiteral("sketchStepName"));
    m_hoverTitle->setTextFormat(Qt::PlainText);
    QFont bold = m_hoverTitle->font();
    bold.setBold(true);
    m_hoverTitle->setFont(bold);
    m_hoverTitle->setMouseTracking(true);
    layout->addWidget(m_hoverTitle);
    m_hoverRows = new QListWidget(frame);
    m_hoverRows->setObjectName(QStringLiteral("sketchStepItemRows"));
    m_hoverRows->setAccessibleName(tr("Items of the step"));
    m_hoverRows->setFrameShape(QFrame::NoFrame);
    m_hoverRows->setSelectionMode(QAbstractItemView::ExtendedSelection);
    m_hoverRows->setEditTriggers(QAbstractItemView::NoEditTriggers);
    m_hoverRows->setFocusPolicy(Qt::NoFocus);
    m_hoverRows->setMouseTracking(true);
    m_hoverRows->viewport()->setMouseTracking(true);
    m_hoverRows->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
    m_hoverRows->setIconSize(uiIconSize(16, 16));
    m_hoverRows->setItemDelegate(new RowDelegate(m_hoverRows));
    m_hoverRows->viewport()->setAutoFillBackground(false);
    layout->addWidget(m_hoverRows);
    frame->installEventFilter(this);
    m_hoverTitle->installEventFilter(this);
    m_hoverRows->viewport()->installEventFilter(this);
    m_hover = frame;
  }
}

std::vector<SketchItemList::ItemRow> SketchItemList::fillHoverList(const Cell& cell) {
  if (!m_hover) {
    return {};
  }
  const std::vector<ItemRow> shownRows = rowsOf(cell);
  // The step's name, and what is wrong with it in words.
  QString title = cell.name;
  if (cell.level != NoticeLevel::Hint && !cell.why.isEmpty()) {
    title += QLatin1Char('\n') + cell.why;
  }
  m_hoverTitle->setText(title);
  m_hoverRows->clear();
  // An inactive item's row: its words in the disabled text colour, its icon
  // in its disabled colours.
  const QColor dimmed = palette().color(QPalette::Disabled, QPalette::Text);
  for (const ItemRow& row : shownRows) {
    auto* entry = new QListWidgetItem(badgedIcon(row.icon, row.level, 1, m_hoverRows->iconSize(), row.dimmed),
                                      row.text, m_hoverRows);
    entry->setData(kKeyRole, row.id);
    if (!row.why.isEmpty()) {
      entry->setToolTip(row.why);
    }
    if (row.dimmed) {
      entry->setForeground(dimmed);
    }
  }
  // As many rows as fit, the rest scroll.
  const int rows = std::min(static_cast<int>(shownRows.size()), kMostRows);
  const int rowHeight = std::max(m_hoverRows->sizeHintForRow(0), m_hoverRows->iconSize().height() + 4);
  m_hoverRows->setFixedHeight(rows * rowHeight + 2 * m_hoverRows->frameWidth() + 2);
  int width = m_hoverTitle->sizeHint().width();
  width = std::max(width, m_hoverRows->sizeHintForColumn(0) + m_hoverRows->verticalScrollBar()->sizeHint().width());
  m_hoverRows->setMinimumWidth(width);
  m_hover->adjustSize();
  showSelection();
  return shownRows;
}

void SketchItemList::placeHoverList(const QRect& cellRect) {
  if (!m_hover) {
    return;
  }
  // On the screen. Right above its cell (mitcad#5801, GitHub
  // mitcad/Mitcad#1820): held inside the view, a list of a cell beneath
  // the Browser began far to its right, and the pointer on its way there
  // crossed other cells, which opened their lists, or took longer than the
  // list's wait.
  const QRect cell(viewport()->mapToGlobal(cellRect.topLeft()), cellRect.size());
  // The room it may take: the screen the cell is on, and the window it is
  // a child of (the cells' window, its Browser, view and panels alike)
  // unless it is a window of its own, as placeSketchStepsPreview's card.
  const QScreen* display = QGuiApplication::screenAt(cell.center());
  if (display == nullptr) {
    display = screen();
  }
  QRect room = display != nullptr ? display->availableGeometry()
                                  : QRect(cell.center() - QPoint(2048, 2048), QSize(4096, 4096));
  QWidget* parent = m_hover->parentWidget();
  if (!m_hover->isWindow() && parent != nullptr) {
    room &= QRect(parent->mapToGlobal(QPoint(0, 0)), parent->size());
  }
  const int above = cell.top() - kListGap - room.top();
  const int below = room.bottom() - cell.bottom() - kListGap;
  // No wider and no higher than the room on its side: its rows then
  // scroll, at least one in sight, and its words are cut short.
  QSize size = m_hover->sizeHint().expandedTo(m_hover->size());
  const int high = std::max(above, below);
  if (m_hoverRows != nullptr && (size.height() > high || size.width() > room.width())) {
    if (size.height() > high) {
      const int row = std::max(m_hoverRows->sizeHintForRow(0), m_hoverRows->iconSize().height() + 4);
      const int least = row + 2 * m_hoverRows->frameWidth() + 2;
      // fillHoverList's fixed height, laid out or not yet.
      m_hoverRows->setFixedHeight(std::max(least, m_hoverRows->maximumHeight() - (size.height() - high)));
    }
    if (size.width() > room.width()) {
      m_hoverRows->setMinimumWidth(std::max(0, m_hoverRows->minimumWidth() - (size.width() - room.width())));
    }
    m_hover->adjustSize();
    size = m_hover->sizeHint();
  }
  // Over the whole cell, so that the pointer goes straight up into it from
  // anywhere on the cell; within the room.
  size.setWidth(std::min(std::max(size.width(), cell.width()), std::max(1, room.width())));
  m_hover->resize(size);
  // Above the cell where there is room for it, else below it where there is
  // more room; moved in from the room's edges (at the strip's ends, beside
  // a docked panel). Over the cards and panels there (the Floating message
  // band right above the timeline's card, mitcad#1763; the Browser docked
  // above the timeline, mitcad#5801).
  const bool up = size.height() <= above || above >= below;
  QPoint at(cell.left(), up ? cell.top() - kListGap - size.height() : cell.bottom() + 1 + kListGap);
  at.setX(std::clamp(at.x(), room.left(), std::max(room.left(), room.right() + 1 - size.width())));
  at.setY(std::clamp(at.y(), room.top(), std::max(room.top(), room.bottom() + 1 - size.height())));
  const QRect list(at, size);
  // The gap the pointer crosses from the cell into the list, as wide as the
  // cell: none where the list lies over the cell (no room on either side).
  m_hoverCellOnScreen = cell;
  m_hoverPath = up ? QRect(QPoint(cell.left(), list.bottom() + 1), QPoint(cell.right(), cell.top() - 1))
                   : QRect(QPoint(cell.left(), cell.bottom() + 1), QPoint(cell.right(), list.top() - 1));
  if (!m_hoverPath.isValid() || list.intersects(cell)) {
    m_hoverPath = QRect();
  }
  // A tool window is placed on the screen, a child in its window.
  m_hover->move(m_hover->isWindow() || parent == nullptr ? at : parent->mapFromGlobal(at));
  if (!uiPlacesLogged()) {
    return;
  }
  // Logged in the coordinates the cells' places are logged in.
  QWidget* host = GlassCard::hostWindow(this);
  const auto place = [host](const QRect& area) {
    const QPoint corner = host->mapFromGlobal(area.topLeft());
    return QStringLiteral("%1,%2 %3x%4").arg(corner.x()).arg(corner.y()).arg(area.width()).arg(area.height());
  };
  QStringList lines;
  lines << QStringLiteral("Sketch step %1 hover list at %2, %3 its cell at %4, within %5")
               .arg(m_hoverKey, place(list), up ? QStringLiteral("above") : QStringLiteral("below"), place(cell),
                    place(room));
  if (m_hoverPath.isValid()) {
    const QPoint gap = host->mapFromGlobal(QPoint(cell.center().x(), m_hoverPath.center().y()));
    const QPoint entry = host->mapFromGlobal(QPoint(cell.center().x(), up ? list.bottom() - 2 : list.top() + 2));
    lines << QStringLiteral("Sketch step %1 hover list gap at %2,%3").arg(m_hoverKey).arg(gap.x()).arg(gap.y());
    lines << QStringLiteral("Sketch step %1 hover list entry at %2,%3").arg(m_hoverKey).arg(entry.x()).arg(entry.y());
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedHoverPlace) {
    m_loggedHoverPlace = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

bool SketchItemList::onHoverPath(const QPoint& global) const {
  return m_hover && m_hover->isVisible() && m_hoverPath.isValid() && m_hoverPath.contains(global);
}

void SketchItemList::pointerMoved(const QPoint& global) {
  m_pointer = global;
  m_pointerKnown = true;
  if (!m_hover || !m_hover->isVisible() || m_inCell || m_inHoverList) {
    return;
  }
  // On the cell or the list their own events tell; in the gap between
  // them the list waits for the pointer however long it rests there.
  const QRect list(m_hover->mapToGlobal(QPoint(0, 0)), m_hover->size());
  if (list.contains(global) || m_hoverCellOnScreen.contains(global) || onHoverPath(global)) {
    return;
  }
  // Off the way into the list: its wait, as when the pointer left its cell.
  if (!m_hideTimer.isActive()) {
    m_hideTimer.start();
  }
}

void SketchItemList::hideHoverList() {
  m_hideTimer.stop();
  hoverRow(QString());
  if (m_hover && m_hover->isVisible()) {
    m_hover->hide();
    qDebug().noquote() << QStringLiteral("Sketch step hover list closed");
  }
  m_hoverKey.clear();
  m_inHoverList = false;
  // No way into a list that is not there (mitcad#5801); its place is
  // logged again when it opens.
  qApp->removeEventFilter(m_pointerWatch);
  m_hoverPath = QRect();
  m_hoverCellOnScreen = QRect();
  m_pointerKnown = false;
  m_loggedHoverPlace.clear();
  updateStepReveal();
}

void SketchItemList::hideHoverListLater() {
  if (m_hover && m_hover->isVisible()) {
    m_hideTimer.start();
  }
}

void SketchItemList::hoverRow(const QString& id) {
  if (id == m_hoveredRow) {
    return;
  }
  // Only the highlight this list set is taken back.
  if (!m_hoveredRow.isEmpty()) {
    if (m_c.hover() == m_hoveredRow) {
      m_c.setHover(QString());
    }
    if (m_c.hoverAnnotation() == m_hoveredRow) {
      m_c.setHoverAnnotation(QString());
    }
  }
  m_hoveredRow = id;
  if (!id.isEmpty() && m_c.isActive()) {
    const SketchModel& model = m_c.model();
    if (model.point(id) != nullptr || model.curve(id) != nullptr || model.text(id) != nullptr) {
      m_c.setHover(id);
    } else {
      m_c.setHoverAnnotation(id);
    }
  }
  qDebug().noquote() << QStringLiteral("Sketch step item %1 hovered").arg(id.isEmpty() ? QStringLiteral("none") : id);
  updateStepReveal();
}

void SketchItemList::updateStepReveal() {
  if (!m_c.isActive() || m_mode == Mode::Preview) {
    m_cellHighlight.clear();
    return;
  }
  // The pointer on a step's cell or its hover list (mitcad#3647).
  QStringList items;
  const bool overStep = (m_inCell || m_inHoverList) && m_hover && m_hover->isVisible() && !m_hoverKey.isEmpty();
  if (overStep) {
    if (const Cell* cell = cellOf(m_hoverKey)) {
      items = cell->ids;
    }
  }
  const QString target = stepRevealTarget(m_c.model(), m_hoveredRow, items, overStep);
  // A step of one constraint highlights it in the view as its row does;
  // only the highlight this list set is taken back.
  const QString highlight = m_hoveredRow.isEmpty() ? target : QString();
  if (highlight != m_cellHighlight) {
    if (!m_cellHighlight.isEmpty() && m_c.hoverAnnotation() == m_cellHighlight && m_hoveredRow != m_cellHighlight) {
      m_c.setHoverAnnotation(QString());
    }
    m_cellHighlight = highlight;
    if (!highlight.isEmpty()) {
      m_c.setHoverAnnotation(highlight);
    }
  }
  m_c.setStepHover(target);
}

void SketchItemList::addDeleteAction(QMenu& menu, const QString& constraint, QStringList& entries) {
  // The sketch's own Delete, on that constraint alone (mitcad#3647).
  QAction* command = m_c.commandAction(QStringLiteral("sketch.delete"));
  if (command == nullptr) {
    return;
  }
  QAction* remove = menu.addAction(command->icon(), command->text());
  connect(remove, &QAction::triggered, &menu, [this, constraint] { m_c.deleteStepConstraint(constraint); });
  entries << remove->text().remove(QLatin1Char('&'));
}

void SketchItemList::logRowPlaces() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!m_hover || !m_hover->isVisible() || m_hoverRows == nullptr) {
    return;
  }
  QStringList lines;
  const QRect inSight = m_hoverRows->viewport()->rect();
  for (int i = 0; i < m_hoverRows->count(); ++i) {
    QListWidgetItem* row = m_hoverRows->item(i);
    const QRect place = m_hoverRows->visualItemRect(row);
    if (!inSight.contains(place.center())) {
      continue;
    }
    // In the coordinates of the window the cells are in, as their places,
    // also from a tool window (native glass, a timeline's own window).
    QWidget* host = GlassCard::hostWindow(this);
    const QPoint at = host->mapFromGlobal(m_hoverRows->viewport()->mapToGlobal(place.center()));
    lines << QStringLiteral("Sketch step item %1 at %2,%3").arg(row->data(kKeyRole).toString()).arg(at.x()).arg(at.y());
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_loggedRowPlaces) {
    m_loggedRowPlaces = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

bool SketchItemList::eventFilter(QObject* watched, QEvent* event) {
  const bool ours = m_hover && (watched == m_hover.data() || watched == m_hoverTitle ||
                                (m_hoverRows != nullptr && watched == m_hoverRows->viewport()));
  if (!ours) {
    return QListWidget::eventFilter(watched, event);
  }
  const bool rows = m_hoverRows != nullptr && watched == m_hoverRows->viewport();
  switch (event->type()) {
  case QEvent::Enter:
  case QEvent::MouseMove:
  case QEvent::HoverMove:
    m_inHoverList = true;
    m_hideTimer.stop();
    if (rows && event->type() == QEvent::MouseMove) {
      const auto* move = static_cast<QMouseEvent*>(event);
      QListWidgetItem* row = m_hoverRows->itemAt(move->position().toPoint());
      hoverRow(row != nullptr ? row->data(kKeyRole).toString() : QString());
    }
    updateStepReveal();
    break;
  case QEvent::Leave:
    if (rows) {
      hoverRow(QString());
    } else if (watched == m_hover.data()) {
      m_inHoverList = false;
      hideHoverListLater();
      updateStepReveal();
    }
    break;
  case QEvent::ContextMenu:
    if (rows) {
      // A constraint's row (mitcad#3647): Delete on that constraint alone.
      const auto* request = static_cast<QContextMenuEvent*>(event);
      QListWidgetItem* row = m_hoverRows->itemAt(request->pos());
      const QString id = row != nullptr ? row->data(kKeyRole).toString() : QString();
      if (m_c.tool() == nullptr && !stepRevealTarget(m_c.model(), id, {}, true).isEmpty()) {
        QMenu menu(this);
        QStringList entries;
        addDeleteAction(menu, id, entries);
        if (!entries.isEmpty()) {
          const QPoint at = request->globalPos();
          qDebug().noquote()
              << QStringLiteral("Sketch step item %1 menu: %2").arg(id, entries.join(QStringLiteral(" | ")));
          hideHoverList();
          execMenu(&menu, at);
          return true;
        }
      }
    }
    break;
  case QEvent::MouseButtonPress:
    if (rows) {
      const auto* press = static_cast<QMouseEvent*>(event);
      QListWidgetItem* row = m_hoverRows->itemAt(press->position().toPoint());
      if (press->button() == Qt::LeftButton && row != nullptr) {
        const QString id = row->data(kKeyRole).toString();
        // Its constraint revealed first, so that the selection keeps it
        // (mitcad#3647).
        m_c.setStepHover(stepRevealTarget(m_c.model(), id, {}, true));
        if (m_c.selectItem(id, press->modifiers())) {
          qDebug().noquote() << QStringLiteral("Sketch step item %1 clicked").arg(id);
        }
      }
      // The view's selection is the one selection: the rows only show it.
      return true;
    }
    break;
  case QEvent::MouseButtonRelease:
  case QEvent::MouseButtonDblClick:
    if (rows) {
      return true;
    }
    break;
  default:
    break;
  }
  return QListWidget::eventFilter(watched, event);
}

// ---------------------------------------------------------------------------
// The cells' events

bool SketchItemList::viewportEvent(QEvent* event) {
  if (m_mode == Mode::Preview && event->type() == QEvent::Leave) {
    hoverPreviewStep(QString());
    return QListWidget::viewportEvent(event);
  }
  if (event->type() == QEvent::Leave) {
    m_inCell = false;
    hideHoverListLater();
    updateStepReveal();
  }
  return QListWidget::viewportEvent(event);
}

void SketchItemList::mousePressEvent(QMouseEvent* event) {
  QListWidgetItem* cell = itemAt(event->position().toPoint());
  if (m_mode == Mode::Preview) {
    // For reading only (mitcad#5214): a click enters no sketch mode and
    // selects nothing.
    if (cell != nullptr && event->button() == Qt::LeftButton) {
      qDebug().noquote() << QStringLiteral("Sketch preview step %1 clicked: nothing")
                                .arg(cell->data(kKeyRole).toString());
    }
    event->accept();
    return;
  }
  if (event->button() != Qt::LeftButton || cell == nullptr) {
    event->accept();
    return;
  }
  const QString key = cell->data(kKeyRole).toString();
  // A step of one constraint revealed first, so that the selection keeps
  // it (mitcad#3647); a step of several items reveals nothing.
  m_c.setStepHover(stepRevealTarget(m_c.model(), QString(), cell->data(kItemsRole).toStringList(), true));
  if (m_c.selectItems(cell->data(kItemsRole).toStringList(), event->modifiers())) {
    qDebug().noquote() << QStringLiteral("Sketch step %1 clicked").arg(key);
  }
  event->accept();
}

void SketchItemList::mouseReleaseEvent(QMouseEvent* event) { event->accept(); }

void SketchItemList::mouseMoveEvent(QMouseEvent* event) {
  // No rubber band or drag: the pointer over a cell opens its hover list.
  QListWidgetItem* cell = itemAt(event->position().toPoint());
  if (m_mode == Mode::Preview) {
    // A preview's cell marks its items in the view (mitcad#5214).
    hoverPreviewStep(cell != nullptr && event->buttons() == Qt::NoButton ? cell->data(kKeyRole).toString()
                                                                          : QString());
    event->accept();
    return;
  }
  if (cell != nullptr && event->buttons() == Qt::NoButton) {
    const QString key = cell->data(kKeyRole).toString();
    if (key != m_hoverKey && onHoverPath(event->globalPosition().toPoint())) {
      // Another cell in the gap on the way from the open list's cell into
      // the list (a row of cells above it): the list stays its cell's
      // (mitcad#5801). Off the gap, the pointer on a cell opens its list.
      m_inCell = false;
      hideHoverListLater();
    } else {
      m_inCell = true;
      m_hideTimer.stop();
      showHoverList(key, visualItemRect(cell));
    }
  } else if (cell == nullptr) {
    m_inCell = false;
    hideHoverListLater();
  }
  updateStepReveal();
  event->accept();
}

void SketchItemList::mouseDoubleClickEvent(QMouseEvent* event) {
  QListWidgetItem* cell = itemAt(event->position().toPoint());
  event->accept();
  if (m_mode == Mode::Preview || event->button() != Qt::LeftButton || cell == nullptr || m_c.tool() != nullptr) {
    return;
  }
  const QString key = cell->data(kKeyRole).toString();
  const QString kind = cell->data(kKindRole).toString();
  const QStringList items = cell->data(kItemsRole).toStringList();
  // An Equal Spacing step: its Edit Equal Spacing, as a double-click on
  // its glyph in the view opens it (mitcad#2099); before the dimension's
  // value editor, also when the step holds its Common Spacing Dimension.
  if (!m_c.spacingOfStep(kind, items).isEmpty()) {
    hideHoverList();
    qDebug().noquote() << QStringLiteral("Sketch step %1 double-clicked: equal spacing").arg(key);
    m_c.editStepSpacing(kind, items);
    return;
  }
  // A pattern's step: its Edit Pattern, as a double-click on one of its
  // curves in the view opens it (mitcad#2089).
  if (m_c.patternOfStep(kind, items) != nullptr) {
    hideHoverList();
    qDebug().noquote() << QStringLiteral("Sketch step %1 double-clicked: pattern").arg(key);
    m_c.editStepPattern(kind, items);
    return;
  }
  // A dimension's step: its value editor where the view shows its value.
  for (const QString& id : items) {
    if (m_c.model().dimension(id) != nullptr) {
      hideHoverList();
      qDebug().noquote() << QStringLiteral("Sketch step %1 double-clicked: dimension").arg(key);
      m_c.editDimension(id);
      return;
    }
  }
  // An Offset of an ellipse or a spline has no dimension in its step
  // (mitcad#7206): the value editor on the label of its distance.
  if (kind == QStringLiteral("offset") || kind == QStringLiteral("edit_offset")) {
    for (const DimensionData& d : m_c.model().dimensions) {
      // The copy its label ends on, made by the step.
      if (d.isDerivedOffset() && items.contains(d.refs.value(1))) {
        const QString id = d.id;
        hideHoverList();
        qDebug().noquote() << QStringLiteral("Sketch step %1 double-clicked: offset").arg(key);
        m_c.editDimension(id);
        return;
      }
    }
  }
  qDebug().noquote() << QStringLiteral("Sketch step %1 double-clicked: nothing").arg(key);
}

void SketchItemList::contextMenuEvent(QContextMenuEvent* event) {
  QListWidgetItem* cell = itemAt(event->pos());
  event->accept();
  if (cell == nullptr || m_mode == Mode::Preview) {
    return;
  }
  const QString key = cell->data(kKeyRole).toString();
  const QString kind = cell->data(kKindRole).toString();
  const QStringList items = cell->data(kItemsRole).toStringList();
  // A step of one constraint (mitcad#3647): Delete on that constraint
  // alone, whatever else is selected; with Show constraints on or off.
  const QString single = m_c.tool() == nullptr ? stepRevealTarget(m_c.model(), QString(), items, true) : QString();
  // An Equal Spacing step (mitcad#2099): its glyph selected alone, and the
  // view's menu entry for that glyph.
  if (m_c.tool() == nullptr && m_c.selectStepSpacing(kind, items)) {
    QAction* edit = m_c.commandAction(QStringLiteral("sketch.edit_equal_spacing"));
    if (edit == nullptr) {
      qDebug().noquote() << QStringLiteral("Sketch step %1 menu: none").arg(key);
      return;
    }
    hideHoverList();
    QMenu menu(this);
    menu.addAction(edit);
    QStringList entries{edit->text().remove(QLatin1Char('&'))};
    if (!single.isEmpty()) {
      addDeleteAction(menu, single, entries);
    }
    qDebug().noquote() << QStringLiteral("Sketch step %1 menu: %2").arg(key, entries.join(QStringLiteral(" | ")));
    // The shared presenter: it closes with its design (mitcad#3341).
    execMenu(&menu, event->globalPos());
    return;
  }
  if (!single.isEmpty() && m_c.patternOfStep(kind, items) == nullptr) {
    QMenu menu(this);
    QStringList entries;
    addDeleteAction(menu, single, entries);
    if (!entries.isEmpty()) {
      hideHoverList();
      qDebug().noquote() << QStringLiteral("Sketch step %1 menu: %2").arg(key, entries.join(QStringLiteral(" | ")));
      execMenu(&menu, event->globalPos());
      return;
    }
  }
  // A pattern's step only (mitcad#2089): its copy selected as the view's
  // click on one of its curves selects it, and the entries of the view's
  // menu for that curve, in its order.
  const PatternData* pattern = m_c.tool() == nullptr ? m_c.patternOfStep(kind, items) : nullptr;
  if (pattern == nullptr || !m_c.selectStepPattern(kind, items)) {
    qDebug().noquote() << QStringLiteral("Sketch step %1 menu: none").arg(key);
    return;
  }
  hideHoverList();
  QMenu menu(this);
  QStringList entries;
  if (QAction* edit = m_c.commandAction(QStringLiteral("sketch.edit_pattern")); edit != nullptr) {
    menu.addAction(edit);
    entries << edit->text().remove(QLatin1Char('&'));
  }
  // Its originals and copies as plain sketch geometry (mitcad#2007).
  QAction* free = menu.addAction(themeIcon(QStringLiteral("circular-pattern")), tr("Free Pattern"));
  connect(free, &QAction::triggered, &menu, [this, patternId = pattern->id] { m_c.freePattern(patternId); });
  entries << free->text();
  qDebug().noquote() << QStringLiteral("Sketch step %1 menu: %2").arg(key, entries.join(QStringLiteral(" | ")));
  execMenu(&menu, event->globalPos());
}

void SketchItemList::keyPressEvent(QKeyEvent* event) {
  if (m_mode == Mode::Preview) {
    event->ignore();
    return;
  }
  bool remove = event->key() == Qt::Key_Delete;
#ifdef Q_OS_MACOS
  remove = remove || event->key() == Qt::Key_Backspace;
#endif
  if (remove && event->modifiers() == Qt::NoModifier) {
    // As the sketch's Delete: what the view has selected, which a click on
    // a cell selected.
    hideHoverList();
    m_c.deleteSelection();
    event->accept();
    return;
  }
  if (event->key() == Qt::Key_Escape) {
    hideHoverList();
  }
  // The arrows and the other keys do not move a selection of the cells'
  // own: they go on to the window (its shortcuts, Esc).
  event->ignore();
}

void SketchItemList::changeEvent(QEvent* event) {
  QListWidget::changeEvent(event);
  if (event->type() == QEvent::PaletteChange && !m_marking && showing()) {
    m_built = false;
    rebuild(); // the icons and the dimmed cells in the new colours
  }
}

// ---------------------------------------------------------------------------
// A sketch's steps outside sketch mode (mitcad#5214)

const SketchModel& SketchItemList::shownModel() const {
  return m_mode == Mode::Preview ? *m_previewModel : m_c.model();
}

bool SketchItemList::showing() const {
  return m_mode == Mode::Preview ? !m_previewSketch.isEmpty() : m_c.isActive();
}

QString SketchItemList::word() const {
  return m_mode == Mode::Preview ? QStringLiteral("Sketch preview step") : QStringLiteral("Sketch step");
}

bool SketchItemList::showPreview(const QString& sketch, const QJsonObject& sketchData) {
  if (m_mode != Mode::Preview) {
    return false;
  }
  hoverPreviewStep(QString());
  auto model = std::make_unique<SketchModel>();
  if (sketch.isEmpty() || !model->load(sketchData)) {
    clearPreview();
    return false;
  }
  if (sketch != m_previewSketch) {
    m_built = false; // another sketch's cells, whatever they show
  }
  m_previewModel = std::move(model);
  m_previewSketch = sketch;
  rebuild();
  return count() > 0;
}

void SketchItemList::clearPreview() {
  if (m_mode != Mode::Preview) {
    return;
  }
  hoverPreviewStep(QString());
  m_previewSketch.clear();
  m_previewModel = std::make_unique<SketchModel>();
  rebuild();
}

void SketchItemList::hoverPreviewStep(const QString& key) {
  if (key == m_previewHovered) {
    return;
  }
  m_previewHovered = key;
  QStringList curves;
  QStringList points;
  if (const Cell* cell = key.isEmpty() ? nullptr : cellOf(key)) {
    const SketchModel& model = shownModel();
    for (const QString& id : cell->ids) {
      if (model.curve(id) != nullptr) {
        curves << id;
      } else if (model.point(id) != nullptr) {
        points << id;
      }
    }
  }
  qDebug().noquote() << QStringLiteral("Sketch preview step hovered: %1")
                            .arg(key.isEmpty() ? QStringLiteral("none") : key);
  emit previewHovered(m_previewSketch, curves, points);
}

} // namespace mitcad::sketch
