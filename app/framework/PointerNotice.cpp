// SPDX-License-Identifier: MIT
#include "PointerNotice.hpp"

#include <algorithm>
#include <limits>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAccessible>
#include <QApplication>
#include <QContextMenuEvent>
#include <QCursor>
#include <QElapsedTimer>
#include <QEvent>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QIcon>
#include <QInputEvent>
#include <QKeyEvent>
#include <QLabel>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPainterPath>
#include <QPen>
#include <QPixmap>
#include <QPolygon>
#include <QRegion>
#include <QResizeEvent>
#include <QScreen>
#include <QSettings>
#include <QVariant>
#include <QVector>
#include <QWindow>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "UiSizes.hpp"

namespace mitcad {
namespace {

constexpr const char* kOnKey = "view/pointerWarnings/on";
constexpr const char* kMsKey = "view/pointerWarnings/ms";
constexpr const char* kPlaceKey = "view/pointerWarnings/position";

// Between the notice and what it keeps clear of.
constexpr int kGap = 4;
// Auto's zone around the point where an action was asked for, and the
// margin around its target.
constexpr int kZoneWidth = 96;
constexpr int kZoneHeight = 48;
constexpr int kTargetMargin = 4;
// How long a press (or a menu's entry chosen after it) stays the origin of
// what is posted: a refusal comes at once.
constexpr qint64 kOriginMs = 2000;
// The notice's text wraps at this width.
constexpr int kTextWidth = 360;

// How far `rect` is from `point`, squared (0 inside it).
qint64 distanceSquared(const QPoint& point, const QRect& rect) {
  const qint64 dx = std::max({rect.left() - point.x(), 0, point.x() - rect.right()});
  const qint64 dy = std::max({rect.top() - point.y(), 0, point.y() - rect.bottom()});
  return dx * dx + dy * dy;
}

// The row or item at `global` in `widget`: an item view's row across its
// viewport, a button's own rectangle; invalid for anything else.
QRect targetAt(QWidget* widget, const QPoint& global) {
  if (widget == nullptr) {
    return QRect();
  }
  if (auto* view = qobject_cast<QAbstractItemView*>(widget->parentWidget());
      view != nullptr && view->viewport() == widget) {
    const QModelIndex index = view->indexAt(widget->mapFromGlobal(global));
    if (index.isValid()) {
      QRect row = view->visualRect(index);
      row.setLeft(0);
      row.setRight(widget->width() - 1);
      return QRect(widget->mapToGlobal(row.topLeft()), row.size());
    }
    return QRect();
  }
  if (qobject_cast<QAbstractButton*>(widget) != nullptr) {
    return QRect(widget->mapToGlobal(QPoint(0, 0)), widget->size());
  }
  return QRect();
}

bool inMenu(const QWidget* widget) {
  for (const QWidget* up = widget; up != nullptr; up = up->parentWidget()) {
    if (qobject_cast<const QMenu*>(up) != nullptr) {
      return true;
    }
  }
  return false;
}

// Captures where each press and context menu was, before what it asks for
// runs (mitcad#4510).
class OriginTracker : public QObject {
public:
  static OriginTracker& instance() {
    static OriginTracker* tracker = new OriginTracker(qApp);
    return *tracker;
  }

  std::optional<PointerOrigin> recent(const QWidget* window) const {
    if (m_origin.widget.isNull() || !belongsToWindow(m_origin.widget, window)) {
      return std::nullopt;
    }
    const qint64 now = m_clock.elapsed();
    const bool fresh = now - m_pressedAt <= kOriginMs;
    // A menu's entry chosen a moment ago, the menu opened by that press.
    const bool chosen = m_chosenAt >= m_pressedAt && now - m_chosenAt <= kOriginMs;
    if (!fresh && !chosen) {
      return std::nullopt;
    }
    return m_origin;
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    switch (event->type()) {
    case QEvent::MouseButtonPress:
    case QEvent::MouseButtonDblClick:
    case QEvent::ContextMenu:
    case QEvent::MouseButtonRelease:
    case QEvent::KeyPress:
      note(watched, event);
      break;
    default:
      break;
    }
    return QObject::eventFilter(watched, event);
  }

private:
  explicit OriginTracker(QObject* parent) : QObject(parent) {
    m_clock.start();
    qApp->installEventFilter(this);
  }

