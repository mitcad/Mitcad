// SPDX-License-Identifier: MIT
// Send Feedback's form on a screen too low for it (mitcad#3968): with the
// screenshot's crop view shown (from the window, or a region's form that
// opens with it) and with similar reports found, the form stays within the
// screen's available area, its body scrolls, Preview… and Cancel stay in
// sight below it, the crop view keeps its minimum height and crops, and
// Preview gets the screenshot. The screen's available area is the test's
// own, 800 x 520 pixels, lower than the form with its crop view (the size
// of the offscreen platform's screen differs between Qt versions).
//
// The form and Review Report (mitcad#6373) on the reporter's screen, 1920 x
// 1080 with a taskbar, and on the low one, with and without a screenshot
// and a design: within the screen, Preview… and Send in sight without
// resizing, Review Report's sections scrolling above them and its size as
// before where the screen has room.
//
// Over a maximized window there (mitcad#6692): the form opens whole on the
// screen, and one that hangs below the screen's available area, only its
// title in sight, comes back whole when its rows or its route change.
#include "UnitTests.hpp"
#include "framework/FitToScreen.hpp"
#include "report/ReportDialogs.hpp"

#include <functional>

#include <QAbstractButton>
#include <QCoreApplication>
#include <QDialogButtonBox>
#include <QElapsedTimer>
#include <QEvent>
#include <QEventLoop>
#include <QGuiApplication>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPoint>
#include <QPointF>
#include <QPushButton>
#include <QRect>
#include <QScreen>
#include <QScrollArea>
#include <QScrollBar>
#include <QSize>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QWidget>

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "feedback_fit.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace report = mitcad::report;

// Runs what the form has set going: its single-shot timers (the refit after
// it shows, the similar reports' question) at once, not after their time,
// and a few passes of the events and layout requests they leave.
void settle(const QWidget* form) {
  QElapsedTimer clock;
  clock.start();
  for (;;) {
    for (int pass = 0; pass < 5; ++pass) {
      QCoreApplication::processEvents(QEventLoop::AllEvents);
      QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    }
    bool waiting = false;
    for (QTimer* timer : form->findChildren<QTimer*>()) {
      if (timer->isActive() && timer->isSingleShot()) {
        waiting = true;
        timer->setInterval(0);
      }
    }
    if (!waiting) {
      return;
    }
    if (clock.elapsed() > 5000) {
      check(false, "the form's timers come to rest", __LINE__);
      return;
    }
  }
}

QImage picture(int width, int height) {
  QImage image(width, height, QImage::Format_ARGB32);
  image.fill(Qt::darkCyan);
  return image;
}

constexpr QSize kLowScreen(800, 520);
// 1920 x 1080 less a taskbar of 40 pixels (mitcad#6373).
constexpr QSize kReportersScreen(1920, 1040);

// The screen the forms are shown on now.
QSize roomSize = kLowScreen;

// Its available area, at the top left of the platform's screen
// (setScreenRoomForTests).
QRect room() {
  const QScreen* screen = QGuiApplication::primaryScreen();
  const QPoint corner = screen != nullptr ? screen->availableGeometry().topLeft() : QPoint();
  return QRect(corner, roomSize);
}

QPushButton* buttonOf(QWidget* form, QDialogButtonBox::ButtonRole role) {
  auto* box = form->findChild<QDialogButtonBox*>();
  if (box == nullptr) {
    return nullptr;
  }
  for (QAbstractButton* button : box->buttons()) {
    if (box->buttonRole(button) == role) {
      return qobject_cast<QPushButton*>(button);
    }
  }
  return nullptr;
}

