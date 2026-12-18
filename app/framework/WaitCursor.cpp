// SPDX-License-Identifier: MIT
#include "WaitCursor.hpp"

#include <utility>

#include <QApplication>
#include <QCursor>
#include <QEvent>
#include <QGuiApplication>
#include <QList>
#include <QObject>
#include <QWidget>
#include <QtLogging>

namespace mitcad {
namespace {

// The GUI thread's state.
int g_depth = 0;
QString g_last;            // the latest wait's job
bool g_checkPending = false; // a wait ended: the next idle check says what it found

// More than any real stack: a runaway loop stops here.
constexpr int kMostCleared = 64;

// A modal window shown while a guard held (mitcad#5211), with the arrow
// pushed for it on the override cursors' stack. The pointer is compared
// only, never followed: the window may be gone.
struct DialogOver {
  const QObject* window = nullptr;
};
QList<DialogOver> g_over;

bool isOver(const QObject* window) {
  for (const DialogOver& over : std::as_const(g_over)) {
    if (over.window == window) {
      return true;
    }
  }
  return false;
}

void followDialogs();

// The arrow over the window goes: it hid or went.
void backFrom(const QObject* window) {
  for (qsizetype i = 0; i < g_over.size(); ++i) {
    if (g_over.at(i).window == window) {
      g_over.removeAt(i);
      QApplication::restoreOverrideCursor();
      qDebug().noquote() << QStringLiteral("Wait cursor back after a dialog (depth %1)").arg(g_depth);
      followDialogs();
      return;
    }
  }
}

// Watches the windows shown while a guard holds (installed on the
// application only then, or while an arrow is up): a modal one gets the
// arrow over it, which goes when it hides or is deleted.
class DialogArrow final : public QObject {
public:
  bool eventFilter(QObject* watched, QEvent* event) override {
    const QEvent::Type type = event->type();
    if (type == QEvent::Show && g_depth > 0 && watched->isWidgetType()) {
      auto* widget = static_cast<QWidget*>(watched);
      if (widget->isWindow() && widget->isModal() && !isOver(widget)) {
        QApplication::setOverrideCursor(Qt::ArrowCursor);
        g_over.append({widget});
        qDebug().noquote() << QStringLiteral("Wait cursor yields to a dialog: %1 (depth %2)")
                                  .arg(QString::fromLatin1(widget->metaObject()->className()))
                                  .arg(g_depth);
        const QObject* window = widget;
        QObject::connect(widget, &QObject::destroyed, this, [window] { backFrom(window); });
      }
    } else if (type == QEvent::Hide && !g_over.isEmpty()) {
      backFrom(watched);
    }
    return false;
  }
};

DialogArrow* g_filter = nullptr;
bool g_filtering = false;

// The filter on while a guard holds or an arrow is up, off otherwise.
void followDialogs() {
  const bool needed = g_depth > 0 || !g_over.isEmpty();
  if (needed == g_filtering || QCoreApplication::instance() == nullptr) {
    return;
  }
  if (g_filter == nullptr) {
    g_filter = new DialogArrow; // kept for the run: removed, never deleted
  }
  if (needed) {
    QCoreApplication::instance()->installEventFilter(g_filter);
  } else {
    QCoreApplication::instance()->removeEventFilter(g_filter);
  }
  g_filtering = needed;
}

} // namespace

WaitCursor::WaitCursor(const QString& label, Nesting nesting) : m_label(label) {
  if (nesting == Nesting::Join && g_depth > 0) {
    return; // the longer step's guard holds the cursor
  }
  QApplication::setOverrideCursor(Qt::WaitCursor);
  m_held = true;
  m_depth = ++g_depth;
  g_last = label;
  qDebug().noquote() << QStringLiteral("Wait cursor on: %1 (depth %2)").arg(m_label).arg(m_depth);
  followDialogs();
}

WaitCursor::~WaitCursor() { release(); }

void WaitCursor::release() {
  if (!m_held) {
    return;
  }
  m_held = false;
  // The arrows of dialogs still shown stay on top: they are taken off, this
  // guard's cursor under them goes, and they are put back.
  const qsizetype over = g_over.size();
  for (qsizetype i = 0; i < over; ++i) {
    QApplication::restoreOverrideCursor();
  }
  QApplication::restoreOverrideCursor();
  for (qsizetype i = 0; i < over; ++i) {
    QApplication::setOverrideCursor(Qt::ArrowCursor);
  }
  qDebug().noquote() << QStringLiteral("Wait cursor off: %1 (depth %2)").arg(m_label).arg(m_depth);
  --g_depth;
  if (g_depth <= 0) {
    g_depth = 0;
    g_checkPending = true;
  }
  followDialogs();
}

int WaitCursor::depth() { return g_depth; }

int WaitCursor::dialogsOver() { return static_cast<int>(g_over.size()); }

int WaitCursor::recoverIfIdle() {
  if (g_depth > 0 || QApplication::activeModalWidget() != nullptr || QApplication::activePopupWidget() != nullptr ||
      QGuiApplication::mouseButtons() != Qt::NoButton) {
    return 0;
  }
  int cleared = 0;
  while (QGuiApplication::overrideCursor() != nullptr && cleared < kMostCleared) {
    QGuiApplication::restoreOverrideCursor();
    ++cleared;
  }
  // No modal window is open: an arrow kept for one is gone with the rest.
  g_over.clear();
  followDialogs();
  if (cleared > 0) {
    const QString job = g_last.isEmpty() ? QStringLiteral("an unknown wait") : g_last;
    qWarning().noquote() << QStringLiteral("Wait cursor left on after %1: cleared%2")
                                .arg(job, cleared > 1 ? QStringLiteral(" (%1 override cursors)").arg(cleared)
                                                      : QString());
    g_checkPending = true;
  }
  if (g_checkPending) {
    g_checkPending = false;
    qDebug().noquote() << QStringLiteral("Wait cursor at idle: none set");
  }
  return cleared;
}

bool WaitCursor::testHooks() {
  static const bool hooks = qEnvironmentVariableIntValue("MITCAD_TEST_WAIT_CURSOR") != 0;
  return hooks;
}

void WaitCursor::leaveOnForTest(const QString& label) {
  QApplication::setOverrideCursor(Qt::WaitCursor);
  g_last = label;
  qInfo().noquote() << QStringLiteral("Wait cursor left on for a test: %1").arg(label);
}

} // namespace mitcad
