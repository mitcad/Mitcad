// SPDX-License-Identifier: MIT
#include "QuickTodo.hpp"

#include <algorithm>
#include <vector>

#include <QCoreApplication>
#include <QDebug>
#include <QEvent>
#include <QHBoxLayout>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QVBoxLayout>

#include "../agent/PrivateMark.hpp"
#include "../framework/ShortcutBindings.hpp"
#include "../framework/TestSync.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

namespace {

// From the place clicked to the field, and from the field to the view's edge.
constexpr int kGap = 16;
constexpr int kEdge = 8;
// The field's width in average characters: a to-do is a short sentence.
constexpr int kTextChars = 36;
constexpr int kAgentHoldMs = 500;

QString words(const char* text) { return QCoreApplication::translate("mitcad::QuickTodo", text); }

// Whether none of the boxes lies over `place`.
bool isClear(const QRect& place, const std::vector<QRect>& boxes) {
  return std::none_of(boxes.begin(), boxes.end(), [&place](const QRect& box) { return box.intersects(place); });
}

// `wanted` where no card lies over it, else the nearest place within the free
// part that is clear of the cards and of the orientation cube, or of the
// cards alone; where the field fits nowhere it stays at `wanted`. The free
// part is a rectangle beside the cards; where they leave no wide one it is
// the whole view (OcctViewer::freeArea), cards and all.
QRect clearOfCards(const QRect& wanted, const QuickTodoRoom& room) {
  if (isClear(wanted, room.cards)) {
    return wanted;
  }
  const QRect inside = room.free.adjusted(kEdge, kEdge, -kEdge, -kEdge);
  std::vector<QRect> boxes = room.cards;
  if (!room.cube.isEmpty()) {
    boxes.push_back(room.cube);
  }
  // The nearest clear place touches, a small gap between, a box or an edge of
  // the free part on each axis on which it is not the wanted one.
  std::vector<int> lefts{wanted.left(), inside.left(), inside.left() + inside.width() - wanted.width()};
  std::vector<int> tops{wanted.top(), inside.top(), inside.top() + inside.height() - wanted.height()};
  for (const QRect& box : boxes) {
    lefts.push_back(box.left() + box.width() + kEdge);
    lefts.push_back(box.left() - kEdge - wanted.width());
    tops.push_back(box.top() + box.height() + kEdge);
    tops.push_back(box.top() - kEdge - wanted.height());
  }
  for (const std::vector<QRect>& keepOff : {boxes, room.cards}) {
    QRect best;
    for (const int left : lefts) {
      for (const int top : tops) {
        const QRect place(QPoint(left, top), wanted.size());
        if (inside.contains(place) && isClear(place, keepOff) &&
            (best.isNull() || (place.topLeft() - wanted.topLeft()).manhattanLength() <
                                  (best.topLeft() - wanted.topLeft()).manhattanLength())) {
          best = place;
        }
      }
    }
    if (!best.isNull()) {
      return best;
    }
  }
  return wanted;
}

} // namespace

QRect quickTodoPlace(const QPoint& anchor, const QSize& size, const QuickTodoRoom& room) {
  // from, to: the free part's two edges on the axis.
  const auto along = [](int at, int length, int from, int to) {
    int start = at + kGap;
    if (start + length > to - kEdge && at - kGap - length >= from + kEdge) {
      start = at - kGap - length;
    }
    return std::max(from + kEdge, std::min(start, to - kEdge - length));
  };
  const QRect& free = room.free;
  return clearOfCards(QRect(QPoint(along(anchor.x(), size.width(), free.left(), free.left() + free.width()),
                                   along(anchor.y(), size.height(), free.top(), free.top() + free.height())),
                            size),
                      room);
}