// The form within the screen, its buttons whole below the body (not in
// its scroll area), its body able to scroll to its end; on a screen too
// low for the body (`low`) the body scrolls.
void expectFits(QWidget* form, bool low, int line) {
  check(form->isVisible(), "form->isVisible()", line);
  check(room().adjusted(-1, -1, 1, 1).contains(form->frameGeometry()), "the form within the screen", line);
  auto* scroll = form->findChild<QScrollArea*>(QStringLiteral("feedbackBody"));
  check(scroll != nullptr && scroll->widget() != nullptr, "the scrolling body", line);
  if (scroll == nullptr || scroll->widget() == nullptr) {
    return;
  }
  const QWidget* body = scroll->widget();
  const int hidden = body->height() - scroll->viewport()->height();
  check(scroll->verticalScrollBar()->maximum() >= hidden - 1, "the body scrolls to its end", line);
  check(body->width() <= scroll->viewport()->width() + 1, "the body not wider than its view", line);
  check(body->width() >= body->minimumSizeHint().width(), "the body at least as wide as its contents", line);
  if (low) {
    check(scroll->verticalScrollBar()->maximum() > 0, "the body scrolls on the low screen", line);
    check(scroll->verticalScrollBar()->isVisible(), "the scroll bar shows", line);
  }
  for (const QDialogButtonBox::ButtonRole role : {QDialogButtonBox::AcceptRole, QDialogButtonBox::RejectRole}) {
    QPushButton* button = buttonOf(form, role);
    check(button != nullptr && button->isVisible(), "Preview… and Cancel shown", line);
    if (button == nullptr) {
      continue;
    }
    const QRect place(button->mapTo(form, QPoint(0, 0)), button->size());
    check(form->rect().contains(place), "the button whole in the form", line);
    check(!scroll->isAncestorOf(button), "the button outside the scrolling body", line);
  }
}

report::ScreenshotView* viewOf(QWidget* form) { return form->findChild<report::ScreenshotView*>(); }

// A drag over the shown screenshot, its middle half: the crop.
void dragCrop(report::ScreenshotView* view) {
  const QPointF from(view->width() * 0.25, view->height() * 0.25);
  const QPointF to(view->width() * 0.75, view->height() * 0.75);
  QMouseEvent press(QEvent::MouseButtonPress, from, view->mapToGlobal(from), Qt::LeftButton, Qt::LeftButton,
                    Qt::NoModifier);
  QCoreApplication::sendEvent(view, &press);
  QMouseEvent move(QEvent::MouseMove, to, view->mapToGlobal(to), Qt::NoButton, Qt::LeftButton, Qt::NoModifier);
  QCoreApplication::sendEvent(view, &move);
  QMouseEvent release(QEvent::MouseButtonRelease, to, view->mapToGlobal(to), Qt::LeftButton, Qt::NoButton,
                      Qt::NoModifier);
  QCoreApplication::sendEvent(view, &release);
}

// The crop view usable: its minimum height, scrolled into sight, cropped
// by a drag; Preview gets the crop; Whole Window/Region gives the whole
// picture back.
void expectCroppable(QWidget* form, const QImage& whole, int line) {
  report::ScreenshotView* view = viewOf(form);
  check(view != nullptr && view->isVisible(), "the crop view shows", line);
  if (view == nullptr) {
    return;
  }
  check(view->height() >= 200, "the crop view keeps its minimum height", line);
  auto* scroll = form->findChild<QScrollArea*>(QStringLiteral("feedbackBody"));
  if (scroll != nullptr) {
    scroll->ensureWidgetVisible(view, 0, 0);
    settle(form);
    check(!view->visibleRegion().isEmpty(), "the crop view scrolled into sight", line);
  }
  dragCrop(view);
  const QRect crop = view->cropRect();
  check(!crop.isNull() && crop.width() < whole.width() && crop.height() < whole.height(), "the drag crops", line);
  check(view->image().size() == crop.size(), "the cropped picture", line);
  auto* reset = form->findChild<QPushButton*>(QStringLiteral("feedbackWholeWindow"));
  check(reset != nullptr && reset->isVisible(), "Whole Window/Region shown", line);
  if (reset != nullptr) {
    reset->click();
  }
  check(view->cropRect().isNull() && view->image().size() == whole.size(), "the whole picture again", line);
  dragCrop(view);
}

// Send Feedback from the window: the screenshot turned on shows the crop
// view; the form stays within the low screen and Preview gets the crop.
void fromTheWindow() {
  const QImage shot = picture(1486, 770);
  int previews = 0;
  report::Feedback previewed;
  report::FeedbackDialog form(
      shot, false,
      [&previews, &previewed](const report::Feedback& feedback) {
        ++previews;
        previewed = feedback;
        return false;
      },
      nullptr);
  form.show();
  settle(&form);
  expectFits(&form, false, __LINE__);
  auto* screenshot = form.findChild<QAbstractButton*>(QStringLiteral("feedbackScreenshot"));
  CHECK(screenshot != nullptr);
  if (screenshot == nullptr) {
    return;
  }
  screenshot->click();
  settle(&form);
  CHECK(screenshot->isChecked());
  expectFits(&form, true, __LINE__);
  expectCroppable(&form, shot, __LINE__);
  const QSize cropped = viewOf(&form)->image().size();
  QPushButton* preview = buttonOf(&form, QDialogButtonBox::AcceptRole);
  CHECK(preview != nullptr);
  if (preview != nullptr) {
    preview->click();
  }
  CHECK(previews == 1);
  CHECK(!previewed.screenshot.isNull() && previewed.screenshot.size() == cropped);
  CHECK(form.isVisible());
  // Off again: the form as tall as its contents, within the screen.
  screenshot->click();
  settle(&form);
  CHECK(!screenshot->isChecked());
  expectFits(&form, false, __LINE__);
  CHECK(form.feedback().screenshot.isNull());
}

