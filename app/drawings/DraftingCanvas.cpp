// SPDX-License-Identifier: MIT
#include "DraftingCanvas.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QApplication>
#include <QCoreApplication>
#include <QDebug>
#include <QElapsedTimer>
#include <QEvent>
#include <QFocusEvent>
#include <QJsonArray>
#include <QKeyEvent>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPainter>
#include <QPen>
#include <QResizeEvent>
#include <QStringList>
#include <QTimer>
#include <QTransform>
#include <QWheelEvent>

#include "../framework/Diagnostics.hpp"
#include "../framework/Theme.hpp"
#include "../view/SelectionLook.hpp"
#include "DraftBackground.hpp"
#include "DraftTypedKey.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {
namespace {

// The wheel's step, the sheet's (DrawingSheetView::wheelEvent).
constexpr double kWheelStep = 1.15;
// How far the zoom goes either way, in pixels per unit.
constexpr double kLeastScale = 1e-6;
constexpr double kMostScale = 1e6;
// The views kept for Zoom Previous.
constexpr int kPreviousKept = 20;
// The grid's points where they are apart enough to see (the title block
// editor's, DrawingSheetView::paintBlockEditor).
constexpr double kGridLeastPixels = 6.0;
// The window asked for in cells of this many pixels, so that a small pan
// does not move it.
constexpr double kCellPixels = 256.0;
// What is shown when nothing is drawn yet: 0 to 100 units.
constexpr double kEmptySize = 100.0;

QJsonArray pointJson(const QPointF& p) { return QJsonArray{p.x(), p.y()}; }

QPointF pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return {xy.at(0).toDouble(), xy.at(1).toDouble()};
}

// A dynamic constraint's expression edited in place (mitcad#4753): Enter
// sets it (returnPressed), Esc or the focus leaving closes it unchanged.
class ConstraintEditor : public QLineEdit {
public:
  explicit ConstraintEditor(QWidget* parent) : QLineEdit(parent) { setAttribute(Qt::WA_DeleteOnClose); }

protected:
  void keyPressEvent(QKeyEvent* event) override {
    if (event->key() == Qt::Key_Escape) {
      event->accept();
      close();
      return;
    }
    QLineEdit::keyPressEvent(event);
  }
  void focusOutEvent(QFocusEvent* event) override {
    QLineEdit::focusOutEvent(event);
    if (isVisible()) {
      close();
    }
  }
};

} // namespace

DraftingCanvas::DraftingCanvas(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("draftingCanvas"));
  setAccessibleName(tr("Model space"));
  setMouseTracking(true);
  setFocusPolicy(Qt::ClickFocus);
  setAttribute(Qt::WA_OpaquePaintEvent);
  // The image painted again once a pan or a zoom rests.
  m_settle = new QTimer(this);
  m_settle->setSingleShot(true);
  m_settle->setInterval(0);
  connect(m_settle, &QTimer::timeout, this, [this] {
    fetch(false);
    m_imageCurrent = false;
    update();
  });
}

void DraftingCanvas::setAsk(Ask ask) { m_ask = std::move(ask); }

void DraftingCanvas::setAfterEvent(AfterEvent afterEvent) { m_afterEvent = std::move(afterEvent); }

void DraftingCanvas::setDrawing(const QString& drawing) {
  if (drawing == m_drawing) {
    return;
  }
  m_drawing = drawing;
  m_tiles.clear();
  m_key = DraftingViewKey();
  m_previous.clear();
  m_shownOnce = false;
  m_placed = false;
  m_opening.reset();
  m_imageCurrent = false;
  m_marks = DraftConstraintMarks();
  m_markHits.clear();
  clearConstraintPick();
  if (isVisible()) {
    zoomOpening();
  }
}

void DraftingCanvas::zoomOpening() {
  if (width() <= 0 || height() <= 0) {
    return;
  }
  // Placed already (a view restored before the first show's turn came):
  // what it shows stays.
  if (m_placed && !m_opening) {
    return;
  }
  m_placed = true;
  if (m_opening) {
    const QRectF window = *m_opening;
    m_opening.reset();
    zoomWindow(window);
    return;
  }
  // The file's active view (mitcad#5226): its window as the model gives it.
  if (m_ask && !m_drawing.isEmpty()) {
    const QJsonObject answer = m_ask(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_named_views")},
                                                 {QStringLiteral("drawing"), m_drawing}});
    const QJsonArray window =
        answer.value(QStringLiteral("active")).toObject().value(QStringLiteral("window")).toArray();
    if (window.size() == 2) {
      const QRectF active = QRectF(pointOf(window.at(0)), pointOf(window.at(1))).normalized();
      if (active.width() > 0.0 && active.height() > 0.0) {
        qDebug().noquote() << QStringLiteral("Drafting view opened on the active view");
        zoomWindow(active);
        return;
      }
    }
  }
  qDebug().noquote() << QStringLiteral("Drafting view opened on the extents");
  zoomExtents();
}