  void note(QObject* watched, QEvent* event) {
    auto* widget = qobject_cast<QWidget*>(watched);
    if (widget == nullptr) {
      return; // the same event reaches the widget too
    }
    const bool menu = inMenu(widget);
    if (event->type() == QEvent::MouseButtonRelease || event->type() == QEvent::KeyPress) {
      // An entry of a menu chosen: what it runs comes from the press that
      // opened the menu.
      if (menu) {
        const bool choice = event->type() == QEvent::MouseButtonRelease ||
                            static_cast<QKeyEvent*>(event)->key() == Qt::Key_Return ||
                            static_cast<QKeyEvent*>(event)->key() == Qt::Key_Enter;
        if (choice) {
          m_chosenAt = m_clock.elapsed();
        }
      }
      return;
    }
    if (menu) {
      return; // a press in a menu is no origin
    }
    QPoint global;
    if (event->type() == QEvent::ContextMenu) {
      global = static_cast<QContextMenuEvent*>(event)->globalPos();
    } else {
      global = static_cast<QMouseEvent*>(event)->globalPosition().toPoint();
    }
    // The same event goes on to the parents a child ignored it for, at
    // once: the first, innermost widget's place counts.
    const qint64 now = m_clock.elapsed();
    if (event == m_event && event->type() == m_type && global == m_origin.pointer && now - m_pressedAt < 50) {
      return;
    }
    m_event = event;
    m_type = event->type();
    m_origin.pointer = global;
    m_origin.widget = widget;
    m_origin.target = targetAt(widget, global);
    m_pressedAt = now;
  }

