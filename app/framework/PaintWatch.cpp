// SPDX-License-Identifier: MIT
// Whether the widgets over the 3D view reach the screen (mitcad#2031): see
// PaintWatch.hpp.
#include "framework/PaintWatch.hpp"

#include <QBrush>
#include <QCoreApplication>
#include <QEvent>
#include <QGuiApplication>
#include <QOpenGLWidget>
#include <QPalette>
#include <QRect>
#include <QScreen>
#include <QStringList>
#include <QWidget>
#include <QWindow>
#include <QtLogging>

#include <algorithm>

namespace mitcad {

namespace {

QString scaleText(qreal ratio) { return QString::number(ratio, 'g', 3); }

// The last round's result (PaintWatch::lastCheck), of any window.
QString& lastCheckText() {
  static QString text;
  return text;
}

// "the window exposed, platform wayland" for the window `widget` is in.
QString exposureText(const QWidget* widget) {
  const QWindow* handle = widget != nullptr ? widget->window()->windowHandle() : nullptr;
  return QStringLiteral("%1, platform %2")
      .arg(handle == nullptr        ? QStringLiteral("the window has no native window")
           : handle->isExposed()    ? QStringLiteral("the window exposed")
                                    : QStringLiteral("the window not exposed"),
           QGuiApplication::platformName());
}

// "12,48 1000x121": `widget`'s place in its window.
QString placeText(const QWidget* widget) {
  const QRect place(widget->mapTo(widget->window(), QPoint(0, 0)), widget->size());
  return QStringLiteral("%1,%2 %3x%4").arg(place.x()).arg(place.y()).arg(place.width()).arg(place.height());
}

} // namespace

PaintWatch::PaintWatch(QOpenGLWidget* view, QObject* parent) : QObject(parent), m_view(view) {
  m_check.setSingleShot(true);
  m_check.setInterval(kCheckMs);
  connect(&m_check, &QTimer::timeout, this, &PaintWatch::finish);
  if (view != nullptr) {
    // Emitted once the window has composed the view with the widgets and
    // flushed the frame (Qt's QOpenGLWidget).
    connect(view, &QOpenGLWidget::frameSwapped, this, &PaintWatch::framePresented);
  }
}

PaintWatch::~PaintWatch() {
  if (m_filtering && QCoreApplication::instance() != nullptr) {
    QCoreApplication::instance()->removeEventFilter(this);
  }
  if (!m_repaintWindow.isNull()) {
    m_repaintWindow->removeEventFilter(this);
  }
}

bool PaintWatch::paintsOpaque(const QWidget* widget) {
  if (widget == nullptr || widget->graphicsEffect() != nullptr) {
    return false;
  }
  if (widget->testAttribute(Qt::WA_OpaquePaintEvent) || widget->testAttribute(Qt::WA_PaintOnScreen)) {
    return true;
  }
  const QPalette& palette = widget->palette();
  if (widget->autoFillBackground()) {
    const QBrush& fill = palette.brush(widget->backgroundRole());
    if (fill.style() != Qt::NoBrush && fill.isOpaque()) {
      return true;
    }
  }
  if (widget->isWindow() && !widget->testAttribute(Qt::WA_NoSystemBackground)) {
    const QBrush& fill = palette.brush(QPalette::Window);
    if (fill.style() != Qt::NoBrush && fill.isOpaque()) {
      return true;
    }
  }
  return false;
}

QRegion PaintWatch::opaqueChildren(const QWidget* widget, std::vector<const QWidget*>* covering) {
  QRegion region;
  if (widget == nullptr) {
    return region;
  }
  for (const QObject* object : widget->children()) {
    const auto* child = qobject_cast<const QWidget*>(object);
    if (child == nullptr || !child->isVisible() || child->isWindow()) {
      continue;
    }
    QRegion part;
    if (paintsOpaque(child)) {
      part = QRegion(child->rect());
      if (!child->mask().isEmpty()) {
        part &= child->mask();
      }
      if (!part.isEmpty() && covering != nullptr) {
        covering->push_back(child);
      }
    } else {
      part = opaqueChildren(child, covering);
      if (!child->mask().isEmpty()) {
        part &= child->mask();
      }
    }
    if (!part.isEmpty()) {
      region += part.translated(child->geometry().topLeft());
    }
  }
  return region & widget->rect();
}

std::vector<const QWidget*> PaintWatch::opaqueCover(const QWidget* window) {
  std::vector<const QWidget*> covering;
  if (window == nullptr || window->rect().isEmpty()) {
    return covering;
  }
  const QRegion opaque = opaqueChildren(window, &covering);
  if (!QRegion(window->rect()).subtracted(opaque).isEmpty()) {
    covering.clear();
  }
  return covering;
}

QString PaintWatch::widgetName(const QWidget* widget) const {
  const auto entry = std::find_if(m_entries.cbegin(), m_entries.cend(),
                                  [widget](const Entry& candidate) { return candidate.widget == widget; });
  if (entry != m_entries.cend()) {
    return entry->name;
  }
  return widget->objectName().isEmpty() ? QString::fromLatin1(widget->metaObject()->className())
                                        : widget->objectName();
}

void PaintWatch::watchWindowRepaints() {
  QWindow* window = viewWindow();
  if (window == m_repaintWindow.data()) {
    return;
  }
  if (!m_repaintWindow.isNull()) {
    m_repaintWindow->removeEventFilter(this);
  }
  m_repaintWindow = window;
  if (window != nullptr) {
    window->installEventFilter(this);
  }
}

void PaintWatch::windowRepaintRequested() {
  // Qt repaints the whole window right after this request (QWidgetWindow's
  // UpdateRequest): the round starts now, before those paints.
  const QWidget* top = topWidget();
  if (top == nullptr || !top->isVisible()) {
    return;
  }
  QStringList shown;
  for (const Entry& entry : m_entries) {
    if (!entry.widget.isNull() && entry.widget->isVisible()) {
      shown << entry.name;
    }
  }
  QStringList cover;
  for (const QWidget* widget : opaqueCover(top)) {
    cover << widgetName(widget);
  }
  // Once for each set of widgets shown and covering: a hover over the
  // title bar's buttons asks for a frame at each button.
  const QString key = shown.join(QLatin1Char(',')) + QLatin1Char('|') + cover.join(QLatin1Char(','));
  if (m_repaintRounds.contains(key)) {
    return;
  }
  m_repaintRounds.insert(key);
  start(QStringLiteral("after a repaint of the whole window"), false);
}

void PaintWatch::watch(QWidget* widget, const QString& name) {
  if (widget == nullptr) {
    return;
  }
  const bool known = std::any_of(m_entries.cbegin(), m_entries.cend(),
                                 [widget](const Entry& entry) { return entry.widget == widget; });
  if (!known) {
    Entry entry;
    entry.widget = widget;
    entry.name = name;
    m_entries.push_back(entry);
  }
}

void PaintWatch::arm(const QString& reason) {
  // After the layouts that the change queued (FloatingLayout's, the tool
  // bar's): what shows is placed by then.
  QTimer::singleShot(0, this, [this, reason] { start(reason); });
}

void PaintWatch::start(const QString& reason, bool repaint) {
  if (m_armed) {
    finish(); // the earlier round as far as it came
  }
  m_entries.erase(std::remove_if(m_entries.begin(), m_entries.end(),
                                 [](const Entry& entry) { return entry.widget.isNull(); }),
                  m_entries.end());
  m_reason = reason;
  m_armed = true;
  if (!m_filtering && QCoreApplication::instance() != nullptr) {
    QCoreApplication::instance()->installEventFilter(this);
    m_filtering = true;
  }
  watchWindowRepaints();
  // Whether opaque widgets cover the whole window (mitcad#4349).
  const QWidget* top = topWidget();
  const std::vector<const QWidget*> covering = opaqueCover(top);
  m_cover.clear();
  for (const QWidget* widget : covering) {
    m_cover << widgetName(widget);
  }
  // What Qt paints again of the window: all of it but its opaque widgets,
  // or all of it when they cover the window.
  const QRegion kept = covering.empty() && top != nullptr ? opaqueChildren(top) : QRegion();
  for (Entry& entry : m_entries) {
    entry.painted = false;
    entry.presented = false;
    entry.expected = entry.widget->isVisible();
    if (entry.expected && repaint) {
      // Painted again whether or not its content changed.
      entry.widget->update();
    } else if (entry.expected && top != nullptr) {
      // A repaint of the whole window: a widget inside an opaque one is
      // kept as it was drawn, unless the opaque ones cover the window.
      const QRect place(entry.widget->mapTo(top, QPoint(0, 0)), entry.widget->size());
      entry.expected = !QRegion(place).subtracted(kept).isEmpty();
    }
  }
  m_exposed = -1;
  logExposure();
  m_check.start();
  finishIfDone();
}

bool PaintWatch::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::UpdateRequest && watched == m_repaintWindow.data()) {
    // The window's own request for a frame (the title bar's buttons on
    // native Wayland): Qt repaints the whole window for it. Not while a
    // round runs, which sees that repaint already; never taken from Qt.
    if (!m_armed) {
      windowRepaintRequested();
    }
    return false;
  }
  if (!m_armed) {
    return false;
  }
  if (event->type() == QEvent::Paint) {
    if (auto* widget = qobject_cast<QWidget*>(watched)) {
      painted(widget);
    }
  } else if (event->type() == QEvent::Expose && watched == viewWindow()) {
    logExposure();
  }
  return false;
}