void DraftingCanvas::showWindow(const QRectF& window) {
  if (!m_placed) {
    // Shown as the drawing's first view once it is laid out.
    m_opening = window.normalized();
    if (isVisible() && width() > 0) {
      zoomOpening();
    }
    return;
  }
  zoomWindow(window);
}

void DraftingCanvas::setGrid(bool shown, double step) {
  if (shown == m_gridShown && step == m_gridStep) {
    return;
  }
  m_gridShown = shown;
  m_gridStep = step > 0.0 ? step : 10.0;
  m_imageCurrent = false;
  update();
}

void DraftingCanvas::setBackground(const std::optional<QColor>& background) {
  const bool same = background.has_value() == m_background.has_value() &&
                    (!background || background->rgb() == m_background->rgb());
  if (same) {
    return;
  }
  m_background = background;
  // The tiles carry their colors' indices, the ink is applied when
  // painting: the image painted again from the tiles held.
  m_imageCurrent = false;
  update();
}

QColor DraftingCanvas::backgroundShown() const {
  return m_background ? QColor(m_background->rgb()) : draftThemeBackground(palette());
}

bool DraftingCanvas::darkBackground() const { return draftBackgroundIsDark(backgroundShown()); }

void DraftingCanvas::refresh() {
  if (!isVisible() || m_drawing.isEmpty()) {
    return;
  }
  fetch(true);
  m_imageCurrent = false;
  update();
}

QTransform DraftingCanvas::toWidgetTransform() const {
  // Space (y up) to widget (y down): the middle of the space shown at the
  // middle of the widget.
  return QTransform(m_scale, 0.0, 0.0, -m_scale, width() / 2.0 - m_center.x() * m_scale,
                    height() / 2.0 + m_center.y() * m_scale);
}

QPointF DraftingCanvas::toSpace(const QPointF& widget) const {
  return {m_center.x() + (widget.x() - width() / 2.0) / m_scale,
          m_center.y() - (widget.y() - height() / 2.0) / m_scale};
}

QPointF DraftingCanvas::toWidget(const QPointF& space) const { return toWidgetTransform().map(space); }

QRectF DraftingCanvas::shownWindow() const {
  return QRectF(toSpace(QPointF(0.0, height())), toSpace(QPointF(width(), 0.0))).normalized();
}

void DraftingCanvas::moved() {
  m_scale = std::clamp(m_scale, kLeastScale, kMostScale);
  while (m_previous.size() > kPreviousKept) {
    m_previous.removeFirst();
  }
  logPlace();
  // The image moved with the view until the view rests.
  m_settle->start();
  update();
}

void DraftingCanvas::zoomExtents() {
  if (width() <= 0 || height() <= 0) {
    return;
  }
  // The extents as the model has them: asked with the window as it is.
  if (!m_tiles.extents()) {
    fetch(true);
  }
  QRectF extents = m_tiles.extents().value_or(QRectF(0.0, 0.0, kEmptySize, kEmptySize));
  if (extents.width() <= 0.0 && extents.height() <= 0.0) {
    extents = QRectF(extents.center() - QPointF(kEmptySize / 2.0, kEmptySize / 2.0), QSizeF(kEmptySize, kEmptySize));
  }
  // A margin round it, as the sheet's fit has.
  zoomWindow(extents.adjusted(-extents.width() * 0.05, -extents.height() * 0.05, extents.width() * 0.05,
                              extents.height() * 0.05));
}

void DraftingCanvas::zoomWindow(const QRectF& window) {
  const QRectF w = window.normalized();
  if (width() <= 0 || height() <= 0 || (w.width() <= 0.0 && w.height() <= 0.0)) {
    return;
  }
  m_previous.append(Place{m_center, m_scale});
  // Above the room the command line's strip takes when a command first
  // asks (mitcad#5381), unless that leaves too little.
  const int below = m_roomBelow < height() / 2 ? m_roomBelow : 0;
  const double sx = w.width() > 0.0 ? width() / w.width() : kMostScale;
  const double sy = w.height() > 0.0 ? (height() - below) / w.height() : kMostScale;
  m_scale = std::min(sx, sy);
  m_center = w.center() - QPointF(0.0, below / (2.0 * m_scale));
  // Its place logged even when it is the one shown already (a window
  // zoomed again), so that each zoom's place follows it in the log.
  m_loggedPlace.clear();
  moved();
}

