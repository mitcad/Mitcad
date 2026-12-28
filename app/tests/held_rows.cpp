// SPDX-License-Identifier: MIT
// Rows made again while one of them is held down (framework/HeldRows.hpp):
// the Start page's groups lost a click when a read of the projects ended
// between its press and its release, as the pressed row was replaced.
//
// A list of buttons that makes its rows again as StartGroups does. With a
// row pressed the rows stay; its release clicks it, and then the new rows
// come, once. A press let go outside the row clicks nothing and brings the
// new rows as well. A click that makes the rows again itself leaves none to
// make. Without a press, and with the pressed row hidden (no release comes
// to it), the rows are made at once.
//
// The Start page's cards (mitcad#7274) add a part with a press of its own,
// the star, during which the card is not down, and a button on the card,
// Remove: the rows stay for each, and what was pressed runs once. A right
// press holds nothing: the cards are made again while a card's menu is open
// (tests/card_menu_rebuilt.cpp).
//
// A card's press that becomes a drag (files/StartCardDrag.hpp, mitcad#7542)
// gives the card no release: the drag's end brings the new cards, let go
// beside every folder or canceled, whether the read ended before the drag
// began or during it.
#include "UnitTests.hpp"
#include "files/StartCardDrag.hpp"
#include "framework/HeldRows.hpp"

#include <algorithm>
#include <cstdio>
#include <functional>
#include <utility>

#include <QAbstractButton>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QEventLoop>
#include <QList>
#include <QMouseEvent>
#include <QPaintEvent>
#include <QPoint>
#include <QPointF>
#include <QPointer>
#include <QString>
#include <QStringList>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "held_rows.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::HeldRows;

constexpr int kWidth = 100;
constexpr int kHeight = 20;
constexpr int kLimitMs = 5000;

class Row : public QAbstractButton {
public:
  Row(const QString& name, QWidget* parent) : QAbstractButton(parent) { setText(name); }

protected:
  void paintEvent(QPaintEvent*) override {}
};

class List : public QWidget {
public:
  List() : m_held(this, [this] { rebuild(); }) { resize(kWidth, 10 * kHeight); }

  // What a read of the projects brings.
  void setNames(const QStringList& names) {
    m_names = names;
    rebuild();
  }

  void rebuild() {
    const bool held = std::any_of(m_rows.cbegin(), m_rows.cend(),
                                  [](const QPointer<QAbstractButton>& row) { return HeldRows::down(row.data()); });
    if (m_held.putOff(held)) {
      return;
    }
    ++made;
    for (const QPointer<QAbstractButton>& row : m_rows) {
      if (row) {
        row->hide();
        row->deleteLater();
      }
    }
    m_rows.clear();
    for (const QString& name : m_names) {
      auto* row = new Row(name, this);
      row->setGeometry(0, static_cast<int>(m_rows.size()) * kHeight, kWidth, kHeight);
      row->setVisible(true);
      connect(row, &QAbstractButton::clicked, this, [this, name] {
        clicked << name;
        if (rebuildOnClick) {
          rebuild();
        }
      });
      m_held.watch(row);
      m_rows << row;
    }
  }

  QAbstractButton* rowAt(int index) const { return m_rows.at(index).data(); }
  QStringList shown() const {
    QStringList names;
    for (const QPointer<QAbstractButton>& row : m_rows) {
      names << (row ? row->text() : QStringLiteral("(gone)"));
    }
    return names;
  }

  int made = 0;
  bool rebuildOnClick = false;
  QStringList clicked;

private:
  QStringList m_names;
  QList<QPointer<QAbstractButton>> m_rows;
  HeldRows m_held;
};

const QPointF kInside(10, 10);
const QPointF kOutside(10, 5 * kHeight);

void send(QWidget* row, QEvent::Type type, const QPointF& at) {
  const Qt::MouseButton button = type == QEvent::MouseMove ? Qt::NoButton : Qt::LeftButton;
  const Qt::MouseButtons buttons = type == QEvent::MouseButtonRelease ? Qt::NoButton : Qt::LeftButton;
  QMouseEvent event(type, at, row->mapToGlobal(at), button, buttons, Qt::NoModifier);
  QCoreApplication::sendEvent(row, &event);
}

// The events until the rows were made `count` times.
bool waitMade(const List& list, int count) {
  QElapsedTimer clock;
  clock.start();
  while (list.made < count && clock.elapsed() < kLimitMs) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
  }
  return list.made == count;
}