void PaintWatch::painted(QWidget* widget) {
  // The innermost watched widget that holds it.
  for (const QWidget* at = widget; at != nullptr; at = at->parentWidget()) {
    const auto entry = std::find_if(m_entries.begin(), m_entries.end(),
                                    [at](const Entry& candidate) { return candidate.widget == at; });
    if (entry == m_entries.end()) {
      if (at->isWindow()) {
        return;
      }
      continue;
    }
    if (entry->painted) {
      return;
    }
    entry->painted = true;
    entry->expected = true;
    const QWidget* shown = entry->widget.data();
    qInfo().noquote() << QStringLiteral("Painted: %1 at %2, scale %3 (%4)")
                             .arg(entry->name, placeText(shown), scaleText(shown->devicePixelRatioF()),
                                  exposureText(shown));
    // A widget in a window of its own (a windowed card) is not in the
    // view's frame; without a view nothing is presented through it.
    if (m_view.isNull() || shown->window() != m_view->window()) {
      entry->presented = true;
      finishIfDone();
    }
    return;
  }
}

void PaintWatch::framePresented() {
  if (!m_armed) {
    return;
  }
  QStringList names;
  for (Entry& entry : m_entries) {
    if (entry.painted && !entry.presented) {
      entry.presented = true;
      names << entry.name;
    }
  }
  if (!names.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Frame presented with: %1 (platform %2)")
                             .arg(names.join(QStringLiteral(", ")), QGuiApplication::platformName());
  }
  finishIfDone();
}