void DraftingCanvas::zoomBy(double factor) {
  if (!(factor > 0.0)) {
    return;
  }
  m_previous.append(Place{m_center, m_scale});
  m_scale *= factor;
  moved();
}

void DraftingCanvas::zoomPrevious() {
  if (m_previous.isEmpty()) {
    return;
  }
  const Place place = m_previous.takeLast();
  m_center = place.center;
  m_scale = place.scale;
  moved();
}

void DraftingCanvas::panBy(const QPointF& by) {
  m_previous.append(Place{m_center, m_scale});
  // What is shown moves by `by`: the view looks the other way.
  m_center -= by;
  moved();
}

void DraftingCanvas::applyViewChange(const QJsonObject& change) {
  const QString kind = change.value(QStringLiteral("change")).toString();
  if (kind == QLatin1String("extents")) {
    zoomExtents();
  } else if (kind == QLatin1String("window")) {
    zoomWindow(QRectF(pointOf(change.value(QStringLiteral("min"))), pointOf(change.value(QStringLiteral("max")))));
  } else if (kind == QLatin1String("scale")) {
    zoomBy(change.value(QStringLiteral("factor")).toDouble(1.0));
  } else if (kind == QLatin1String("previous")) {
    zoomPrevious();
  } else if (kind == QLatin1String("pan")) {
    panBy(pointOf(change.value(QStringLiteral("by"))));
  } else if (kind == QLatin1String("restore")) {
    showWindow(QRectF(pointOf(change.value(QStringLiteral("min"))), pointOf(change.value(QStringLiteral("max")))));
  }
}

void DraftingCanvas::fetch(bool always) {
  if (!m_ask || m_drawing.isEmpty() || width() <= 0 || height() <= 0) {
    return;
  }
  // A pixel's size, a power of two of the space's units at or under the
  // pixel shown, so that a zoom within the power asks nothing.
  const double pixel = std::exp2(std::floor(std::log2(1.0 / m_scale)));
  const QRectF shown = shownWindow();
  if (!always && m_tiles.holds(m_key) && m_key.pixel == pixel && m_key.window.contains(shown)) {
    return;
  }
  // Three times what is shown, its sides on a grid of cells.
  const double cell = pixel * kCellPixels;
  const QRectF wanted = shown.adjusted(-shown.width(), -shown.height(), shown.width(), shown.height());
  const QPointF min(std::floor(wanted.left() / cell) * cell, std::floor(wanted.top() / cell) * cell);
  const QPointF max(std::ceil(wanted.right() / cell) * cell, std::ceil(wanted.bottom() / cell) * cell);
  DraftingViewKey key;
  key.space = QStringLiteral("model");
  key.window = QRectF(min, max);
  key.pixel = pixel;
  if (!always && m_tiles.holds(key)) {
    m_key = key;
    return;
  }
  const auto ask = [this, &key](bool withKnown) {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_view")},
                      {QStringLiteral("drawing"), m_drawing},
                      {QStringLiteral("window"), QJsonArray{pointJson(key.window.topLeft()),
                                                             pointJson(key.window.bottomRight())}},
                      {QStringLiteral("pixel"), key.pixel},
                      // Points sized by PDSIZE take the height shown at this pixel.
                      {QStringLiteral("view_height"), key.pixel * height()}};
    if (withKnown) {
      query.insert(QStringLiteral("known"), m_tiles.known(key));
    }
    return m_ask(query);
  };
  // The query's time and the multiline texts it laid out (mitcad#5321):
  // a text drawn before is not laid out again.
  QElapsedTimer clock;
  clock.start();
  QJsonObject answer = ask(true);
  if (answer.isEmpty()) {
    return;
  }
  int laidOut = answer.value(QStringLiteral("laid_out")).toInt();
  int fresh = 0;
  if (!m_tiles.take(key, answer, &fresh)) {
    // The style changed since the tokens were sent: every tile again.
    answer = ask(false);
    if (answer.isEmpty() || !m_tiles.take(key, answer, &fresh)) {
      return;
    }
    laidOut += answer.value(QStringLiteral("laid_out")).toInt();
  }
  qDebug().noquote() << QStringLiteral("Drafting view time: %1 ms, %2 texts laid out")
                            .arg(clock.elapsed())
                            .arg(laidOut);
  m_key = key;
  // What it draws of the constraints (mitcad#4753), with every answer.
  m_marks = parseDraftConstraintMarks(m_tiles.constraints());
  emit constraintsUnmet(m_marks.unmet);
  qDebug().noquote() << QStringLiteral("Drafting view: %1 tiles, %2 new, %3 entities, pixel %4")
                            .arg(m_tiles.tileCount())
                            .arg(fresh)
                            .arg(m_tiles.entityCount())
                            .arg(key.pixel, 0, 'g', 6);
}

