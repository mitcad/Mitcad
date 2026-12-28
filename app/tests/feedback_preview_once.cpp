// SPDX-License-Identifier: MIT
// Send Feedback's Preview… while its preview is under way (mitcad#7095):
// the preview waits in event loops of its own (MitCad Cloud's policy, the
// dialogs up to Report Sent) and the form takes input meanwhile.
//   - Preview… pressed again starts no second preview: one report, the form
//     closed once and deleted after the first has returned.
//   - The form cancelled meanwhile is hidden at once and kept until the
//     preview has returned, so that a dialog of the preview, on the stack
//     and the form's child, is not deleted with it.
//   - A preview that is cancelled leaves the form open, Preview… enabled.
//   - Preview… says in its tooltip why it is dimmed, and has its usual
//     tooltip after (mitcad#7148).
//   - The form says that it waits for MitCad Cloud once the wait has lasted a
//     moment, no button moving; a short wait, and one the form's close ended,
//     never show it.
// On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "framework/BusyMark.hpp"
#include "report/ReportDialogs.hpp"

#include <algorithm>
#include <functional>
#include <utility>

#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QElapsedTimer>
#include <QEvent>
#include <QEventLoop>
#include <QImage>
#include <QLabel>
#include <QPointer>
#include <QPoint>
#include <QPushButton>
#include <QRect>
#include <QSize>
#include <QString>
#include <QThread>
#include <QTimer>
#include <QWidget>

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "feedback_preview_once.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace report = mitcad::report;

using Preview = std::function<bool(const report::Feedback&)>;

QPushButton* previewButton(const QWidget* form) {
  for (QPushButton* button : form->findChildren<QPushButton*>()) {
    if (button->text().startsWith(QStringLiteral("&Preview"))) {
      return button;
    }
  }
  return nullptr;
}

QPushButton* cancelButton(const QWidget* form) {
  const auto* buttons = form->findChild<QDialogButtonBox*>();
  return buttons != nullptr ? buttons->button(QDialogButtonBox::Cancel) : nullptr;
}

// The form as ReportCenter shows it: not modal, deleted on close.
report::FeedbackDialog* shownForm(Preview preview) {
  auto* form = new report::FeedbackDialog(QImage(), false, std::move(preview), nullptr);
  form->setAttribute(Qt::WA_DeleteOnClose);
  form->show();
  return form;
}

// `act` in an event loop of the preview's own, which then goes on turning
// for a moment, as a wait for MitCad Cloud does.
void waitWhile(const std::function<void()>& act) {
  QEventLoop loop;
  QTimer::singleShot(0, &loop, [&loop, &act] {
    act();
    QTimer::singleShot(20, &loop, &QEventLoop::quit);
  });
  loop.exec();
}

void deleteClosed() { QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete); }

// The report's case: Preview… pressed twice, then the report sent.
void pressedTwice() {
  int previews = 0;
  int closed = 0;
  QPointer<report::FeedbackDialog> form;
  bool enabledMeanwhile = true;
  QString tipMeanwhile;
  form = shownForm([&](const report::Feedback&) {
    ++previews;
    if (previews > 1) {
      return true; // the second one would send
    }
    waitWhile([&] {
      QPushButton* again = previewButton(form.data());
      enabledMeanwhile = again != nullptr && again->isEnabled();
      if (again != nullptr) {
        tipMeanwhile = again->toolTip();
        again->click();
      }
    });
    CHECK(!form.isNull());
    CHECK(closed == 0);
    return true;
  });
  int result = -1;
  QObject::connect(form.data(), &QDialog::finished, [&](int code) {
    ++closed;
    result = code;
  });
  QPushButton* preview = previewButton(form.data());
  CHECK(preview != nullptr);
  if (preview == nullptr) {
    return;
  }
  const QString usualTip = preview->toolTip();
  preview->click();
  CHECK(previews == 1);
  CHECK(!enabledMeanwhile);
  CHECK(tipMeanwhile.contains(QStringLiteral("under way")));
  CHECK(tipMeanwhile != usualTip);
  CHECK(closed == 1);
  CHECK(result == QDialog::Accepted);
  deleteClosed();
  CHECK(form.isNull());
}

// Cancel while the preview waits; a dialog of the preview on its stack.
void cancelledMeanwhile() {
  int closed = 0;
  int result = -1;
  QPointer<report::FeedbackDialog> form;
  form = shownForm([&](const report::Feedback&) {
    QDialog over(form.data());
    waitWhile([&] {
      QPushButton* cancel = cancelButton(form.data());
      CHECK(cancel != nullptr);
      if (cancel != nullptr) {
        cancel->click();
      }
    });
    CHECK(closed == 1);
    CHECK(!form.isNull());
    CHECK(!form.isNull() && form->isHidden());
    return false;
  });
  QObject::connect(form.data(), &QDialog::finished, [&](int code) {
    ++closed;
    result = code;
  });
  QPushButton* preview = previewButton(form.data());
  CHECK(preview != nullptr);
  if (preview == nullptr) {
    return;
  }
  preview->click();
  CHECK(closed == 1);
  CHECK(result == QDialog::Rejected);
  deleteClosed();
  CHECK(form.isNull());
}

// The preview cancelled: the form stays, and Preview… works again.
void previewCancelled() {
  int previews = 0;
  const QPointer<report::FeedbackDialog> form = shownForm([&previews](const report::Feedback&) {
    ++previews;
    return false;
  });
  QPushButton* preview = previewButton(form.data());
  CHECK(preview != nullptr);
  if (preview == nullptr) {
    return;
  }
  const QString usualTip = preview->toolTip();
  CHECK(!usualTip.isEmpty());
  preview->click();
  CHECK(form->isVisible());
  CHECK(preview->isEnabled());
  CHECK(preview->toolTip() == usualTip);
  preview->click();
  CHECK(previews == 2);
  CHECK(form->testAttribute(Qt::WA_DeleteOnClose));
  form->reject();
  deleteClosed();
  CHECK(form.isNull());
}