// Send Feedback on a Region: the form opens with the crop view shown,
// within the low screen.
void fromARegion() {
  const QImage shot = picture(900, 500);
  int previews = 0;
  report::Feedback previewed;
  report::FeedbackDialog form(
      shot, true,
      [&previews, &previewed](const report::Feedback& feedback) {
        ++previews;
        previewed = feedback;
        return false;
      },
      nullptr, report::FeedbackCloud(), report::FeedbackStart::Region);
  form.show();
  settle(&form);
  CHECK(form.feedback().screenshot.size() == shot.size());
  expectFits(&form, true, __LINE__);
  expectCroppable(&form, shot, __LINE__);
  const QSize cropped = viewOf(&form)->image().size();
  QPushButton* preview = buttonOf(&form, QDialogButtonBox::AcceptRole);
  if (preview != nullptr) {
    preview->click();
  }
  CHECK(previews == 1);
  CHECK(previewed.screenshot.size() == cropped);
  CHECK(previewed.screenshotPrivate);
}

// MitCad Cloud's similar reports found while the crop view shows: the form
// still within the low screen.
void withSimilarReports() {
  report::FeedbackCloud cloud;
  cloud.account = QStringLiteral("Ada Example");
  cloud.myReports = [] {};
  int asked = 0;
  cloud.similar = [&asked](const QString&, std::function<void(const QJsonArray&)> done) {
    ++asked;
    QJsonArray items;
    for (int i = 1; i <= 3; ++i) {
      items.append(QJsonObject{{QStringLiteral("id"), QStringLiteral("issue-%1").arg(i)},
                               {QStringLiteral("title"), QStringLiteral("The handles of a fillet are too small to "
                                                                        "pick on a screen of a high pixel density, "
                                                                        "case %1")
                                                             .arg(i)},
                               {QStringLiteral("votes"), i}});
    }
    done(items);
  };
  cloud.meToo = [](const QString&, std::function<void(bool)> done) { done(true); };
  const QImage shot = picture(1486, 770);
  report::FeedbackDialog form(
      shot, false, [](const report::Feedback&) { return false; }, nullptr, cloud, report::FeedbackStart::Region);
  form.show();
  settle(&form);
  auto* summary = form.findChild<QLineEdit*>(QStringLiteral("feedbackSummary"));
  CHECK(summary != nullptr);
  if (summary == nullptr) {
    return;
  }
  summary->setText(QStringLiteral("Fillet handles are too small"));
  // The similar reports' question, then the form's refit.
  settle(&form);
  CHECK(asked == 1);
  QWidget* similar = form.findChild<QWidget*>(QStringLiteral("feedbackSimilar"));
  CHECK(similar != nullptr && similar->isVisible());
  expectFits(&form, true, __LINE__);
  CHECK(viewOf(&form) != nullptr && viewOf(&form)->height() >= 200);
}

// Send Feedback on the reporter's screen (mitcad#6373): without and with
// the screenshot's crop view, a design open.
void onTheReportersScreen() {
  for (const report::FeedbackStart start : {report::FeedbackStart::Window, report::FeedbackStart::Region}) {
    report::FeedbackDialog form(
        picture(1920, 1027), true, [](const report::Feedback&) { return false; }, nullptr, report::FeedbackCloud(),
        start);
    form.show();
    settle(&form);
    expectFits(&form, false, __LINE__);
  }
}