void DraftingCanvas::paintImage() {
  const qreal ratio = devicePixelRatioF();
  if (m_image.size() != size() * ratio || m_image.devicePixelRatio() != ratio) {
    m_image = QImage(size() * ratio, QImage::Format_ARGB32_Premultiplied);
    m_image.setDevicePixelRatio(ratio);
  }
  // On the model space background (mitcad#5227), the ink following the
  // color drawn.
  const QColor background = backgroundShown();
  m_image.fill(background);
  QPainter painter(&m_image);
  paintGrid(painter);
  const QColor ink = draftInk(background);
  const QString drawn = QStringLiteral("Drafting background %1 (%2), ink %3")
                            .arg(background.name(), m_background ? QStringLiteral("chosen") : QStringLiteral("theme"),
                                 ink.name());
  if (drawn != m_loggedBackground) {
    m_loggedBackground = drawn;
    qDebug().noquote() << drawn;
  }
  // A line weight's millimetres on the screen, whatever the zoom, as the
  // model space shows them.
  // The runs of texts outside the widget are not painted (mitcad#5321).
  m_tiles.paint(painter, toWidgetTransform(), logicalDpiX() / 25.4, ink, background, QRectF(rect()));
  painter.end();
  m_imagePlace = Place{m_center, m_scale};
  m_imageCurrent = true;
}

void DraftingCanvas::paintGrid(QPainter& painter) {
  if (!m_gridShown) {
    return;
  }
  const double step = m_gridStep;
  if (step * m_scale < kGridLeastPixels) {
    return;
  }
  // On the current UCS's grid, as snapping finds it (mitcad#5015): its
  // rows turn with the UCS. At most four times the points the window
  // holds at the least spacing.
  const DraftingUcs& ucs = m_tiles.ucs();
  const int most = 4 * (static_cast<int>(width() / kGridLeastPixels) + 2) *
                   (static_cast<int>(height() / kGridLeastPixels) + 2);
  const QVector<QPointF> points = draftingGridPoints(ucs, step, shownWindow(), most);
  // The text's role, faint: dark points on a light background, light ones
  // on a dark one, by the background drawn (mitcad#5227).
  QColor point = draftMarkColors(backgroundShown()).text;
  point.setAlpha(70);
  painter.setPen(QPen(point, 1.0));
  const QTransform map = toWidgetTransform();
  for (const QPointF& p : points) {
    painter.drawPoint(map.map(p));
  }
  const QString text = draftingGridText(ucs, step);
  if (text != m_loggedGrid) {
    m_loggedGrid = text;
    qDebug().noquote() << QStringLiteral("Drafting grid: %1").arg(text);
  }
}

