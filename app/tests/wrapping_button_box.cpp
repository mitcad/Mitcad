// SPDX-License-Identifier: MIT
// A command panel's three buttons (mitcad#7113, framework/WrappingButtonBox.hpp)
// laid out as CommandPanel lays out its button row, in each platform's order
// of OK and Cancel: these two together where a panel without the third one
// has them, the third one before them on their line where it fits and on a
// line of its own above them where it does not, also with a long language's
// texts and mirrored, none of them cut or over another, and back; a Docked
// panel's page 260 px wide, whose inputs scroll above the row; and the mark that keeps a button and its
// keys from agents (agent/PrivateMark.hpp). On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "agent/PrivateMark.hpp"
#include "framework/WrappingButtonBox.hpp"

#include <algorithm>
#include <cstdio>

#include <QAction>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QEvent>
#include <QEventLoop>
#include <QHBoxLayout>
#include <QKeySequence>
#include <QList>
#include <QPoint>
#include <QProxyStyle>
#include <QPushButton>
#include <QRect>
#include <QScrollArea>
#include <QString>
#include <QStyle>
#include <QVBoxLayout>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "wrapping_button_box.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expression) check((expression), #expression, __LINE__)

// Lets the posted layouts run.
void settle() {
  for (int pass = 0; pass < 5; ++pass) {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    QCoreApplication::processEvents(QEventLoop::AllEvents);
  }
}

// A platform's order of a box's buttons.
class OrderStyle : public QProxyStyle {
public:
  explicit OrderStyle(QDialogButtonBox::ButtonLayout order) : m_order(order) {}
  int styleHint(StyleHint hint, const QStyleOption* option, const QWidget* widget,
                QStyleHintReturn* data) const override {
    return hint == SH_DialogButtonLayout ? static_cast<int>(m_order)
                                         : QProxyStyle::styleHint(hint, option, widget, data);
  }

private:
  QDialogButtonBox::ButtonLayout m_order;
};

// A command panel's page as MainWindow::startFeatureCommand builds it: the
// inputs scroll, and under them the row of the busy mark and the buttons.
struct PanelPage {
  explicit PanelPage(OrderStyle& style) {
    auto* column = new QVBoxLayout(&page);
    column->setContentsMargins(0, 0, 0, 0);
    column->setSpacing(0);
    auto* scroll = new QScrollArea;
    scroll->setWidgetResizable(true);
    auto* inputs = new QWidget;
    inputs->setMinimumHeight(600);
    scroll->setWidget(inputs);
    column->addWidget(scroll, 1);
    row = new QWidget;
    auto* rowBox = new QHBoxLayout(row);
    rowBox->setContentsMargins(0, 0, 0, 0);
    auto* busy = new QWidget;
    busy->setFixedSize(17, 17);
    auto* box = new QDialogButtonBox;
    box->setStyle(&style);
    box->setSizePolicy(QSizePolicy::Preferred, QSizePolicy::Fixed);
    box->addButton(ok, QDialogButtonBox::AcceptRole);
    box->addButton(cancel, QDialogButtonBox::RejectRole);
    buttons = new mitcad::WrappingButtonBox(box, third);
    rowBox->addStretch(1);
    rowBox->addWidget(busy, 0, Qt::AlignVCenter);
    rowBox->addWidget(buttons, 0);
    column->addWidget(row);
  }

  void resize(int width, int height) {
    page.resize(width, height);
    settle();
  }
  QRect place(const QPushButton* button) const {
    return {button->mapTo(&page, QPoint(0, 0)), button->size()};
  }
  // Every button as large as it asks for, in the row and the page, and none
  // over another.
  bool whole() const {
    const QRect line(row->mapTo(&page, QPoint(0, 0)), row->size());
    for (const QPushButton* button : {ok, cancel, third}) {
      if (!page.rect().contains(place(button)) || !line.contains(place(button)) ||
          button->width() < button->sizeHint().width() || button->height() < button->sizeHint().height()) {
        return false;
      }
    }
    return !place(ok).intersects(place(cancel)) && !place(ok).intersects(place(third)) &&
           !place(cancel).intersects(place(third));
  }
  // The third button on the line of the other two, before both.
  bool oneLine() const {
    return !buttons->wrapped() && place(ok).y() == place(cancel).y() && place(ok).y() == place(third).y() &&
           place(third).right() < std::min(place(ok).x(), place(cancel).x());
  }
  // On a line of its own above them, ending where they do.
  bool twoLines() const {
    return buttons->wrapped() && place(ok).y() == place(cancel).y() && place(third).bottom() < place(ok).y() &&
           place(third).right() == std::max(place(ok).right(), place(cancel).right());
  }
  // How far a button's right and bottom edges are from the page's.
  QPoint fromCorner(const QPushButton* button) const {
    return page.rect().bottomRight() - place(button).bottomRight();
  }

