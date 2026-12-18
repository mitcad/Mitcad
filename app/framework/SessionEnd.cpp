// SPDX-License-Identifier: MIT
#include "SessionEnd.hpp"

#include <utility>

#include <QAbstractNativeEventFilter>
#include <QByteArray>
#include <QCoreApplication>
#include <QEvent>
#include <QGuiApplication>
#include <QObject>
#include <QString>
#include <QtLogging>
#if QT_CONFIG(sessionmanager)
#include <QSessionManager>
#endif

namespace mitcad::session_end {
namespace {

struct State {
  std::function<void(bool)> writeRecovery;
  bool asked = false;  // the session is about to end (not cancelled since)
  bool ending = false; // it ends
};

State& state() {
  static State s;
  return s;
}

void write(bool ending) {
  if (state().writeRecovery) {
    state().writeRecovery(ending);
  }
}

void begin(const char* how) {
  if (state().ending) {
    return;
  }
  state().ending = true;
  state().asked = true;
  qInfo().noquote() << QStringLiteral("Session ends (%1): recovery copies kept, nothing asked")
                           .arg(QString::fromLatin1(how));
  write(true);
}

// The system's messages (Windows) and Qt's quit event, seen before Qt
// handles them; nothing is filtered out.
class Watcher : public QObject, public QAbstractNativeEventFilter {
public:
  explicit Watcher(QObject* parent) : QObject(parent) {}

  bool nativeEventFilter(const QByteArray& eventType, void* message, qintptr*) override {
    if (eventType == "windows_generic_MSG") {
      handle(win::sessionMessage(message));
    }
    return false;
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Quit && watched == QCoreApplication::instance()) {
      quitArrived();
    }
    return QObject::eventFilter(watched, event);
  }
};

} // namespace

void install(std::function<void(bool ending)> writeRecovery) {
  state().writeRecovery = std::move(writeRecovery);
  QCoreApplication* app = QCoreApplication::instance();
  if (app == nullptr ||
      app->findChild<QObject*>(QStringLiteral("mitcadSessionEnd"), Qt::FindDirectChildrenOnly) != nullptr) {
    return; // watched already: only the writer is another one
  }
  auto* watcher = new Watcher(app);
  watcher->setObjectName(QStringLiteral("mitcadSessionEnd"));
  app->installNativeEventFilter(watcher);
  app->installEventFilter(watcher);
#if QT_CONFIG(sessionmanager)
  if (auto* gui = qobject_cast<QGuiApplication*>(app)) {
    // Nothing asked here and the session's end never cancelled: the copies
    // are the answer.
    QObject::connect(gui, &QGuiApplication::commitDataRequest, watcher,
                     [](QSessionManager&) { handle(win::SessionMessage::Query); });
  }
#endif
}

bool ending() { return state().ending; }

void handle(win::SessionMessage message) {
  switch (message) {
  case win::SessionMessage::None:
    return;
  case win::SessionMessage::Query:
    // Sent to every top-level window: said and written once (a design
    // changed since is written again).
    if (!state().asked) {
      qInfo().noquote() << QStringLiteral("Session end asked: recovery copies written");
    }
    state().asked = true;
    write(state().ending);
    return;
  case win::SessionMessage::Ends:
    begin("the system ends it");
    return;
  case win::SessionMessage::Continues:
    if (state().asked || state().ending) {
      qInfo().noquote() << QStringLiteral("Session end cancelled: MitCad goes on");
    }
    state().asked = false;
    state().ending = false;
    return;
  }
}

void quitArrived() {
  if (state().asked) {
    begin("the session manager quits MitCad");
  }
}

void resetForTests() {
  state().writeRecovery = {};
  state().asked = false;
  state().ending = false;
}

} // namespace mitcad::session_end