void DraftingCanvas::paintEvent(QPaintEvent* /*event*/) {
  // Its place logged again when it moved in the window without a zoom or a
  // pan (the layout around it changed): the UI tests' points follow it
  // (mitcad#5347). The same place is not logged twice.
  logPlace();
  if (!m_imageCurrent) {
    // A frame: the tiles the window needs asked for, painted.
    QElapsedTimer clock;
    clock.start();
    fetch(false);
    paintImage();
    qDebug().noquote() << QStringLiteral("Drafting frame: %1 ms, %2 tiles, %3 entities")
                              .arg(clock.elapsed())
                              .arg(m_tiles.tileCount())
                              .arg(m_tiles.entityCount());
  }
  QPainter painter(this);
  if (m_imagePlace.center == m_center && m_imagePlace.scale == m_scale) {
    painter.drawImage(QPointF(0.0, 0.0), m_image);
  } else {
    // Moved since it was painted: the image where its space now lies,
    // until the view rests (m_settle).
    painter.fillRect(rect(), backgroundShown());
    const double by = m_scale / m_imagePlace.scale;
    const QPointF from = toWidget(m_imagePlace.center);
    const QSizeF size(width() * by, height() * by);
    painter.setRenderHint(QPainter::SmoothPixmapTransform, false);
    painter.drawImage(QRectF(from - QPointF(size.width() / 2.0, size.height() / 2.0), size), m_image);
  }
  // The constraints' symbols and dynamic values (mitcad#4753) over the
  // drawing, under the selection.
  paintConstraintMarks(painter);
  // The selection and its grips (mitcad#4739) under the snap.
  if (m_selectHooks.paint) {
    m_selectHooks.paint(painter, [this](const QPointF& p) { return toWidget(p); });
  }
  paintUcsIcon(painter);
  // The 2D drafting snap (mitcad#4738) over the drawing.
  if (m_snapHooks.paint) {
    m_snapHooks.paint(painter, [this](const QPointF& p) { return toWidget(p); });
  }
  // A drag's window (mitcad#4739), as the sheet's box selection draws
  // it: a solid line from left to right (what lies inside), dashed from
  // right to left (also what it crosses), over a faint fill of the
  // selection's color.
  if (m_bandFrom && m_banding) {
    const QColor select = draftMarkColors(backgroundShown()).select;
    painter.save();
    QPen pen(select, 1.0, m_bandTo.x() < m_bandFrom->x() ? Qt::DashLine : Qt::SolidLine);
    pen.setCosmetic(true);
    painter.setPen(pen);
    QColor fill = select;
    fill.setAlpha(30);
    painter.setBrush(fill);
    painter.drawRect(QRectF(*m_bandFrom, m_bandTo).normalized());
    painter.restore();
  }
  if (m_pointerIn) {
    // The pointer's coordinates in the drawing's units and precision, in
    // the current user coordinate system (mitcad#4902).
    const QPointF at = m_tiles.ucs().fromWorld(toSpace(m_pointer));
    const QJsonObject units = m_tiles.units();
    const QString text =
        QStringLiteral("%1, %2").arg(draftingLength(at.x(), units), draftingLength(at.y(), units));
    // The text's role on the background drawn (mitcad#5227).
    painter.setPen(draftMarkColors(backgroundShown()).text);
    painter.drawText(rect().adjusted(6, 0, -6, -4), Qt::AlignLeft | Qt::AlignBottom, text);
  }
}

void DraftingCanvas::paintUcsIcon(QPainter& painter) {
  const DraftingUcs& ucs = m_tiles.ucs();
  // Above the pointer's coordinates' line at the lower left, so that the
  // two never overlap (mitcad#5347: the text crossed the icon's X axis).
  const int line = fontMetrics().height() + 4;
  const std::optional<DraftingUcsIcon> icon =
      draftingUcsIcon(ucs, toWidgetTransform(), QRectF(rect()).adjusted(0, 0, 0, -line));
  if (icon) {
    // The text's role, as the grid's points, on the background drawn.
    paintDraftingUcsIcon(painter, *icon, draftMarkColors(backgroundShown()).text);
  }
  const QString text = draftingUcsIconText(ucs, icon);
  if (text != m_loggedUcsIcon) {
    m_loggedUcsIcon = text;
    qDebug().noquote() << QStringLiteral("Drafting UCS icon: %1").arg(text);
  }
}

void DraftingCanvas::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  // The theme changed: a background that follows it, and the marks, are
  // painted again.
  if (event->type() == QEvent::PaletteChange) {
    m_imageCurrent = false;
    update();
  }
}

void DraftingCanvas::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  // Only its bottom edge moved (the command line's strip, mitcad#5381):
  // the drawing stays where it is on the screen, its middle following
  // half the change, rather than the drawing moving by half of it. The
  // layouts may take the strip's change in more than one resize: the hold
  // lasts until they have settled, a moment after the last of them.
  const QSize before = event->oldSize();
  if (m_holdPlace) {
    if (m_shownOnce && before.isValid() && before.width() == width() && before.height() != height() &&
        m_scale > 0.0) {
      m_center.setY(m_center.y() + (before.height() - height()) / (2.0 * m_scale));
      qDebug().noquote() << QStringLiteral("Drafting view kept in place: %1 px lower edge")
                                .arg(height() - before.height());
      constexpr int kStripSettleMs = 250;
      ++m_holdSettling;
      QTimer::singleShot(kStripSettleMs, this, [this] {
        if (--m_holdSettling == 0) {
          m_holdPlace = false;
        }
      });
    } else {
      m_holdPlace = false;
    }
  }
  m_imageCurrent = false;
  // The window asked for depends on the size.
  m_key = DraftingViewKey();
  logPlace();
}

void DraftingCanvas::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  if (!m_shownOnce && !m_drawing.isEmpty() && width() > 0) {
    m_shownOnce = true;
    const auto open = [this] {
      zoomOpening();
      m_previous.clear();
    };
    if (m_afterEvent) {
      m_afterEvent(open);
    } else {
      QTimer::singleShot(0, this, open);
    }
    return;
  }
  // Edits made while it was hidden.
  refresh();
  logPlace();
}