  QPushButton* ok = new QPushButton(QStringLiteral("OK"));
  QPushButton* cancel = new QPushButton(QStringLiteral("Cancel"));
  QPushButton* third = new QPushButton(QStringLiteral("OK and Share with AI"));
  QWidget* row = nullptr;
  mitcad::WrappingButtonBox* buttons = nullptr;
  QWidget page; // last: it deletes the others
};

// `okFirst`: OK before Cancel in this order.
void layoutTests(QDialogButtonBox::ButtonLayout order, bool okFirst) {
  OrderStyle style(order); // outlives the widgets

  // OK and Cancel of a panel without a third button.
  QDialogButtonBox plain;
  plain.setStyle(&style);
  auto* plainOk = new QPushButton(QStringLiteral("OK"));
  auto* plainCancel = new QPushButton(QStringLiteral("Cancel"));
  plain.addButton(plainOk, QDialogButtonBox::AcceptRole);
  plain.addButton(plainCancel, QDialogButtonBox::RejectRole);
  plain.resize(plain.sizeHint());
  plain.show();

  PanelPage panel(style);
  panel.page.resize(800, 300);
  panel.page.show();
  settle();
  // OK and Cancel stand where they do without the third button.
  const auto inPlace = [&] {
    return panel.fromCorner(panel.ok) == plain.rect().bottomRight() - plainOk->geometry().bottomRight() &&
           panel.fromCorner(panel.cancel) == plain.rect().bottomRight() - plainCancel->geometry().bottomRight() &&
           (panel.place(panel.ok).x() < panel.place(panel.cancel).x()) == okFirst;
  };

  // Wide: one line at the row's end, as high as OK.
  CHECK(panel.oneLine() && panel.whole() && inPlace());
  const int oneLine = panel.row->height();
  CHECK(oneLine == std::max(panel.ok->sizeHint().height(), panel.third->sizeHint().height()));

  // Just too narrow for one line: the third one above the other two, and
  // the row as high as both lines.
  const int needed = panel.row->sizeHint().width();
  panel.resize(needed, 300);
  CHECK(panel.oneLine() && panel.whole() && inPlace());
  panel.resize(needed - 1, 300);
  CHECK(panel.twoLines() && panel.whole() && inPlace());
  CHECK(panel.row->height() > oneLine + panel.third->sizeHint().height());
  CHECK(panel.row->height() == panel.row->heightForWidth(panel.row->width()));

  // The Docked panel's page at its narrowest, about 260 px, and in a low
  // window: the inputs give way, not the buttons.
  panel.ok->setMinimumWidth(80);
  panel.cancel->setMinimumWidth(80);
  panel.third->setMinimumWidth(133);
  for (const int height : {600, 200}) {
    panel.resize(260, height);
    CHECK(panel.twoLines() && panel.whole());
  }

  // Mirrored: the same at the left end.
  panel.page.setLayoutDirection(Qt::RightToLeft);
  panel.resize(260, 300);
  CHECK(panel.buttons->wrapped() && panel.whole());
  CHECK(panel.place(panel.third).x() == std::min(panel.place(panel.ok).x(), panel.place(panel.cancel).x()));
  CHECK(panel.place(panel.third).bottom() < panel.place(panel.ok).y());
  panel.resize(800, 300);
  CHECK(!panel.buttons->wrapped() && panel.whole());
  CHECK(panel.place(panel.third).x() > std::max(panel.place(panel.ok).right(), panel.place(panel.cancel).right()));
  panel.page.setLayoutDirection(Qt::LeftToRight);

  // The longest texts a language gives, at the narrowest width the row asks
  // for: still whole.
  panel.ok->setText(QStringLiteral("Einverstanden"));
  panel.cancel->setText(QStringLiteral("Abbrechen und schließen"));
  panel.third->setText(QStringLiteral("Hinzufügen und für KI-Assistenten freigeben"));
  settle();
  CHECK(panel.row->minimumSizeHint().width() < panel.row->sizeHint().width());
  panel.resize(panel.row->minimumSizeHint().width(), 300);
  CHECK(panel.twoLines() && panel.whole());

  // Wide again: one line again, the row as high as before.
  panel.resize(panel.row->sizeHint().width() + 100, 300);
  CHECK(panel.oneLine() && panel.whole());
  CHECK(panel.row->height() == oneLine);
}

