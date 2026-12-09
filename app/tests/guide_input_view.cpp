// SPDX-License-Identifier: MIT
// What the screen shows of a command panel's input in a scroll area, and the
// scroll that brings it into view (mitcad#3801, GitHub mitcad/Mitcad#1314;
// ShownPart.hpp): a tutorial step's target on Extrude's Operation scrolled
// below the panel's page outlined the timeline under its place. Laid out as
// a panel's page is: a column of rows in a scroll area, itself in a card's
// scroll area, in a short window. On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/ShownPart.hpp"

#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QEventLoop>
#include <QFrame>
#include <QLineEdit>
#include <QRect>
#include <QScrollArea>
#include <QScrollBar>
#include <QVBoxLayout>
#include <QWidget>

#include <cstdio>
#include <vector>

namespace {

void settle() {
  QElapsedTimer clock;
  clock.start();
  while (clock.elapsed() < 100) {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    QCoreApplication::processEvents(QEventLoop::AllEvents, 20);
  }
}

// A widget's whole rectangle in global coordinates.
QRect globalRect(const QWidget* widget) {
  return QRect(widget->mapToGlobal(QPoint(0, 0)), widget->size());
}

} // namespace

int guideInputViewTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "guide input view: %s\n", message);
      ++failures;
    }
  };

  // A window 200 high; the page's view 150 high, 12 rows of 30 under it.
  QWidget window;
  window.resize(320, 200);
  auto* windowLayout = new QVBoxLayout(&window);
  windowLayout->setContentsMargins(0, 0, 0, 0);
  auto* page = new QScrollArea;
  page->setFrameShape(QFrame::NoFrame);
  page->setWidgetResizable(true);
  page->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  page->setFixedHeight(150);
  windowLayout->addWidget(page);
  windowLayout->addStretch();
  auto* panel = new QWidget;
  auto* rows = new QVBoxLayout(panel);
  rows->setContentsMargins(0, 0, 0, 0);
  rows->setSpacing(0);
  std::vector<QLineEdit*> fields;
  for (int i = 0; i < 12; ++i) {
    auto* field = new QLineEdit;
    field->setFixedHeight(30);
    rows->addWidget(field);
    fields.push_back(field);
  }
  page->setWidget(panel);
  window.show();
  settle();
  QScrollBar* bar = page->verticalScrollBar();
  check(bar->maximum() > 0, "the rows are higher than the page's view");
  bar->setValue(0);
  settle();

  QLineEdit* first = fields.front();
  QLineEdit* last = fields.back(); // Operation, below the view
  const QRect view = globalRect(page->viewport());

  // In view: the whole control.
  check(shownPart(first, first->rect()) == globalRect(first), "a row in view: all of it");
  // Below the page's view: nothing, not what lies under its place.
  check(shownPart(last, last->rect()).isNull(), "a row below the view: none of it");
  // Half in view: that half, within the view.
  bar->setValue(last->y() + last->height() - view.height() - 15);
  settle();
  const QRect half = shownPart(last, last->rect());
  check(!half.isNull() && half.height() == 15 && view.contains(half), "a row half in view: the half in view");
  // A part of the control (a value field's text): clipped the same way.
  const QRect text = shownPart(last, QRect(0, 0, 40, last->height()));
  check(!text.isNull() && text.width() == 40 && text.height() == 15, "a part of a row half in view: clipped");

  // Brought into view: as little as it takes, its room round it within
  // the page's range; once in view, nothing moves.
  bar->setValue(0);
  settle();
  check(scrollIntoView(last, 6), "a row below the view: the page scrolls");
  check(bar->value() == bar->maximum(), "the last row: the page scrolled to its end");
  check(shownPart(last, last->rect()) == globalRect(last), "the row brought into view: all of it");
  check(!scrollIntoView(last, 6), "a row in view: nothing scrolls");
  check(scrollIntoView(first, 6) && bar->value() == 0, "a row above the view: the page scrolls up to it");
  QLineEdit* second = fields.at(1);
  check(!scrollIntoView(second, 6) && bar->value() == 0, "a row in view near the top: nothing scrolls");

  // A hidden row: none of it.
  QLineEdit* hidden = fields.at(5);
  hidden->hide();
  settle();
  check(shownPart(hidden, hidden->rect()).isNull(), "a hidden row: none of it");
  hidden->show();
  settle();

  // A page in a card that scrolls too (the Floating card): the outer view
  // clips as well, and both scroll to the row.
  QWidget outerWindow;
  outerWindow.resize(320, 120);
  auto* outerLayout = new QVBoxLayout(&outerWindow);
  outerLayout->setContentsMargins(0, 0, 0, 0);
  auto* card = new QScrollArea;
  card->setFrameShape(QFrame::NoFrame);
  card->setWidgetResizable(true);
  card->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  card->setFixedHeight(100);
  outerLayout->addWidget(card);
  outerLayout->addStretch();
  auto* cardContent = new QWidget;
  auto* cardRows = new QVBoxLayout(cardContent);
  cardRows->setContentsMargins(0, 0, 0, 0);
  auto* heading = new QWidget;
  heading->setFixedHeight(80);
  cardRows->addWidget(heading);
  auto* inner = new QScrollArea;
  inner->setFrameShape(QFrame::NoFrame);
  inner->setWidgetResizable(true);
  inner->setFixedHeight(150);
  cardRows->addWidget(inner);
  auto* innerPanel = new QWidget;
  auto* innerRows = new QVBoxLayout(innerPanel);
  innerRows->setContentsMargins(0, 0, 0, 0);
  innerRows->setSpacing(0);
  QLineEdit* deep = nullptr;
  for (int i = 0; i < 12; ++i) {
    deep = new QLineEdit;
    deep->setFixedHeight(30);
    innerRows->addWidget(deep);
  }
  inner->setWidget(innerPanel);
  card->setWidget(cardContent);
  outerWindow.show();
  settle();
  check(shownPart(deep, deep->rect()).isNull(), "a row below both views: none of it");
  check(scrollIntoView(deep, 6), "a row below both views: they scroll");
  check(shownPart(deep, deep->rect()) == globalRect(deep), "a row below both views: all of it once scrolled");
  return failures;
}

MITCAD_UNIT_TEST(guideInputViewTests);