  QElapsedTimer m_clock;
  PointerOrigin m_origin;
  qint64 m_pressedAt = -kOriginMs - 1;
  qint64 m_chosenAt = -kOriginMs - 1;
  const QEvent* m_event = nullptr; // compared only, never read
  QEvent::Type m_type = QEvent::None;
};

} // namespace

QString pointerNoticePlaceId(PointerNoticePlace place) {
  return place == PointerNoticePlace::Close ? QStringLiteral("close") : QStringLiteral("auto");
}

std::optional<PointerNoticePlace> pointerNoticePlaceFromId(const QString& id) {
  if (id == QLatin1String("close")) {
    return PointerNoticePlace::Close;
  }
  if (id == QLatin1String("auto")) {
    return PointerNoticePlace::Auto;
  }
  return std::nullopt;
}

QString PointerWarnings::describe() const {
  return QStringLiteral("%1, %2 ms, %3")
      .arg(on ? QStringLiteral("on") : QStringLiteral("off"))
      .arg(ms)
      .arg(pointerNoticePlaceId(place));
}

PointerWarnings savedPointerWarnings() {
  const QSettings settings;
  PointerWarnings warnings;
  warnings.on = settings.value(QLatin1String(kOnKey), false).toBool();
  bool number = false;
  const int ms = settings.value(QLatin1String(kMsKey), PointerWarnings::kDefaultMs).toInt(&number);
  warnings.ms = number ? std::clamp(ms, PointerWarnings::kMinMs, PointerWarnings::kMaxMs) : PointerWarnings::kDefaultMs;
  warnings.place = pointerNoticePlaceFromId(settings.value(QLatin1String(kPlaceKey)).toString())
                       .value_or(PointerNoticePlace::Auto);
  return warnings;
}

bool savePointerWarnings(const PointerWarnings& warnings) {
  if (warnings == savedPointerWarnings()) {
    return false;
  }
  QSettings settings;
  settings.setValue(QLatin1String(kOnKey), warnings.on);
  settings.setValue(QLatin1String(kMsKey), std::clamp(warnings.ms, PointerWarnings::kMinMs, PointerWarnings::kMaxMs));
  settings.setValue(QLatin1String(kPlaceKey), pointerNoticePlaceId(warnings.place));
  return true;
}

QRect pointerCursorBox(const QPoint& pointer) {
  // An arrow's hot spot is its tip, the arrow reaching about 20 x 28 px
  // down and right; a cross is centred on it.
  return QRect(pointer.x() - 12, pointer.y() - 12, 36, 40);
}

QRect pointerProtectedZone(const QPoint& pointer, const QRect& target) {
  QRect zone(pointer.x() - kZoneWidth / 2, pointer.y() - kZoneHeight / 2, kZoneWidth, kZoneHeight);
  if (target.isValid()) {
    zone |= target.adjusted(-kTargetMargin, -kTargetMargin, kTargetMargin, kTargetMargin);
  }
  return zone;
}

std::optional<QRect> placePointerNotice(const QSize& size, const QPoint& pointer, const QRect& cursor,
                                        const QRect& zone, const QRect& available, PointerNoticePlace place) {
  if (size.isEmpty() || !available.isValid() || size.width() > available.width() ||
      size.height() > available.height()) {
    return std::nullopt;
  }
  QVector<QRect> obstacles{cursor};
  if (place == PointerNoticePlace::Auto && zone.isValid()) {
    obstacles << zone;
  }
  // Beside each, and beside all of them together.
  QVector<QRect> around = obstacles;
  if (obstacles.size() > 1) {
    around << (obstacles[0] | obstacles[1]);
  }
  const int w = size.width();
  const int h = size.height();
  const auto clampX = [&](int x) { return std::clamp(x, available.left(), available.right() - w + 1); };
  const auto clampY = [&](int y) { return std::clamp(y, available.top(), available.bottom() - h + 1); };
  std::optional<QRect> best;
  qint64 bestDistance = std::numeric_limits<qint64>::max();
  for (const QRect& beside : around) {
    const QRect candidates[] = {
        QRect(QPoint(clampX(pointer.x() - w / 2), beside.top() - kGap - h), size),   // above
        QRect(QPoint(clampX(pointer.x() - w / 2), beside.bottom() + 1 + kGap), size), // below
        QRect(QPoint(beside.right() + 1 + kGap, clampY(pointer.y() - h / 2)), size),  // right
        QRect(QPoint(beside.left() - kGap - w, clampY(pointer.y() - h / 2)), size),   // left
    };
    for (const QRect& candidate : candidates) {
      if (!available.contains(candidate)) {
        continue;
      }
      if (std::any_of(obstacles.cbegin(), obstacles.cend(),
                      [&candidate](const QRect& obstacle) { return obstacle.intersects(candidate); })) {
        continue;
      }
      const qint64 distance = distanceSquared(pointer, candidate);
      if (distance < bestDistance) {
        bestDistance = distance;
        best = candidate;
      }
    }
  }
  return best;
}

void installPointerOriginTracker() { OriginTracker::instance(); }

std::optional<PointerOrigin> pointerOrigin(const QWidget* window) {
  if (window == nullptr) {
    return std::nullopt;
  }
  if (std::optional<PointerOrigin> pressed = OriginTracker::instance().recent(window)) {
    return pressed;
  }
  // Where the pointer is now (a key, a panel's field): over one of the
  // window's own, while the application is in use.
  if (QApplication::activeWindow() == nullptr) {
    return std::nullopt;
  }
  const QPoint here = QCursor::pos();
  QWidget* under = QApplication::widgetAt(here);
  if (under == nullptr || inMenu(under) || !belongsToWindow(under, window)) {
    return std::nullopt;
  }
  return PointerOrigin{here, targetAt(under, here), under};
}

bool belongsToWindow(const QWidget* widget, const QWidget* window) {
  for (const QWidget* up = widget; up != nullptr; up = up->parentWidget()) {
    if (up == window) {
      return true;
    }
  }
  return false;
}

// ---------------------------------------------------------------------------
// PointerNotice

PointerNotice::PointerNotice(QWidget* owner)
    : QFrame(owner, Qt::ToolTip | Qt::FramelessWindowHint | Qt::WindowDoesNotAcceptFocus |
                        Qt::WindowTransparentForInput) {
  setObjectName(QStringLiteral("pointerNotice"));
  setAttribute(Qt::WA_ShowWithoutActivating);
  setAttribute(Qt::WA_TransparentForMouseEvents);
  setFocusPolicy(Qt::NoFocus);
  auto* row = new QHBoxLayout(this);
  row->setContentsMargins(10, 6, 10, 6);
  row->setSpacing(8);
  m_icon = new QLabel;
  m_icon->setAlignment(Qt::AlignTop);
  row->addWidget(m_icon, 0, Qt::AlignTop);
  m_text = new QLabel;
  m_text->setObjectName(QStringLiteral("pointerNoticeText"));
  m_text->setWordWrap(true);
  m_text->setTextFormat(Qt::PlainText);
  row->addWidget(m_text, 1);
  m_timer.setSingleShot(true);
  connect(&m_timer, &QTimer::timeout, this, [this] { dismiss(); });
  hide();
}

bool PointerNotice::present(const QString& text, NoticeLevel level, const PointerOrigin& origin,
                            const PointerWarnings& warnings) {
  m_timer.stop();
  m_level = level;
  // The message as the band shows it: the level's icon and word, the text
  // on one line before it wraps here.
  const QString shown = noticeLevelText(level, text.simplified());
  QScreen* screen = QGuiApplication::screenAt(origin.pointer);
  if (screen == nullptr && !origin.widget.isNull()) {
    screen = origin.widget->screen();
  }
  if (screen == nullptr) {
    qDebug().noquote() << QStringLiteral("Pointer notice: none (no room) %1 %2")
                              .arg(noticeLevelName(level), logname::text(text));
    dismiss();
    return false;
  }
  // On the display of the pointer before it is measured: its scale.
  create();
  if (QWindow* handle = windowHandle(); handle != nullptr && handle->screen() != screen) {
    handle->setScreen(screen);
  }
  const int side = fontMetrics().height();
  const QIcon icon = noticeIcon(level);
  if (icon.isNull()) {
    m_icon->clear();
    m_icon->hide();
  } else {
    m_icon->setPixmap(icon.pixmap(QSize(side, side), screen->devicePixelRatio()));
    m_icon->show();
  }
  m_text->setText(shown);
  const QRect available = screen->availableGeometry();
  const int wrap = std::min(kTextWidth, std::max(120, available.width() / 2));
  m_text->setMaximumWidth(std::min(wrap, m_text->fontMetrics().horizontalAdvance(shown) + 2));
  m_text->setMinimumWidth(std::min(wrap, m_text->fontMetrics().horizontalAdvance(shown) + 2));
  setAccessibleName(noticeLevelWord(level).isEmpty() ? tr("Message") : noticeLevelWord(level));
  setAccessibleDescription(shown);
  layout()->activate();
  adjustSize();
  const QRect zone = pointerProtectedZone(origin.pointer, origin.target);
  const std::optional<QRect> place = placePointerNotice(size(), origin.pointer, pointerCursorBox(origin.pointer),
                                                        zone, available, warnings.place);
  if (!place) {
    qDebug().noquote() << QStringLiteral("Pointer notice: none (no room) %1 %2")
                              .arg(noticeLevelName(level), logname::text(text));
    dismiss();
    return false;
  }
  setGeometry(*place);
  show();
  raise();
  update();
  // Read out as an alert, as a message box's text would be.
  QAccessibleEvent alert(this, QAccessible::Alert);
  QAccessible::updateAccessibility(&alert);
  m_timer.start(warnings.ms);
  if (warnings.place == PointerNoticePlace::Auto) {
    qDebug().noquote() << QStringLiteral("Pointer notice place: protected %1,%2 %3x%4")
                              .arg(zone.x())
                              .arg(zone.y())
                              .arg(zone.width())
                              .arg(zone.height());
  }
  qDebug().noquote() << QStringLiteral("Pointer notice: %1 %2 at %3,%4 %5x%6 near %7,%8 (%9, %10 ms)")
                            .arg(noticeLevelName(level), logname::text(text))
                            .arg(place->x())
                            .arg(place->y())
                            .arg(place->width())
                            .arg(place->height())
                            .arg(origin.pointer.x())
                            .arg(origin.pointer.y())
                            .arg(pointerNoticePlaceId(warnings.place))
                            .arg(warnings.ms);
  return true;
}

void PointerNotice::dismiss() {
  m_timer.stop();
  if (isHidden()) {
    return;
  }
  hide();
  qDebug().noquote() << QStringLiteral("Pointer notice: closed");
}

void PointerNotice::paintEvent(QPaintEvent* event) {
  Q_UNUSED(event);
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  QColor fill = noticeFill(m_level, palette());
  if (!fill.isValid()) {
    fill = palette().color(QPalette::ToolTipBase);
  }
  // The fill over the window's own colour: a light fill of the level is
  // see-through by design.
  const QRectF box = QRectF(rect()).adjusted(0.5, 0.5, -0.5, -0.5);
  QPainterPath path;
  path.addRoundedRect(box, kControlRadius, kControlRadius);
  painter.fillPath(path, palette().color(QPalette::Window));
  painter.fillPath(path, fill);
  painter.setPen(QPen(noticeColor(m_level, palette()), 1.0));
  painter.drawPath(path);
}

void PointerNotice::resizeEvent(QResizeEvent* event) {
  QFrame::resizeEvent(event);
  // Rounded as a control without a see-through window, which not every
  // desktop draws.
  QPainterPath path;
  path.addRoundedRect(QRectF(rect()), kControlRadius, kControlRadius);
  setMask(QRegion(path.toFillPolygon().toPolygon()));
}

} // namespace mitcad