// Only the user presses a marked button: it and what lies in it give the
// words an agent is told, the others none. It is no private content: an
// agent's picture shows it.
void markTests() {
  QDialogButtonBox box;
  auto* buttons = &box;
  auto* ok = box.addButton(QStringLiteral("OK"), QDialogButtonBox::AcceptRole);
  auto* third = box.addButton(QStringLiteral("OK and Share with AI"), QDialogButtonBox::AcceptRole);
  const QString refusal = QStringLiteral("OK and Share with AI is for the user alone.");
  mitcad::agent::markUserOnly(third, refusal);
  auto* inside = new QWidget(third);
  CHECK(mitcad::agent::userOnlyRefusal(third) == refusal);
  CHECK(mitcad::agent::userOnlyRefusal(inside) == refusal);
  CHECK(mitcad::agent::userOnlyRefusal(ok).isEmpty());
  CHECK(mitcad::agent::userOnlyRefusal(buttons).isEmpty());
  CHECK(!mitcad::agent::privateFromAgents(third));

  // And its action's keys in the window: Return and Enter alike, with more
  // modifiers too, and while the action is off.
  using mitcad::agent::userOnlyKeyRefusal;
  QWidget window;
  QAction other;
  other.setShortcut(QKeySequence(Qt::CTRL | Qt::Key_K));
  window.addAction(&other);
  CHECK(userOnlyKeyRefusal(&window, Qt::Key_Return, Qt::AltModifier).isEmpty());
  QAction keys;
  keys.setShortcuts(QList<QKeySequence>{QKeySequence(Qt::ALT | Qt::Key_Return)});
  mitcad::agent::markUserOnly(&keys, refusal);
  window.addAction(&keys);
  for (const bool enabled : {true, false}) {
    keys.setEnabled(enabled);
    CHECK(userOnlyKeyRefusal(&window, Qt::Key_Return, Qt::AltModifier) == refusal);
    CHECK(userOnlyKeyRefusal(&window, Qt::Key_Enter, Qt::AltModifier | Qt::KeypadModifier) == refusal);
    CHECK(userOnlyKeyRefusal(&window, Qt::Key_Return, Qt::AltModifier | Qt::ShiftModifier) == refusal);
    CHECK(userOnlyKeyRefusal(&window, Qt::Key_Return, Qt::NoModifier).isEmpty());
    CHECK(userOnlyKeyRefusal(&window, Qt::Key_Return, Qt::ControlModifier).isEmpty());
    CHECK(userOnlyKeyRefusal(&window, Qt::Key_A, Qt::AltModifier).isEmpty());
    CHECK(userOnlyKeyRefusal(&window, Qt::Key_K, Qt::ControlModifier).isEmpty());
  }
}

} // namespace

int wrappingButtonBoxTests() {
  failures = 0;
  layoutTests(QDialogButtonBox::WinLayout, true);
  layoutTests(QDialogButtonBox::KdeLayout, true);
  layoutTests(QDialogButtonBox::MacLayout, false);
  layoutTests(QDialogButtonBox::GnomeLayout, false);
  markTests();
  return failures;
}

MITCAD_UNIT_TEST(wrappingButtonBoxTests);
