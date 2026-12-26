// SPDX-License-Identifier: MIT
// Send Feedback's draft across a sign-in (mitcad#3295): the open form
// follows the route in place (ReportCenter gives it the route as it is now
// through FeedbackDialog::setCloud, as the sign-in hook below does) and
// keeps the kind, the summary, the description, the contact, Attach's
// toggles, the screenshot and the files added. A sign-in from the form's
// Sign In… that finishes: the form goes to MitCad Cloud as the account,
// open, its draft kept, and Preview gets that draft; one that does not
// finish: the strip as before with Sign In… again. A region's draft keeps
// its screenshot, private. A sign-out goes back to the issue list, the
// files added kept but not sent there; Send Without an Account chosen
// stays chosen. Cancel still closes the form and discards it. On Qt's
// offscreen platform.
#include "UnitTests.hpp"
#include "report/ReportDialogs.hpp"

#include <functional>
#include <utility>

#include <QAbstractButton>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QEvent>
#include <QImage>
#include <QLabel>
#include <QLineEdit>
#include <QPlainTextEdit>
#include <QPointer>
#include <QPushButton>
#include <QString>
#include <QStringList>
#include <QWidget>

#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "feedback_draft.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace report = mitcad::report;

// The child of that name that shows: a rebuilt strip's old widgets are
// hidden until they are deleted, its new ones shown once the layout's
// queued call is delivered.
template <typename T>
T* shown(QWidget* parent, const char* name) {
  QCoreApplication::sendPostedEvents();
  for (T* child : parent->findChildren<T*>(QString::fromLatin1(name))) {
    if (!child->isHidden()) {
      return child;
    }
  }
  return nullptr;
}

QPushButton* previewButton(QWidget* form) {
  for (QPushButton* button : form->findChildren<QPushButton*>()) {
    if (button->text().startsWith(QStringLiteral("&Preview"))) {
      return button;
    }
  }
  return nullptr;
}

QString routeText(QWidget* form) {
  const QLabel* label = shown<QLabel>(form, "feedbackRouteText");
  return label != nullptr ? label->text() : QString();
}

// Not signed in, MitCad Cloud off: Sign In… and Send Without an Account.
report::FeedbackCloud trackerCloud(std::function<void()> signIn, bool withoutAccountChosen = false) {
  report::FeedbackCloud cloud;
  cloud.available = true;
  cloud.turnsOn = true;
  cloud.signIn = std::move(signIn);
  cloud.withoutAccount = [] {};
  cloud.withoutAccountChosen = withoutAccountChosen;
  return cloud;
}

report::FeedbackCloud accountCloud(const QString& account, bool withoutAccountChosen = false) {
  report::FeedbackCloud cloud;
  cloud.account = account;
  cloud.myReports = [] {};
  cloud.withoutAccountChosen = withoutAccountChosen;
  return cloud;
}

void click(QWidget* form, const char* name) {
  QAbstractButton* button = shown<QAbstractButton>(form, name);
  CHECK(button != nullptr);
  if (button != nullptr) {
    button->click();
  }
}

// A draft with every choice away from its default.
void fill(QWidget* form) {
  click(form, "feedbackKindTweak");
  shown<QLineEdit>(form, "feedbackSummary")->setText(QStringLiteral("Fillet handles are too small"));
  shown<QPlainTextEdit>(form, "feedbackDescription")
      ->setPlainText(QStringLiteral("The fillet's handle, what it does now, and what it should do instead."));
  shown<QLineEdit>(form, "feedbackContact")->setText(QStringLiteral("ada@example.org"));
  click(form, "feedbackDiagnostics"); // off
  click(form, "feedbackScreenshot");  // on
  click(form, "feedbackDesign");      // on
  click(form, "feedbackLogs");        // on
}

bool sameDraft(const report::Feedback& a, const report::Feedback& b) {
  return a.kind == b.kind && a.summary == b.summary && a.description == b.description && a.contact == b.contact &&
         a.diagnostics == b.diagnostics && a.screenshot == b.screenshot && a.includeDesign == b.includeDesign &&
         a.includeLogs == b.includeLogs && a.screenshotPrivate == b.screenshotPrivate;
}

QImage picture(int width, int height, Qt::GlobalColor color) {
  QImage image(width, height, QImage::Format_ARGB32);
  image.fill(color);
  return image;
}

