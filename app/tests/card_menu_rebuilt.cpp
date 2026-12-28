// SPDX-License-Identifier: MIT
// The Start page's cards made again while a card's context menu is open
// (mitcad#7207: a crash after a card's menu on Windows). A read of the
// projects ends in the menu's own event loop; the old cards are deleted
// there, and with them the callback that is still running and the design its
// lambda holds. framework/KeptCallback keeps both until the call returned.
//
// A card with the menu callback as StartPage.cpp's RecentCard has it, in a
// page that makes its cards again as StartPage::showCards does. While the
// menu is open the cards are made again with other designs, the deferred
// deletions run (the old card is gone), and then the menu is dismissed or an
// entry is chosen: the entry runs once, on the design the menu was opened
// for; a dismissed menu does nothing.
//
// Deterministic without a sanitizer: the lambda holds a shared token beside
// the design, and the menu's function looks through a weak pointer of its
// own whether that lambda is still there before it reads the design. With a
// plain std::function member it is not, and the check fails.
#include "UnitTests.hpp"
#include "files/StartBrowser.hpp"
#include "framework/Dialogs.hpp"
#include "framework/KeptCallback.hpp"

#include <cstdio>
#include <functional>
#include <memory>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QContextMenuEvent>
#include <QCoreApplication>
#include <QKeyEvent>
#include <QMenu>
#include <QPoint>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVector>
#include <QWidget>

namespace {

namespace start = mitcad::start;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "card_menu_rebuilt.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

class Card : public QWidget {
public:
  Card(mitcad::KeptCallback<void(const QPoint&)> menu, QWidget* parent) : QWidget(parent), m_menu(std::move(menu)) {}

protected:
  void contextMenuEvent(QContextMenuEvent* event) override {
    event->accept();
    m_menu(event->globalPos());
  }

private:
  mitcad::KeptCallback<void(const QPoint&)> m_menu;
};

start::Card design(const QString& name) {
  start::Card card;
  card.name = name;
  card.path = QStringLiteral("/designs/") + name;
  card.key = name;
  return card;
}

class Page : public QWidget {
public:
  // As StartPage::showCards: the old cards hidden and deleted later.
  void showCards(const QVector<start::Card>& designs) {
    for (const QPointer<QWidget>& card : std::as_const(m_cards)) {
      if (card) {
        card->hide();
        card->deleteLater();
      }
    }
    m_cards.clear();
    for (const start::Card& each : designs) {
      const auto token = std::make_shared<int>(0);
      m_cards.append(new Card([this, each, token](const QPoint& global) { showMenu(each, token, global); }, this));
    }
  }
  QWidget* cardAt(int index) const { return m_cards.at(index).data(); }
  const QStringList& ran() const { return m_ran; }

private:
  // `card` is the lambda's own, on purpose: it lives as long as the lambda,
  // which `alive` watches.
  void showMenu(const start::Card& card, std::weak_ptr<int> alive, const QPoint& global) {
    QMenu menu(this);
    const QAction* open = menu.addAction(QStringLiteral("Open"));
    const QAction* pin = menu.addAction(QStringLiteral("Pin"));
    const QAction* remove = menu.addAction(QStringLiteral("Remove from List"));
    const QAction* chosen = mitcad::execMenu(&menu, global);
    CHECK(!alive.expired());
    if (alive.expired() || chosen == nullptr) {
      return; // nothing of a freed design is read
    }
    if (chosen == open) {
      m_ran << QStringLiteral("open ") + card.path;
    } else if (chosen == pin) {
      m_ran << QStringLiteral("pin ") + card.path;
    } else if (chosen == remove) {
      m_ran << QStringLiteral("remove ") + card.path;
    }
  }

  QVector<QPointer<QWidget>> m_cards;
  QStringList m_ran;
};

// The menu of a card asked for, the cards made again while it is open, then
// `entry` chosen ("" dismissed): what ran.
QStringList chooseAfterRebuild(const QString& entry) {
  Page page;
  page.showCards({design(QStringLiteral("gear.mitcad")), design(QStringLiteral("plate.mitcad"))});
  const QPointer<QWidget> asked = page.cardAt(0);
  bool rebuilt = false;
  bool chose = false;
  // In the menu's event loop: a read of the projects ends.
  QTimer::singleShot(0, &page, [&] {
    CHECK(QApplication::activePopupWidget() != nullptr);
    page.showCards({design(QStringLiteral("other.mitcad")), design(QStringLiteral("gear.mitcad"))});
    rebuilt = true;
    // After the deferred deletions, which that loop carries out.
    QTimer::singleShot(20, &page, [&] {
      CHECK(asked.isNull());
      auto* menu = qobject_cast<QMenu*>(QApplication::activePopupWidget());
      CHECK(menu != nullptr);
      if (menu == nullptr) {
        return;
      }
      chose = true;
      for (QAction* action : menu->actions()) {
        if (action->text() == entry) {
          menu->setActiveAction(action);
        }
      }
      QKeyEvent press(QEvent::KeyPress, entry.isEmpty() ? Qt::Key_Escape : Qt::Key_Return, Qt::NoModifier);
      QCoreApplication::sendEvent(menu, &press);
    });
  });
  QContextMenuEvent event(QContextMenuEvent::Mouse, QPoint(1, 1), QPoint(40, 40));
  QCoreApplication::sendEvent(asked.data(), &event);
  CHECK(rebuilt);
  CHECK(chose);
  CHECK(QApplication::activePopupWidget() == nullptr);
  return page.ran();
}

void rebuiltTests() {
  CHECK(chooseAfterRebuild(QString()).isEmpty());
  CHECK(chooseAfterRebuild(QStringLiteral("Open")) == QStringList{QStringLiteral("open /designs/gear.mitcad")});
  CHECK(chooseAfterRebuild(QStringLiteral("Pin")) == QStringList{QStringLiteral("pin /designs/gear.mitcad")});
  CHECK(chooseAfterRebuild(QStringLiteral("Remove from List")) ==
        QStringList{QStringLiteral("remove /designs/gear.mitcad")});
}

// The type itself: unset, called, and its owner gone during the call.
void callbackTests() {
  using Callback = mitcad::KeptCallback<int(int)>;
  CHECK(!Callback());
  CHECK(!Callback(std::function<int(int)>()));
  const Callback twice = [](int value) { return 2 * value; };
  CHECK(static_cast<bool>(twice));
  CHECK(twice(21) == 42);

  auto owner = std::make_unique<Callback>();
  *owner = [&owner, kept = std::make_shared<int>(7)](int value) {
    const std::weak_ptr<int> own = kept;
    owner.reset();
    return own.expired() ? 0 : *own.lock() + value;
  };
  CHECK((*owner)(1) == 8);
  CHECK(owner == nullptr);
}

} // namespace

int cardMenuRebuiltTests() {
  callbackTests();
  rebuiltTests();
  return failures;
}
MITCAD_UNIT_TEST(cardMenuRebuiltTests);
