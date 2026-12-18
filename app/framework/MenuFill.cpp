// SPDX-License-Identifier: MIT
#include "MenuFill.hpp"

#include <memory>
#include <utility>

#include <QMenu>
#include <QObject>
#include <QPointer>
#include <QTimer>
#include <QtLogging>

namespace mitcad {

void fillMenuWhenShown(QMenu* menu, const QString& name, const MenuReads& reads, std::function<void()> fill) {
  if (menu == nullptr || !fill) {
    return;
  }
  struct State {
    bool filled = false;
    bool pending = false; // a fill after the opening is on its way
  };
  const auto state = std::make_shared<State>();
  const QPointer<QMenu> guard(menu);
  const auto run = [guard, state, fill = std::move(fill)] {
    state->pending = false;
    if (!guard || state->filled) {
      return;
    }
    state->filled = true;
    fill();
  };
  QObject::connect(menu, &QMenu::aboutToShow, menu, [menu, name, reads, state, run] {
    if (state->filled || state->pending) {
      return;
    }
    if (!reads.now || reads.now()) {
      run(); // nothing to wait for: no event loop runs in the reads
      return;
    }
    // Not inside the opening (mitcad#5273): the reads wait there.
    state->pending = true;
    const bool held = reads.held && reads.held() && reads.whenIdle;
    qDebug().noquote() << QStringLiteral("Menu %1 fills after it opens: %2")
                              .arg(name, held ? QStringLiteral("a job computes the model")
                                              : QStringLiteral("a job gives way to the reads first"));
    if (held) {
      reads.whenIdle(menu, run);
    } else {
      QTimer::singleShot(0, menu, run);
    }
  });
}

} // namespace mitcad