const QStringList kBefore{QStringLiteral("Shop"), QStringLiteral("Team")};
const QStringList kAfter{QStringLiteral("Bird feeder"), QStringLiteral("Shop"), QStringLiteral("Team")};

void clickTests() {
  List list;
  list.show();
  list.setNames(kBefore);
  CHECK(list.made == 1);
  const QPointer<QAbstractButton> pressed = list.rowAt(0);
  send(pressed, QEvent::MouseButtonPress, kInside);
  CHECK(pressed->isDown());
  // The read ends here; twice, as two may.
  list.setNames(kBefore);
  list.setNames(kAfter);
  QCoreApplication::processEvents();
  CHECK(list.made == 1);
  CHECK(list.shown() == kBefore);
  CHECK(!pressed.isNull());
  if (pressed.isNull()) {
    return;
  }
  send(pressed, QEvent::MouseButtonRelease, kInside);
  CHECK(list.clicked == QStringList{QStringLiteral("Shop")});
  CHECK(waitMade(list, 2));
  CHECK(list.shown() == kAfter);
  // Once, and the new rows take a click as well.
  QCoreApplication::processEvents();
  CHECK(list.made == 2);
  send(list.rowAt(0), QEvent::MouseButtonPress, kInside);
  send(list.rowAt(0), QEvent::MouseButtonRelease, kInside);
  CHECK(list.clicked == (QStringList{QStringLiteral("Shop"), QStringLiteral("Bird feeder")}));
  QCoreApplication::processEvents();
  CHECK(list.made == 2); // none was due
}

void letGoOutsideTests() {
  List list;
  list.show();
  list.setNames(kBefore);
  QAbstractButton* row = list.rowAt(0);
  send(row, QEvent::MouseButtonPress, kInside);
  list.setNames(kAfter);
  CHECK(list.made == 1);
  send(row, QEvent::MouseMove, kOutside);
  send(row, QEvent::MouseButtonRelease, kOutside);
  CHECK(waitMade(list, 2));
  CHECK(list.shown() == kAfter);
  CHECK(list.clicked.isEmpty());
}

// As a group header folds its group: the click makes the rows again.
void rebuildOnClickTests() {
  List list;
  list.show();
  list.setNames(kBefore);
  list.rebuildOnClick = true;
  QAbstractButton* row = list.rowAt(1);
  send(row, QEvent::MouseButtonPress, kInside);
  list.setNames(kAfter);
  CHECK(list.made == 1);
  send(row, QEvent::MouseButtonRelease, kInside);
  CHECK(list.clicked == QStringList{QStringLiteral("Team")});
  CHECK(list.made == 2);
  CHECK(list.shown() == kAfter);
  QCoreApplication::processEvents();
  CHECK(list.made == 2);
}

void atOnceTests() {
  List list;
  list.show();
  list.setNames(kBefore);
  list.setNames(kAfter);
  CHECK(list.made == 2);
  CHECK(list.shown() == kAfter);
  // The page hidden under a press.
  send(list.rowAt(0), QEvent::MouseButtonPress, kInside);
  list.hide();
  list.setNames(kBefore);
  CHECK(list.made == 3);
  CHECK(list.shown() == kBefore);
}

// A card as StartPage.cpp's RecentCard: its star (the left end) takes its
// press itself, and Remove is a button on it.
class Card : public QAbstractButton {
public:
  Card(QWidget* parent, std::function<void()> star) : QAbstractButton(parent), m_star(std::move(star)) {
    remove = new Row(QStringLiteral("Remove"), this);
    remove->setGeometry(kWidth / 2, 0, kWidth / 2, kHeight);
  }
  bool held() const { return HeldRows::down(this) || (m_starPressed && isVisible()) || HeldRows::down(remove); }

  Row* remove = nullptr;

protected:
  void paintEvent(QPaintEvent*) override {}
  void mousePressEvent(QMouseEvent* event) override {
    if (event->button() == Qt::LeftButton && event->position().x() < kHeight) {
      m_starPressed = true;
      event->accept();
      return;
    }
    QAbstractButton::mousePressEvent(event);
  }
  void mouseReleaseEvent(QMouseEvent* event) override {
    if (m_starPressed) {
      m_starPressed = false;
      event->accept();
      emit QAbstractButton::released();
      m_star();
      return;
    }
    QAbstractButton::mouseReleaseEvent(event);
  }

private:
  std::function<void()> m_star;
  bool m_starPressed = false;
};