void DraftingCanvas::wheelEvent(QWheelEvent* event) {
  const double steps = event->angleDelta().y() / 120.0;
  if (steps == 0.0) {
    return;
  }
  event->accept();
  // About the point under the pointer.
  const QPointF under = toSpace(event->position());
  m_scale = std::clamp(m_scale * std::pow(kWheelStep, steps), kLeastScale, kMostScale);
  m_center = under - QPointF((event->position().x() - width() / 2.0) / m_scale,
                             -(event->position().y() - height() / 2.0) / m_scale);
  moved();
}

void DraftingCanvas::mousePressEvent(QMouseEvent* event) {
  if (event->button() == Qt::MiddleButton) {
    m_panFrom = event->position();
    m_previous.append(Place{m_center, m_scale});
    event->accept();
    return;
  }
  if (event->button() == Qt::LeftButton) {
    // A drafting command asks for a point (mitcad#4738): the snapped
    // point goes to the command line.
    if (m_snapHooks.press && m_snapHooks.press(toSpace(event->position()), 1.0 / m_scale)) {
      event->accept();
      return;
    }
    // A constraint's symbol or value under the press (mitcad#4753): its
    // constraint picked, for Delete; elsewhere the pick goes.
    if (const std::optional<DraftConstraintHit> hit = draftConstraintHitAt(m_markHits, event->position())) {
      m_markPicked = hit->constraint;
      qDebug().noquote() << QStringLiteral("Drafting constraint picked: %1 %2").arg(hit->kind, hit->constraint);
      setFocus(Qt::MouseFocusReason);
      update();
      event->accept();
      return;
    }
    clearConstraintPick();
    // A grip under the press (mitcad#4739): Grip Edit from it.
    if (m_selectHooks.press && m_selectHooks.press(toSpace(event->position()), 1.0 / m_scale)) {
      event->accept();
      return;
    }
    // A click or a window: told once the button is let go.
    m_bandFrom = event->position();
    m_bandTo = event->position();
    m_bandModifiers = event->modifiers();
    m_banding = false;
    event->accept();
    return;
  }
  QWidget::mousePressEvent(event);
}

void DraftingCanvas::mouseMoveEvent(QMouseEvent* event) {
  m_pointer = event->position();
  m_pointerIn = true;
  // The constraint under the pointer in the hover's color.
  {
    const std::optional<DraftConstraintHit> hit = draftConstraintHitAt(m_markHits, event->position());
    const QString hovered = hit ? hit->constraint : QString();
    if (hovered != m_markHovered) {
      m_markHovered = hovered;
      update();
    }
  }
  if (m_panFrom) {
    const QPointF by = event->position() - *m_panFrom;
    m_panFrom = event->position();
    m_center -= QPointF(by.x() / m_scale, -by.y() / m_scale);
    moved();
  } else {
    update();
  }
  if (m_bandFrom && !(event->buttons() & Qt::LeftButton)) {
    // Its release went elsewhere.
    m_bandFrom.reset();
    m_banding = false;
  }
  if (m_bandFrom) {
    // Past the click distance the press is a window's corner.
    m_bandTo = event->position();
    if (!m_banding && (m_bandTo - *m_bandFrom).manhattanLength() >= QApplication::startDragDistance()) {
      m_banding = true;
    }
  }
  emit pointerMoved(toSpace(event->position()));
  // Where a click there lands, while a drafting command asks for a point
  // (mitcad#4738); not during a pan or a window.
  if (!m_panFrom && !m_banding && m_snapHooks.move) {
    m_snapHooks.move(toSpace(event->position()), 1.0 / m_scale);
  }
}

void DraftingCanvas::mouseReleaseEvent(QMouseEvent* event) {
  if (event->button() == Qt::MiddleButton && m_panFrom) {
    m_panFrom.reset();
    event->accept();
    return;
  }
  if (event->button() == Qt::LeftButton && m_bandFrom) {
    const QPointF from = *m_bandFrom;
    const bool band = m_banding;
    const Qt::KeyboardModifiers modifiers = m_bandModifiers | event->modifiers();
    m_bandFrom.reset();
    m_banding = false;
    event->accept();
    if (band) {
      update();
      if (m_selectHooks.band) {
        m_selectHooks.band(toSpace(from), toSpace(event->position()), modifiers);
      }
    } else if (m_selectHooks.click) {
      m_selectHooks.click(toSpace(from), 1.0 / m_scale, modifiers);
    } else {
      emit clicked(toSpace(from), 1.0 / m_scale);
    }
    return;
  }
  QWidget::mouseReleaseEvent(event);
}