void PaintWatch::finishIfDone() {
  if (!m_armed) {
    return;
  }
  for (const Entry& entry : m_entries) {
    if (!entry.expected || entry.widget.isNull() || !entry.widget->isVisible()) {
      continue;
    }
    // Not painted while it has an unobscured part, or not presented yet.
    if (entry.painted ? !entry.presented : !entry.widget->visibleRegion().isEmpty()) {
      return;
    }
  }
  finish();
}

void PaintWatch::finish() {
  if (!m_armed) {
    return;
  }
  m_check.stop();
  m_armed = false;
  if (m_filtering && QCoreApplication::instance() != nullptr) {
    QCoreApplication::instance()->removeEventFilter(this);
    m_filtering = false;
  }
  QStringList presented;
  QStringList notPainted;
  QStringList notPresented;
  QStringList covered;
  // The same by name alone, for a report (lastCheck).
  QStringList notPaintedNames;
  QStringList coveredNames;
  for (const Entry& entry : m_entries) {
    if (!entry.expected || entry.widget.isNull() || !entry.widget->isVisible()) {
      continue; // not shown, or hidden meanwhile
    }
    if (!entry.painted && entry.widget->visibleRegion().isEmpty()) {
      // Shown, but other widgets or the window's edge leave nothing of it
      // to paint.
      covered << QStringLiteral("%1 (at %2)").arg(entry.name, placeText(entry.widget.data()));
      coveredNames << entry.name;
    } else if (!entry.painted) {
      notPainted << QStringLiteral("%1 (shown at %2)").arg(entry.name, placeText(entry.widget.data()));
      notPaintedNames << entry.name;
    } else if (!entry.presented) {
      notPresented << entry.name;
    } else {
      presented << entry.name;
    }
  }
  QStringList parts;
  if (!presented.isEmpty()) {
    parts << QStringLiteral("painted and presented: %1").arg(presented.join(QStringLiteral(", ")));
  }
  if (!notPainted.isEmpty()) {
    parts << QStringLiteral("not painted: %1").arg(notPainted.join(QStringLiteral(", ")));
  }
  if (!notPresented.isEmpty()) {
    parts << QStringLiteral("painted, not presented: %1").arg(notPresented.join(QStringLiteral(", ")));
  }
  if (!covered.isEmpty()) {
    parts << QStringLiteral("shown but covered: %1").arg(covered.join(QStringLiteral(", ")));
  }
  if (parts.isEmpty()) {
    parts << QStringLiteral("nothing shown");
  }
  // Opaque widgets over all of the window, which a repaint of the whole
  // window leaves blank (mitcad#4349).
  const QString coverText = QStringLiteral("opaque widgets cover the whole window: %1");
  if (!m_cover.isEmpty()) {
    parts << coverText.arg(m_cover.join(QStringLiteral(", ")));
  }
  QStringList named;
  const auto name = [&named](const QString& what, const QStringList& names) {
    if (!names.isEmpty()) {
      named << QStringLiteral("%1: %2").arg(what, names.join(QStringLiteral(", ")));
    }
  };
  name(QStringLiteral("painted and presented"), presented);
  name(QStringLiteral("not painted"), notPaintedNames);
  name(QStringLiteral("painted, not presented"), notPresented);
  name(QStringLiteral("shown but covered"), coveredNames);
  if (!m_cover.isEmpty()) {
    named << coverText.arg(m_cover.join(QStringLiteral(", ")));
  }
  lastCheckText() = QStringLiteral("%1: %2").arg(
      m_reason, named.isEmpty() ? QStringLiteral("nothing shown") : named.join(QStringLiteral("; ")));
  qInfo().noquote() << QStringLiteral("Paint check %1: %2 (%3)")
                           .arg(m_reason, parts.join(QStringLiteral("; ")), windowText());
}