// The event loop until `done` holds, `ms` at the most; whether it held.
bool runUntil(int ms, const std::function<bool()>& done) {
  QElapsedTimer clock;
  clock.start();
  while (!done() && clock.elapsed() < ms) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 10);
    QThread::msleep(1);
  }
  return done();
}

// The event loop for `ms`: a "nothing happens" window.
void runFor(int ms) {
  QEventLoop loop;
  QTimer::singleShot(ms, &loop, &QEventLoop::quit);
  loop.exec();
}

// The mark's delay and grace here, shorter than the application's own.
constexpr int kTestDelayMs = 40;
constexpr int kTestGraceMs = 20;

// The form's words while it waits, its busy mark's times made short.
QLabel* waitingText(const QWidget* form) {
  const auto* mark = form->findChild<mitcad::BusyMark*>(QStringLiteral("feedbackWaiting"));
  if (mark == nullptr) {
    return nullptr;
  }
  for (QTimer* timer : mark->findChildren<QTimer*>()) {
    if (timer->interval() == mitcad::BusyMark::kDelayMs) {
      timer->setInterval(kTestDelayMs);
    } else if (timer->interval() == mitcad::BusyMark::kGraceMs) {
      timer->setInterval(kTestGraceMs);
    }
  }
  return form->findChild<QLabel*>(QStringLiteral("feedbackWaitingText"));
}

// Where a button is in its form.
QRect placeIn(const QWidget* form, const QWidget* button) {
  return QRect(button->mapTo(form, QPoint(0, 0)), button->size());
}

// The preview waits for MitCad Cloud (mitcad#7148): the form says so beside
// its buttons, which stay where they are, and stops when the wait ends.
void waitsForCloud() {
  QPointer<report::FeedbackDialog> form;
  QPointer<QLabel> text;
  form = shownForm([&](const report::Feedback&) {
    // The moment the form takes to fit the screen after it shows is over.
    runFor(120);
    const QPushButton* preview = previewButton(form.data());
    const QPushButton* cancel = cancelButton(form.data());
    const QRect previewAt = placeIn(form.data(), preview);
    const QRect cancelAt = placeIn(form.data(), cancel);
    const QSize size = form->size();
    // A short wait says nothing.
    form->setWaiting(true);
    CHECK(!text->isVisible());
    form->setWaiting(false);
    runFor(3 * kTestDelayMs);
    CHECK(!text->isVisible());
    // A longer one does, and nothing moves.
    form->setWaiting(true);
    CHECK(runUntil(3000, [&] { return text->isVisible(); }));
    runFor(10);
    CHECK(text->text().contains(QStringLiteral("Waiting for MitCad Cloud")));
    CHECK(text->width() >= text->sizeHint().width());
    CHECK(placeIn(form.data(), text.data()).right() < std::min(previewAt.left(), cancelAt.left()));
    CHECK(placeIn(form.data(), preview) == previewAt);
    CHECK(placeIn(form.data(), cancel) == cancelAt);
    CHECK(form->size() == size);
    CHECK(cancel->isEnabled());
    // The wait's end.
    form->setWaiting(false);
    CHECK(runUntil(3000, [&] { return !text->isVisible(); }));
    runFor(10);
    CHECK(placeIn(form.data(), preview) == previewAt);
    CHECK(placeIn(form.data(), cancel) == cancelAt);
    CHECK(form->size() == size);
    return false;
  });
  text = waitingText(form.data());
  QPushButton* preview = previewButton(form.data());
  CHECK(!text.isNull());
  CHECK(preview != nullptr);
  CHECK(cancelButton(form.data()) != nullptr);
  if (text.isNull() || preview == nullptr || cancelButton(form.data()) == nullptr) {
    return;
  }
  CHECK(!text->isVisible());
  preview->click();
  form->reject();
  deleteClosed();
  CHECK(form.isNull());
}

// The form cancelled during the wait, before the words show: the mark's
// delay does not run out on the closed form, and the wait's end finds it.
void cancelledWhileWaiting() {
  QPointer<report::FeedbackDialog> form;
  int shown = 0;
  form = shownForm([&](const report::Feedback&) {
    form->setWaiting(true);
    waitWhile([&] {
      if (QPushButton* cancel = cancelButton(form.data())) {
        cancel->click();
      }
    });
    CHECK(!form.isNull() && form->isHidden());
    runFor(3 * kTestDelayMs);
    CHECK(shown == 0);
    CHECK(!form.isNull());
    if (!form.isNull()) {
      form->setWaiting(false);
    }
    return false;
  });
  CHECK(waitingText(form.data()) != nullptr);
  const auto* mark = form->findChild<mitcad::BusyMark*>(QStringLiteral("feedbackWaiting"));
  QPushButton* preview = previewButton(form.data());
  CHECK(mark != nullptr);
  CHECK(preview != nullptr);
  if (mark == nullptr || preview == nullptr) {
    return;
  }
  QObject::connect(mark, &mitcad::BusyMark::shownChanged, [&shown] { ++shown; });
  preview->click();
  deleteClosed();
  CHECK(form.isNull());
}

} // namespace

int feedbackPreviewOnceTests() {
  failures = 0;
  pressedTwice();
  cancelledMeanwhile();
  previewCancelled();
  waitsForCloud();
  cancelledWhileWaiting();
  return failures;
}

MITCAD_UNIT_TEST(feedbackPreviewOnceTests);