void DraftingCanvas::mouseDoubleClickEvent(QMouseEvent* event) {
  // A dynamic constraint's value: its expression edited in place
  // (mitcad#4753), as a sketch's dimension is.
  if (event->button() == Qt::LeftButton) {
    const std::optional<DraftConstraintHit> hit = draftConstraintHitAt(m_markHits, event->position());
    if (hit && hit->dynamic) {
      event->accept();
      editConstraint(*hit);
      return;
    }
  }
  QWidget::mouseDoubleClickEvent(event);
}

void DraftingCanvas::leaveEvent(QEvent* event) {
  QWidget::leaveEvent(event);
  m_pointerIn = false;
  m_markHovered.clear();
  update();
  emit pointerLeft();
  if (m_snapHooks.leave) {
    m_snapHooks.leave();
  }
}

void DraftingCanvas::keyPressEvent(QKeyEvent* event) {
  if (event->modifiers() == Qt::NoModifier || event->modifiers() == Qt::KeypadModifier) {
    if (event->key() == Qt::Key_Home) {
      zoomExtents();
      return;
    }
    // The constraint picked (mitcad#4753): Delete (Backspace too, as the
    // sketch's) deletes it, Esc lets it go.
    if (!m_markPicked.isEmpty() && (event->key() == Qt::Key_Delete || event->key() == Qt::Key_Backspace)) {
      const QString constraint = m_markPicked;
      clearConstraintPick();
      emit constraintDeleteRequested(constraint);
      return;
    }
    // The selection (mitcad#6791); the focus stays here.
    if ((event->key() == Qt::Key_Delete || event->key() == Qt::Key_Backspace) && m_selectHooks.erase &&
        m_selectHooks.erase()) {
      return;
    }
    if (event->key() == Qt::Key_Escape && !m_markPicked.isEmpty()) {
      clearConstraintPick();
      return;
    }
    if (event->key() == Qt::Key_Escape) {
      // A window being dragged is dropped, choosing nothing.
      if (m_bandFrom) {
        m_bandFrom.reset();
        m_banding = false;
        update();
        return;
      }
      emit escapePressed();
      return;
    }
  }
  // A key that a field open over the drawing (the in-place text editor, a
  // constraint's expression) had no use for comes up here, its parent:
  // Shift or Caps Lock pressed alone. The keyboard stays with the field
  // (mitcad#6765: the capitals typed next went to the command line, unseen
  // in the field, until Enter).
  const QWidget* focus = window()->focusWidget();
  const bool fieldTypes = focus != nullptr && focus != this && isAncestorOf(focus);
  if (!fieldTypes && m_keyTarget != nullptr && m_keyTarget->isVisible()) {
    m_keyTarget->setFocus(Qt::OtherFocusReason);
    QCoreApplication::sendEvent(m_keyTarget, event);
    return;
  }
  QWidget::keyPressEvent(event);
}

bool DraftingCanvas::event(QEvent* event) {
  // What is typed here goes on to the command line (keyPressEvent): its
  // shortcut offer taken first, as a text field takes it, so that no
  // window shortcut on the same letter runs instead (mitcad#5739: "rec"
  // opened Recent Commands by its R once the drawing stopped taking the
  // sketches' own keys, mitcad#5674).
  if (event->type() == QEvent::ShortcutOverride && m_keyTarget != nullptr && m_keyTarget->isVisible()) {
    const auto* key = static_cast<QKeyEvent*>(event);
    if (isDraftTypedKey(key->modifiers(), key->text())) {
      event->accept();
      return true;
    }
  }
  return QWidget::event(event);
}

bool DraftingCanvas::focusNextPrevChild(bool next) {
  // Tab takes the next of the entities under the last click (mitcad#4739)
  // where there are several; otherwise it moves the focus.
  if (next && m_selectHooks.cycle && m_selectHooks.cycle()) {
    return true;
  }
  return QWidget::focusNextPrevChild(next);
}

DraftConstraintLook DraftingCanvas::constraintLook(bool darkBackground) {
  // As the sketch draws its own (SketchOverlay): symbols and values in
  // light boxes with the view's ink, the lines of dimensions and the fully
  // constrained curves as on the background, conflicts in the error's
  // colors, the picked and hovered ones in the selection's and the
  // hover's.
  DraftConstraintLook look;
  look.guide = viewColor(ColorRole::SketchGuide, false);
  look.ink = viewColor(ColorRole::ViewInk, false);
  look.box = viewColor(ColorRole::Surface, false);
  look.conflict = themeColor(ColorRole::ErrorBorder, false);
  look.conflictFill = themeColor(ColorRole::ErrorFill, false);
  look.inactive = viewColor(ColorRole::SketchInactive, false);
  look.inactiveFill = viewColor(ColorRole::SketchInactiveFill, false);
  look.dimension = viewColor(ColorRole::SketchDimension, false);
  look.dimensionLines = viewColor(ColorRole::SketchDimension, darkBackground);
  look.fixed = viewColor(ColorRole::SketchFixed, darkBackground);
  look.selected = selectionColor();
  look.hovered = hoverColor();
  return look;
}