// Sign In… in the form, finished: the account's route, the draft kept,
// Preview with it; the files added go only to MitCad Cloud.
void signedInFromTheForm() {
  report::FeedbackDialog* form = nullptr;
  int previews = 0;
  report::Feedback previewed;
  const auto preview = [&previews, &previewed](const report::Feedback& feedback) {
    ++previews;
    previewed = feedback;
    return false; // the preview cancelled: the form stays
  };
  // ReportCenter gives the open form the account's route once the sign-in
  // is over.
  const auto signIn = [&form] { form->setCloud(accountCloud(QStringLiteral("Ada Example"))); };
  report::FeedbackDialog dialog(picture(320, 200, Qt::darkCyan), true, preview, nullptr, trackerCloud(signIn));
  form = &dialog;
  int finished = 0;
  QObject::connect(&dialog, &QDialog::finished, [&finished](int) { ++finished; });
  dialog.show();
  fill(&dialog);
  const report::Feedback before = dialog.feedback();
  CHECK(before.kind == QLatin1String("tweak"));
  // What `fill` typed: later drafts are compared with this one.
  CHECK(before.summary == QLatin1String("Fillet handles are too small"));
  CHECK(before.contact == QLatin1String("ada@example.org"));
  CHECK(before.description.startsWith(QLatin1String("The fillet's handle")));
  CHECK(!before.diagnostics && before.includeDesign && before.includeLogs && !before.screenshot.isNull());
  CHECK(dialog.routeWords() == QLatin1String("the public issue list"));
  CHECK(dialog.windowTitle() == QLatin1String("Send Feedback"));
  CHECK(routeText(&dialog).startsWith(QStringLiteral("Goes to the public issue list")));

  click(&dialog, "feedbackSignIn");
  CHECK(finished == 0);
  CHECK(dialog.isVisible());
  CHECK(dialog.routeWords() == QLatin1String("MitCad Cloud as Ada Example"));
  CHECK(dialog.windowTitle() == QLatin1String("Send Feedback to MitCad Cloud"));
  CHECK(routeText(&dialog).contains(QStringLiteral("Ada Example")));
  CHECK(shown<QPushButton>(&dialog, "feedbackSignIn") == nullptr);
  CHECK(shown<QAbstractButton>(&dialog, "feedbackMyReports") != nullptr);
  CHECK(sameDraft(dialog.feedback(), before));

  // Preview takes the draft as the form holds it now.
  QPushButton* previewNow = previewButton(&dialog);
  CHECK(previewNow != nullptr);
  if (previewNow != nullptr) {
    previewNow->click();
  }
  CHECK(previews == 1);
  CHECK(sameDraft(previewed, before));
  CHECK(finished == 0);

  // Files added: to MitCad Cloud only, kept through a sign-out.
  const QStringList files{QStringLiteral("/designs/bracket.step")};
  dialog.addFiles(files);
  CHECK(dialog.feedback().files == files);
  dialog.setCloud(trackerCloud([] {}));
  CHECK(dialog.routeWords() == QLatin1String("the public issue list"));
  CHECK(dialog.windowTitle() == QLatin1String("Send Feedback"));
  CHECK(dialog.feedback().files.isEmpty());
  CHECK(sameDraft(dialog.feedback(), before));
  CHECK(shown<QPushButton>(&dialog, "feedbackSignIn") != nullptr);
  dialog.setCloud(accountCloud(QStringLiteral("Ben Example")));
  CHECK(dialog.routeWords() == QLatin1String("MitCad Cloud as Ben Example"));
  CHECK(routeText(&dialog).contains(QStringLiteral("Ben Example")));
  CHECK(dialog.feedback().files == files);
  CHECK(sameDraft(dialog.feedback(), before));
  CHECK(finished == 0);
}

// Sign In… that does not finish (cancelled, failed): the strip as before
// with Sign In… again, the draft kept.
void signInCancelled() {
  report::FeedbackDialog dialog(picture(320, 200, Qt::darkCyan), false, [](const report::Feedback&) { return false; },
                                nullptr, trackerCloud([] {}));
  int finished = 0;
  QObject::connect(&dialog, &QDialog::finished, [&finished](int) { ++finished; });
  dialog.show();
  fill(&dialog);
  const report::Feedback before = dialog.feedback();
  click(&dialog, "feedbackSignIn");
  CHECK(finished == 0);
  CHECK(dialog.isVisible());
  CHECK(dialog.routeWords() == QLatin1String("the public issue list"));
  CHECK(routeText(&dialog).startsWith(QStringLiteral("Goes to the public issue list")));
  const QPushButton* again = shown<QPushButton>(&dialog, "feedbackSignIn");
  CHECK(again != nullptr && again->isEnabled());
  CHECK(sameDraft(dialog.feedback(), before));
  // The design was not open: its toggle stays off, whatever was clicked.
  CHECK(!before.includeDesign);
}

// A region's draft (Send Feedback on a Region): its screenshot, private,
// through a sign-in.
void regionDraft() {
  const QImage region = picture(120, 80, Qt::red);
  report::FeedbackDialog* form = nullptr;
  const auto signIn = [&form] { form->setCloud(accountCloud(QStringLiteral("Ada Example"))); };
  report::FeedbackDialog dialog(region, false, [](const report::Feedback&) { return false; }, nullptr,
                                trackerCloud(signIn), report::FeedbackStart::Region);
  form = &dialog;
  dialog.show();
  shown<QPlainTextEdit>(&dialog, "feedbackDescription")->setPlainText(QStringLiteral("The label overlaps the icon."));
  const report::Feedback before = dialog.feedback();
  CHECK(before.kind == QLatin1String("bug"));
  CHECK(before.screenshot == region);
  CHECK(before.screenshotPrivate);
  click(&dialog, "feedbackSignIn");
  CHECK(dialog.isVisible());
  CHECK(dialog.routeWords() == QLatin1String("MitCad Cloud as Ada Example"));
  const report::Feedback after = dialog.feedback();
  CHECK(sameDraft(after, before));
  CHECK(after.screenshot == region);
  CHECK(after.screenshotPrivate);
  CHECK(after.description == QLatin1String("The label overlaps the icon."));
  // Signed out again: the region's draft still.
  dialog.setCloud(trackerCloud(signIn));
  CHECK(sameDraft(dialog.feedback(), before));
}

