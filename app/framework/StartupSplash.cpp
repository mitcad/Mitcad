// SPDX-License-Identifier: MIT
#include "StartupSplash.hpp"

#include <QApplication>
#include <QCursor>
#include <QElapsedTimer>
#include <QEvent>
#include <QFrame>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QIcon>
#include <QLabel>
#include <QScreen>
#include <QTimer>
#include <QVBoxLayout>
#include <QWindow>
#include <QtLogging>

#include "Theme.hpp"
#include "UiSizes.hpp"

namespace mitcad {
namespace {

// How long the start waits at most for the system to give the splash its
// place on the screen: without it there is nothing to draw on.
constexpr int kExposeMs = 250;

} // namespace

StartupSplash::StartupSplash() : QWidget(nullptr, Qt::SplashScreen | Qt::FramelessWindowHint) {
  setObjectName(QStringLiteral("startupSplash"));
  setWindowTitle(QStringLiteral("MitCad"));
  // Its end is never the last window's, which would end the application.
  setAttribute(Qt::WA_QuitOnClose, false);

  // The frame of the shared popups: the surface with a line around it.
  auto* outer = new QVBoxLayout(this);
  outer->setContentsMargins(0, 0, 0, 0);
  auto* frame = new QFrame;
  frame->setObjectName(QStringLiteral("startupSplashFrame"));
  setRoleStyleSheet(frame, ColorRole::Surface,
                    QStringLiteral("#startupSplashFrame { background: %1; border: 1px solid %2; }"), ColorRole::Line);
  outer->addWidget(frame);
  auto* row = new QHBoxLayout(frame);
  row->setContentsMargins(24, 20, 24, 20);
  row->setSpacing(16);
  auto* icon = new QLabel;
  icon->setPixmap(QApplication::windowIcon().pixmap(uiIconSize(48, 48), devicePixelRatioF()));
  row->addWidget(icon);
  auto* text = new QLabel(tr("Starting MitCad…"));
  text->setObjectName(QStringLiteral("startupSplashText"));
  setRoleStyleSheet(text, ColorRole::Text);
  row->addWidget(text);
  setAccessibleName(text->text());

  QApplication::instance()->installEventFilter(this);
}

StartupSplash::~StartupSplash() {
  if (!m_finished) {
    finish(); // the start ended early
  }
}

void StartupSplash::present() {
  adjustSize();
  const QScreen* screen = QGuiApplication::screenAt(QCursor::pos());
  if (screen == nullptr) {
    screen = QGuiApplication::primaryScreen();
  }
  if (screen != nullptr) {
    const QRect room = screen->availableGeometry();
    move(room.center() - QPoint(width() / 2, height() / 2));
  }
  show();
  QElapsedTimer clock;
  clock.start();
  while (windowHandle() != nullptr && !windowHandle()->isExposed() && clock.elapsed() < kExposeMs) {
    QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents, 10);
  }
  repaint();
  QCoreApplication::processEvents(QEventLoop::ExcludeUserInputEvents);
  qInfo().noquote() << QStringLiteral("Splash screen: shown");
}

void StartupSplash::bringToFront() {
  QWidget* front = QApplication::activeModalWidget();
  if (front == nullptr) {
    front = this;
  }
  if (front->isVisible()) {
    front->raise();
    front->activateWindow();
  }
}

void StartupSplash::finish() {
  m_finished = true;
  QApplication::instance()->removeEventFilter(this);
  hide();
  qInfo().noquote() << QStringLiteral("Splash screen: closed");
}

bool StartupSplash::eventFilter(QObject* watched, QEvent* event) {
  if ((event->type() == QEvent::Show || event->type() == QEvent::Hide) && watched != this &&
      watched->isWidgetType()) {
    const auto* widget = static_cast<QWidget*>(watched);
    if (widget->isWindow() && (widget->windowType() == Qt::Dialog || widget->windowType() == Qt::Sheet)) {
      if (event->type() == QEvent::Show) {
        hide();
      } else {
        // Once the dialog is gone, unless another is open or the first
        // window came at once.
        QTimer::singleShot(0, this, [this] {
          if (!m_finished && QApplication::activeModalWidget() == nullptr) {
            show();
          }
        });
      }
    }
  }
  return QWidget::eventFilter(watched, event);
}

} // namespace mitcad