// A page of one card, made again by each read.
class CardPage : public QWidget {
public:
  CardPage() : m_held(this, [this] { rebuild(); }), drag(m_held) { resize(kWidth, kHeight); }

  void rebuild() {
    if (m_held.putOff(drag.dragging() || (card && card->held()))) {
      return;
    }
    ++made;
    if (card) {
      card->hide();
      card->deleteLater();
    }
    card = new Card(this, [this] { ran << QStringLiteral("star"); });
    card->setGeometry(0, 0, kWidth, kHeight);
    card->show();
    connect(card, &QAbstractButton::clicked, this, [this] { ran << QStringLiteral("open"); });
    connect(card->remove, &QAbstractButton::clicked, this, [this] { ran << QStringLiteral("remove"); });
    m_held.watch(card);
    m_held.watch(card->remove);
  }

  QPointer<Card> card;
  int made = 0;
  QStringList ran;

private:
  HeldRows m_held;

public:
  mitcad::start::CardDrag drag;
};

bool waitCardMade(const CardPage& page, int count) {
  QElapsedTimer clock;
  clock.start();
  while (page.made < count && clock.elapsed() < kLimitMs) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
  }
  return page.made == count;
}

void cardPartsTests() {
  const QPointF star(kHeight / 2.0, kHeight / 2.0);
  const QPointF name(kHeight + 10, kHeight / 2.0);
  const QStringList parts{QStringLiteral("star"), QStringLiteral("remove"), QStringLiteral("open")};
  for (const QString& part : parts) {
    CardPage page;
    page.show();
    page.rebuild();
    CHECK(page.made == 1);
    QWidget* target = page.card.data();
    if (part == QLatin1String("remove")) {
      target = page.card->remove;
    }
    const QPointer<QWidget> pressed(target);
    const QPointF at = part == QLatin1String("open") ? name : star;
    send(pressed, QEvent::MouseButtonPress, at);
    page.rebuild(); // the read ends here
    QCoreApplication::processEvents();
    CHECK(page.made == 1);
    CHECK(!pressed.isNull());
    if (pressed.isNull()) {
      return;
    }
    send(pressed, QEvent::MouseButtonRelease, at);
    CHECK(waitCardMade(page, 2));
    QCoreApplication::processEvents();
    CHECK(page.made == 2);
    CHECK(page.ran == QStringList{part});
  }
}

void rightPressTests() {
  CardPage page;
  page.show();
  page.rebuild();
  const QPointF at(kHeight + 10, kHeight / 2.0);
  QMouseEvent press(QEvent::MouseButtonPress, at, page.card->mapToGlobal(at), Qt::RightButton, Qt::RightButton,
                    Qt::NoModifier);
  QCoreApplication::sendEvent(page.card.data(), &press);
  page.rebuild();
  CHECK(page.made == 2);
  CHECK(page.ran.isEmpty());
}

// The page's own handling of a card's events (StartPage::cardDragEvent): the
// card is not down once it is dragged, and its release is the drag's.
void dragTests() {
  const QPointF name(kHeight + 10, kHeight / 2.0);
  for (const bool readBefore : {true, false}) {
    for (const bool canceled : {false, true}) {
      CardPage page;
      page.show();
      page.rebuild();
      const QPointer<Card> pressed = page.card;
      page.drag.press(mitcad::start::Card(), QPoint(0, 0));
      send(pressed, QEvent::MouseButtonPress, name);
      if (readBefore) {
        page.rebuild();
      }
      CHECK(page.drag.move(QPoint(100, 0), 10));
      pressed->setDown(false);
      if (!readBefore) {
        page.rebuild();
      }
      QCoreApplication::processEvents();
      CHECK(page.made == 1);
      CHECK(page.card == pressed);
      if (canceled) {
        page.drag.cancel();
      } else {
        CHECK(page.drag.release().has_value());
      }
      CHECK(waitCardMade(page, 2));
      // Once, also when the button of a canceled drag goes up.
      page.drag.release();
      QCoreApplication::processEvents();
      CHECK(page.made == 2);
      CHECK(page.ran.isEmpty());
    }
  }
}

} // namespace

int heldCardDragTests() {
  failures = 0;
  dragTests();
  return failures;
}
MITCAD_UNIT_TEST(heldCardDragTests);

int heldRowsTests() {
  failures = 0;
  clickTests();
  letGoOutsideTests();
  rebuildOnClickTests();
  atOnceTests();
  cardPartsTests();
  rightPressTests();
  return failures;
}
MITCAD_UNIT_TEST(heldRowsTests);