// A region's screenshot that came out empty (mitcad#3961): not attached,
// the form says so with Try Again, which asks for the region again; the
// new picture taken in place, the draft kept.
void emptyRegionScreenshot() {
  const QImage black = picture(120, 80, Qt::black);
  report::FeedbackDialog dialog(black, false, [](const report::Feedback&) { return false; }, nullptr,
                                trackerCloud([] {}), report::FeedbackStart::Region);
  dialog.setScreenshot(black, true);
  dialog.show();
  int again = 0;
  QObject::connect(&dialog, &report::FeedbackDialog::regionAgain, [&again] { ++again; });
  CHECK(shown<QWidget>(&dialog, "feedbackScreenshotEmpty") != nullptr);
  const QLabel* text = shown<QLabel>(&dialog, "feedbackScreenshotEmptyText");
  CHECK(text != nullptr && text->accessibleName().contains(QStringLiteral("came out empty")));
  CHECK(dialog.feedback().screenshot.isNull());
  shown<QPlainTextEdit>(&dialog, "feedbackDescription")->setPlainText(QStringLiteral("The model is missing."));
  click(&dialog, "feedbackRegionAgain");
  CHECK(again == 1);
  // The region picked again gives a picture: attached, the warning gone.
  const QImage region = picture(120, 80, Qt::red);
  dialog.setScreenshot(region, false);
  CHECK(shown<QWidget>(&dialog, "feedbackScreenshotEmpty") == nullptr);
  const report::Feedback after = dialog.feedback();
  CHECK(after.screenshot == region);
  CHECK(after.screenshotPrivate);
  CHECK(after.description == QLatin1String("The model is missing."));
}

// Send Without an Account chosen: an account takes over while signed in;
// signed out, the report goes without one again.
void withoutAccountChosen() {
  report::FeedbackDialog dialog(picture(320, 200, Qt::darkCyan), true, [](const report::Feedback&) { return false; },
                                nullptr, trackerCloud([] {}));
  dialog.show();
  click(&dialog, "feedbackWithoutAccount");
  CHECK(dialog.routeWords() == QLatin1String("MitCad Cloud without an account"));
  fill(&dialog);
  const report::Feedback before = dialog.feedback();
  dialog.setCloud(accountCloud(QStringLiteral("Ada Example"), true));
  CHECK(dialog.routeWords() == QLatin1String("MitCad Cloud as Ada Example"));
  CHECK(sameDraft(dialog.feedback(), before));
  dialog.setCloud(trackerCloud([] {}, true));
  CHECK(dialog.routeWords() == QLatin1String("MitCad Cloud without an account"));
  CHECK(routeText(&dialog) == QLatin1String("To MitCad Cloud without an account"));
  CHECK(sameDraft(dialog.feedback(), before));
}

// Cancel discards the draft as before: the form is rejected and, closed
// with WA_DeleteOnClose as ReportCenter shows it, gone.
void cancelDiscards() {
  auto* dialog = new report::FeedbackDialog(picture(320, 200, Qt::darkCyan), true,
                                            [](const report::Feedback&) { return false; }, nullptr,
                                            trackerCloud([] {}));
  dialog->setAttribute(Qt::WA_DeleteOnClose);
  QPointer<report::FeedbackDialog> form(dialog);
  int result = -1;
  QObject::connect(dialog, &QDialog::finished, [&result](int code) { result = code; });
  dialog->show();
  fill(dialog);
  dialog->setCloud(accountCloud(QStringLiteral("Ada Example")));
  auto* buttons = dialog->findChild<QDialogButtonBox*>();
  CHECK(buttons != nullptr && buttons->button(QDialogButtonBox::Cancel) != nullptr);
  if (buttons != nullptr && buttons->button(QDialogButtonBox::Cancel) != nullptr) {
    buttons->button(QDialogButtonBox::Cancel)->click();
  }
  CHECK(result == QDialog::Rejected);
  QCoreApplication::sendPostedEvents(nullptr, QEvent::DeferredDelete);
  CHECK(form.isNull());
  if (!form.isNull()) {
    delete form.data();
  }
}

} // namespace

int feedbackDraftTests() {
  failures = 0;
  signedInFromTheForm();
  signInCancelled();
  regionDraft();
  emptyRegionScreenshot();
  withoutAccountChosen();
  cancelDiscards();
  return failures;
}

MITCAD_UNIT_TEST(feedbackDraftTests);
