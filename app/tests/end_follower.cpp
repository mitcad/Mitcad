// SPDX-License-Identifier: MIT
// The Chat panel's conversation keeps its end in view while it is followed
// (mitcad#2961, GitHub mitcad/Mitcad#946), laid out as ChatPanel lays out
// its conversation: a scroll area with a column of wrapped rows above a
// stretch. With a conversation taller than the area and the end in view, a
// new reply's row and its streamed text (also several lines at a time, and
// chunks that come before the layout has run) stay in view; scrolling back
// (a page, or a trackpad's few pixels) holds the place while the reply
// grows; back at the end it follows again; a message of the user's own goes
// to the end from wherever the reader was. On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/EndFollower.hpp"

#include <QAbstractSlider>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QEventLoop>
#include <QFrame>
#include <QLabel>
#include <QScrollArea>
#include <QScrollBar>
#include <QString>
#include <QVBoxLayout>
#include <QWidget>

#include <cstdio>
#include <functional>

namespace {

// Runs the event loop for `ms`, or until `done` holds; whether it held.
bool runUntil(int ms, const std::function<bool()>& done) {
  QElapsedTimer clock;
  clock.start();
  while (clock.elapsed() < ms) {
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
    if (done && done()) {
      return true;
    }
  }
  return done ? done() : true;
}

// Lets the layouts run: the rows, then the scroll area's range.
void settle() {
  runUntil(60, {});
}

QLabel* addRow(QVBoxLayout* column, const QString& text) {
  auto* row = new QLabel(text);
  row->setWordWrap(true);
  row->setTextFormat(Qt::PlainText);
  // Before the stretch at the end.
  column->insertWidget(column->count() - 1, row);
  return row;
}

} // namespace

int endFollowerTests() {
  using namespace mitcad;
  int failures = 0;
  const auto check = [&failures](bool ok, const char* message) {
    if (!ok) {
      std::fprintf(stderr, "end follower: %s\n", message);
      ++failures;
    }
  };

  // The conversation as ChatPanel builds it.
  QScrollArea area;
  area.setWidgetResizable(true);
  area.setFrameShape(QFrame::NoFrame);
  area.setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  auto* follower = new EndFollower(area.verticalScrollBar());
  auto* list = new QWidget;
  auto* column = new QVBoxLayout(list);
  column->setContentsMargins(0, 0, 4, 0);
  column->setSpacing(8);
  column->addStretch(1);
  area.setWidget(list);
  area.resize(320, 240);
  area.show();
  QScrollBar* bar = area.verticalScrollBar();
  const auto atEnd = [bar] { return bar->maximum() > 0 && bar->value() == bar->maximum(); };

  // Earlier messages and replies, taller than the area.
  for (int index = 0; index < 30; ++index) {
    addRow(column, QStringLiteral("An earlier message of the conversation, number %1.").arg(index));
  }
  settle();
  check(bar->maximum() > 0, "the conversation is taller than the area");
  check(atEnd() && follower->following(), "a conversation shown starts at its end");

  // A new reply's row: its start in view.
  int before = bar->maximum();
  QLabel* reply = addRow(column, QStringLiteral("The reply starts"));
  settle();
  check(bar->maximum() > before, "the reply's row makes the conversation taller");
  check(atEnd() && follower->following(), "the start of a new reply is in view");

  // Its streamed text, a word at a time and then many lines at once.
  QString text = reply->text();
  for (int chunk = 0; chunk < 12; ++chunk) {
    text += QStringLiteral(" and goes on with some more words of the streamed text");
    reply->setText(text);
    settle();
    check(atEnd(), "each streamed chunk stays in view");
  }
  before = bar->maximum();
  text += QStringLiteral("\nA new line.\nAnother line.\nAnd a third one.\nAnd a fourth.\nAnd a fifth.");
  reply->setText(text);
  settle();
  check(bar->maximum() > before + EndFollower::kNearEnd, "a chunk of several lines grows by more than the margin");
  check(atEnd() && follower->following(), "a chunk of several lines stays in view");

  // Chunks one after another before the layout runs, as a fast stream
  // delivers them.
  for (int chunk = 0; chunk < 5; ++chunk) {
    text += QStringLiteral("\nA line that arrives before the layout has run.");
    reply->setText(text);
  }
  settle();
  check(atEnd() && follower->following(), "chunks that arrive before the layout runs stay in view");

  // Scrolling back a page holds the reader's place while the reply grows.
  bar->triggerAction(QAbstractSlider::SliderPageStepSub);
  const int held = bar->value();
  check(held < bar->maximum() && !follower->following(), "scrolling back stops following");
  for (int chunk = 0; chunk < 4; ++chunk) {
    text += QStringLiteral("\nMore of the reply while the reader is further up.");
    reply->setText(text);
    settle();
    check(bar->value() == held, "the reader's place is held while the reply grows");
  }
  check(!follower->following(), "still not following");

  // Back at the end: following again.
  bar->triggerAction(QAbstractSlider::SliderToMaximum);
  check(follower->following(), "back at the end follows again");
  text += QStringLiteral("\nThe reply goes on after the reader came back.");
  reply->setText(text);
  settle();
  check(atEnd(), "the text after the return is in view");

  // A trackpad's few pixels back, inside the margin, also hold the place.
  bar->setValue(bar->maximum() - 3);
  const int nudged = bar->value();
  check(!follower->following(), "a small move back stops following");
  text += QStringLiteral("\nAnother line while the reader moved back a little.");
  reply->setText(text);
  settle();
  check(bar->value() == nudged, "the place is held after a small move back");

  // Moving down to near the end follows again.
  bar->setValue(bar->maximum() - EndFollower::kNearEnd / 2);
  check(follower->following(), "moving down to near the end follows again");
  text += QStringLiteral("\nA line after the reader came near the end.");
  reply->setText(text);
  settle();
  check(atEnd(), "the end is in view again");

  // A message of the user's own goes to the end from wherever they were.
  bar->setValue(0);
  check(!follower->following(), "at the top, not following");
  addRow(column, QStringLiteral("A message of the user's own."));
  follower->follow();
  settle();
  check(atEnd() && follower->following(), "a message of the user's own goes to the end");

  // A shorter area (the panel made lower) keeps the end in view.
  area.resize(320, 160);
  settle();
  check(atEnd() && follower->following(), "a lower area keeps the end in view");
  return failures;
}
MITCAD_UNIT_TEST(endFollowerTests);