// Send Feedback over the maximized main window of the reporter's screen
// (mitcad#6692), as the application opens it: whole on the screen when it
// shows; and moved down until only the title's height is above the
// taskbar, whole again after each change of its rows (the screenshot's
// crop view on and off) and of its route (signed in, signed out).
void overAMaximizedWindow() {
  QWidget window;
  window.setGeometry(room());
  window.show();
  settle(&window);
  report::FeedbackDialog form(
      picture(1920, 1027), true, [](const report::Feedback&) { return false; }, &window);
  form.show();
  settle(&form);
  expectFits(&form, false, __LINE__);
  // The step moves the form out first: a form that never left the screen
  // would show nothing.
  const auto hangs = [&form] {
    form.move(form.x(), room().bottom() - 18);
    settle(&form);
    return !room().contains(form.frameGeometry());
  };
  auto* screenshot = form.findChild<QAbstractButton*>(QStringLiteral("feedbackScreenshot"));
  CHECK(screenshot != nullptr);
  if (screenshot != nullptr) {
    for (int press = 0; press < 2; ++press) {
      CHECK(hangs());
      screenshot->click();
      settle(&form);
      expectFits(&form, false, __LINE__);
    }
  }
  report::FeedbackCloud cloud;
  cloud.account = QStringLiteral("Ada Example");
  cloud.myReports = [] {};
  CHECK(hangs());
  form.setCloud(cloud);
  settle(&form);
  expectFits(&form, false, __LINE__);
  CHECK(hangs());
  form.setCloud(report::FeedbackCloud());
  settle(&form);
  expectFits(&form, false, __LINE__);
}

// Review Report within the screen, Send and Cancel whole below its
// sections, which scroll; its usual size where the screen has room.
void reviewReport(bool attached) {
  report::Report written;
  written.title = QStringLiteral("Tweak: Slow reacting too many times");
  for (const char* id : {"description", "diagnostics", "log"}) {
    report::Section section;
    section.id = QLatin1String(id);
    section.title = section.id;
    section.text = QStringLiteral("One line of the report\n").repeated(20);
    written.sections.append(section);
  }
  report::CloudPreview cloud;
  cloud.withoutAccount = true;
  const report::DesignZip design =
      attached ? report::DesignZip{QStringLiteral("design.zip"), 15219, QString()} : report::DesignZip();
  report::ReportPreviewDialog review(written, attached ? picture(1920, 1027) : QImage(), QStringLiteral("cloud.test"),
                                     nullptr, QString(), design, QStringList(), cloud);
  review.show();
  settle(&review);
  CHECK(room().adjusted(-1, -1, 1, 1).contains(review.frameGeometry()));
  if (roomSize == kReportersScreen) {
    CHECK(review.size() == QSize(760, 700));
  }
  QWidget* section = review.findChild<QWidget*>(QStringLiteral("reportSection_log"));
  auto* sections = review.findChild<QScrollArea*>(QStringLiteral("reportSections"));
  CHECK(section != nullptr && sections != nullptr && sections->widget() != nullptr);
  if (section == nullptr || sections == nullptr || sections->widget() == nullptr) {
    return;
  }
  CHECK(sections->widget()->isAncestorOf(section));
  const int hidden = sections->widget()->height() - sections->viewport()->height();
  CHECK(hidden > 0 && sections->verticalScrollBar()->maximum() >= hidden - 1);
  for (const QDialogButtonBox::ButtonRole role : {QDialogButtonBox::AcceptRole, QDialogButtonBox::RejectRole}) {
    const QPushButton* button = buttonOf(&review, role);
    CHECK(button != nullptr && button->isVisible());
    if (button == nullptr) {
      continue;
    }
    CHECK(review.rect().contains(QRect(button->mapTo(&review, QPoint(0, 0)), button->size())));
    CHECK(button->height() >= button->minimumSizeHint().height());
    CHECK(!sections->isAncestorOf(button));
  }
}

} // namespace

int feedbackFitTests() {
  failures = 0;
  // The screen this test is about: lower than the form with its crop view,
  // whatever the platform's screen is.
  roomSize = kLowScreen;
  mitcad::setScreenRoomForTests(room());
  fromTheWindow();
  fromARegion();
  withSimilarReports();
  reviewReport(true);
  roomSize = kReportersScreen;
  mitcad::setScreenRoomForTests(room());
  onTheReportersScreen();
  overAMaximizedWindow();
  reviewReport(false);
  reviewReport(true);
  mitcad::setScreenRoomForTests(QRect());
  return failures;
}

MITCAD_UNIT_TEST(feedbackFitTests);