void DraftingCanvas::clearConstraintPick() {
  if (m_markPicked.isEmpty()) {
    return;
  }
  m_markPicked.clear();
  update();
}

void DraftingCanvas::paintConstraintMarks(QPainter& painter) {
  const DraftConstraintPlaced placed = placeDraftConstraintMarks(
      &painter, m_marks, [this](const QPointF& p) { return toWidget(p); }, QRectF(rect()),
      constraintLook(darkBackground()), m_markPicked, m_markHovered, nullptr);
  m_markHits = placed.hits;
  if (!m_marks.present) {
    m_loggedMarks.clear();
    m_loggedMarkPlaces.clear();
    return;
  }
  if (placed.text != m_loggedMarks) {
    m_loggedMarks = placed.text;
    qDebug().noquote() << QStringLiteral("Drafting constraints: %1").arg(placed.text);
  }
  if (!uiPlacesLogged()) {
    return;
  }
  // Each mark's place in the window, for the UI tests' clicks.
  QStringList places;
  for (const DraftConstraintHit& hit : placed.hits) {
    const QPoint at = mapTo(window(), hit.box.center().toPoint());
    places << (hit.dynamic ? QStringLiteral("Drafting constraint value %1 at %2,%3").arg(hit.name)
                           : QStringLiteral("Drafting constraint symbol %1 at %2,%3").arg(hit.kind))
                  .arg(at.x())
                  .arg(at.y());
  }
  const QString joined = places.join(QLatin1Char('\n'));
  if (joined != m_loggedMarkPlaces) {
    m_loggedMarkPlaces = joined;
    for (const QString& line : std::as_const(places)) {
      qDebug().noquote() << line;
    }
  }
}

void DraftingCanvas::editConstraint(const DraftConstraintHit& hit) {
  if (!m_markEditor.isNull()) {
    m_markEditor->close();
  }
  const QString constraint = hit.constraint;
  m_markEditor = openConstraintEditor(this, hit, [this, constraint](const QString& expression) {
    setFocus(Qt::OtherFocusReason);
    emit constraintEditRequested(constraint, expression);
  });
}

QLineEdit* DraftingCanvas::openConstraintEditor(QWidget* parent, const DraftConstraintHit& hit,
                                                std::function<void(const QString&)> commit) {
  auto* editor = new ConstraintEditor(parent);
  editor->setObjectName(QStringLiteral("draftConstraintEditor"));
  editor->setAccessibleName(tr("Constraint expression"));
  editor->setText(hit.expression);
  editor->selectAll();
  const double editorWidth = std::max(hit.box.width() + 40.0, 80.0);
  const double editorHeight = std::max(hit.box.height() + 4.0, static_cast<double>(editor->sizeHint().height()));
  editor->setGeometry(QRectF(hit.box.center().x() - editorWidth / 2.0, hit.box.center().y() - editorHeight / 2.0,
                             editorWidth, editorHeight)
                          .toRect());
  const QString before = hit.expression;
  connect(editor, &QLineEdit::returnPressed, editor, [editor, before, commit = std::move(commit)] {
    const QString text = editor->text().trimmed();
    editor->close();
    if (!text.isEmpty() && text != before && commit) {
      commit(text);
    }
  });
  editor->show();
  editor->setFocus(Qt::OtherFocusReason);
  qDebug().noquote() << QStringLiteral("Drafting constraint editor opened: %1").arg(hit.name);
  return editor;
}

void DraftingCanvas::logPlace() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  // The space's origin in the window, unrounded, for the driver's
  // expect-drafting-ink.
  const QPointF exact = toWidget(QPointF(0.0, 0.0)) + QPointF(mapTo(window(), QPoint(0, 0)));
  const QString place = QStringLiteral("Drafting view origin %1,%2 scale %3")
                            .arg(exact.x(), 0, 'f', 3)
                            .arg(exact.y(), 0, 'f', 3)
                            .arg(m_scale, 0, 'g', 9);
  if (place != m_loggedPlace) {
    m_loggedPlace = place;
    qDebug().noquote() << place;
  }
}

} // namespace mitcad::drawings