QString PaintWatch::lastCheck() { return lastCheckText(); }

bool PaintWatch::requestWindowRepaint() {
  watchWindowRepaints();
  if (m_repaintWindow.isNull()) {
    return false;
  }
  m_repaintRounds.clear();
  // Qt's QWidgetWindow answers the request with a repaint of the whole
  // window, after the event filter has started the round.
  m_repaintWindow->requestUpdate();
  return true;
}

const QWidget* PaintWatch::topWidget() const {
  const QWidget* reference = m_view.data();
  if (reference == nullptr) {
    for (const Entry& entry : m_entries) {
      if (!entry.widget.isNull()) {
        reference = entry.widget.data();
        break;
      }
    }
  }
  return reference != nullptr ? reference->window() : nullptr;
}

QWindow* PaintWatch::viewWindow() const {
  const QWidget* top = topWidget();
  return top != nullptr ? top->windowHandle() : nullptr;
}

QString PaintWatch::windowText() const {
  const QWindow* handle = viewWindow();
  QString text = handle == nullptr        ? QStringLiteral("the window has no native window")
                 : handle->isExposed()    ? QStringLiteral("the window exposed")
                                          : QStringLiteral("the window not exposed");
  text += QStringLiteral(", platform %1").arg(QGuiApplication::platformName());
  if (handle != nullptr) {
    text += QStringLiteral(", scale %1").arg(scaleText(handle->devicePixelRatio()));
  }
  if (m_view.isNull()) {
    text += QStringLiteral("; no 3D view, a paint counts as presented");
  }
  return text;
}

void PaintWatch::logExposure() {
  const QWindow* handle = viewWindow();
  if (handle == nullptr) {
    return;
  }
  const int exposed = handle->isExposed() ? 1 : 0;
  if (exposed == m_exposed) {
    return;
  }
  m_exposed = exposed;
  QString screenText;
  if (const QScreen* screen = handle->screen()) {
    const QSize pixels = screen->geometry().size() * screen->devicePixelRatio();
    screenText = QStringLiteral(" on a %1x%2 screen").arg(pixels.width()).arg(pixels.height());
  }
  qInfo().noquote() << QStringLiteral("Window exposed: %1, %2x%3 at scale %4%5 (platform %6)")
                           .arg(exposed != 0 ? QStringLiteral("yes") : QStringLiteral("no"))
                           .arg(handle->width())
                           .arg(handle->height())
                           .arg(scaleText(handle->devicePixelRatio()), screenText, QGuiApplication::platformName());
}

} // namespace mitcad