QuickTodo::QuickTodo(QWidget* view) : QFrame(view) {
  setObjectName(QStringLiteral("quickTodo"));
  setFrameShape(QFrame::StyledPanel);
  setAutoFillBackground(true);
  hide();
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(8, 6, 8, 8);
  layout->setSpacing(4);
  m_on = new QLabel(this);
  m_on->setObjectName(QStringLiteral("quickTodoOn"));
  m_on->setTextFormat(Qt::PlainText);
  layout->addWidget(m_on);
  auto* row = new QHBoxLayout;
  row->setSpacing(6);
  layout->addLayout(row);
  m_text = new QLineEdit(this);
  m_text->setObjectName(QStringLiteral("quickTodoText"));
  m_text->setPlaceholderText(words(QT_TRANSLATE_NOOP("mitcad::QuickTodo", "What should change here")));
  m_text->setAccessibleName(words(QT_TRANSLATE_NOOP("mitcad::QuickTodo", "To-do")));
  m_text->setToolTip(words(QT_TRANSLATE_NOOP("mitcad::QuickTodo", "Enter adds the to-do, %1 also shares it with AI; then click the next place, or press Esc to finish"))
                         .arg(shareCommentKeys().first().toString(QKeySequence::NativeText)));
  m_text->setMinimumWidth(m_text->fontMetrics().averageCharWidth() * kTextChars);
  agent::markPrivateFromAgents(m_text);
  row->addWidget(m_text, 1);
  m_more = new QPushButton(words(QT_TRANSLATE_NOOP("mitcad::QuickTodo", "More…")), this);
  m_more->setObjectName(QStringLiteral("quickTodoMore"));
  m_more->setToolTip(words(QT_TRANSLATE_NOOP(
      "mitcad::QuickTodo", "Opens the full panel: the whole design, the point clicked, images and another place")));
  m_more->setAutoDefault(false);
  row->addWidget(m_more);
  setTabOrder(m_text, m_more);
  // Enter and Esc are the field's, not the view's or the window's.
  m_text->installEventFilter(this);
  m_more->installEventFilter(this);
  connect(m_more, &QPushButton::clicked, this, [this] {
    if (more) {
      more();
    }
  });
  m_agentHold.setSingleShot(true);
  bool given = false;
  const int test = qEnvironmentVariableIntValue("MITCAD_TEST_AGENT_HOLD_MS", &given);
  m_agentHold.setInterval(given && test > 0 ? test : kAgentHoldMs);
}

void QuickTodo::waitForPick(const QString& what, const QuickTodoRoom& room) {
  m_text->hide();
  m_on->setText(what);
  m_on->show();
  m_anchor.reset();
  adjustSize();
  place(room);
  show();
  raise();
  TestSync::singleShot(0, this, [this] { logPlace(); });
}

bool QuickTodo::writing() const { return isVisible() && !m_text->isHidden(); }

void QuickTodo::openAt(const QPoint& anchor, const QString& on, const QuickTodoRoom& room) {
  m_text->show();
  m_on->setText(on);
  m_on->setVisible(!on.isEmpty());
  m_anchor = anchor;
  adjustSize();
  place(room);
  show();
  raise();
  m_text->setFocus(Qt::OtherFocusReason);
  TestSync::singleShot(0, this, [this] { logPlace(); });
}

void QuickTodo::keepClear(const QuickTodoRoom& room) {
  if (isHidden() || isClear(geometry(), room.cards)) {
    return;
  }
  place(room);
  TestSync::singleShot(0, this, [this] { logPlace(); });
}

void QuickTodo::place(const QuickTodoRoom& room) {
  const QSize size = sizeHint();
  if (m_anchor) {
    setGeometry(quickTodoPlace(*m_anchor, size, room));
    return;
  }
  const QRect& free = room.free;
  setGeometry(clearOfCards(QRect(QPoint(free.left() + std::max(kEdge, (free.width() - size.width()) / 2),
                                        free.top() + kEdge),
                                 size),
                           room));
}

void QuickTodo::closeField() {
  if (!isHidden()) {
    hide();
    m_logged.clear();
    qDebug().noquote() << QStringLiteral("To-do field hidden");
  }
}

QString QuickTodo::text() const { return m_text->text().trimmed(); }

void QuickTodo::setText(const QString& text) { m_text->setText(text); }

void QuickTodo::noteAgentChange() { m_agentHold.start(); }

bool QuickTodo::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) {
    auto* key = static_cast<QKeyEvent*>(event);
    const bool enter = key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter;
    const bool plain = (key->modifiers() & ~Qt::KeypadModifier) == Qt::NoModifier;
    const bool adds = enter && plain && watched == m_text;
    if (adds || (key->key() == Qt::Key_Escape && plain)) {
      if (event->type() == QEvent::ShortcutOverride) {
        event->accept();
        return true;
      }
      // An input method's own Enter never comes here: it ends its text first.
      if (const std::function<void()>& done = adds ? accepted : cancelled; done && !key->isAutoRepeat()) {
        done();
      }
      return true;
    }
  }
  return QFrame::eventFilter(watched, event);
}

void QuickTodo::logPlace() {
  if (isHidden()) {
    return;
  }
  const auto middle = [this](const QWidget* widget) {
    const QPoint at = widget->mapTo(window(), widget->rect().center());
    return QStringLiteral("%1,%2").arg(at.x()).arg(at.y());
  };
  const QString now = m_text->isHidden() ? QStringLiteral("To-do field waits for a pick")
                                         : QStringLiteral("To-do field at %1: %2")
                                               .arg(middle(m_text), logname::text(m_on->text()));
  if (now == m_logged) {
    return;
  }
  m_logged = now;
  qDebug().noquote() << now;
  qDebug().noquote() << QStringLiteral("To-do field More at %1").arg(middle(m_more));
}

} // namespace mitcad
