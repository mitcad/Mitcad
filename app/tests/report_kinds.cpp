// SPDX-License-Identifier: MIT
// MitCad Cloud's question kind and its status (mitcad#2725, the service's
// mitcad-cloud#86): a question sent as the kind question, a known kind
// kept and an unknown one sorted by the duplicate key; the closed status
// answered shown as Answered in My Reports and in the notices.
#include "UnitTests.hpp"
#include "report/ReportText.hpp"

#include <cstdio>

#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "report_kinds.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace report = mitcad::report;

void questionKind() {
  report::Report question;
  question.title = QStringLiteral("Question: Mirror a component");
  question.kind = QStringLiteral("question");
  CHECK(report::reportKind(question) == QLatin1String("question"));
  // The other kinds stay as they were.
  for (const char* kind : {"bug", "wish", "other"}) {
    report::Report feedback;
    feedback.kind = QString::fromLatin1(kind);
    CHECK(report::reportKind(feedback) == QLatin1String(kind));
  }
  // The form's Tweak and Feature (mitcad#2563) go as the service's wish.
  for (const char* kind : {"tweak", "feature"}) {
    report::Report feedback;
    feedback.kind = QString::fromLatin1(kind);
    CHECK(report::reportKind(feedback) == QLatin1String("wish"));
    CHECK(report::cloudKind(feedback.kind) == QLatin1String("wish"));
  }
  CHECK(report::cloudKind(QStringLiteral("question")) == QLatin1String("question"));
  CHECK(report::feedbackTitle(QStringLiteral("question"), QStringLiteral("Mirror a component")) ==
        QStringLiteral("Question: Mirror a component"));
  // A kind the form never sends: by the duplicate key.
  report::Report unknown;
  unknown.kind = QStringLiteral("praise");
  CHECK(report::reportKind(unknown) == QLatin1String("other"));
  unknown.key = QStringLiteral("0123456789ab");
  CHECK(report::reportKind(unknown) == QLatin1String("bug"));
}

void answeredStatus() {
  CHECK(report::cloudStatusText(QStringLiteral("answered"), QString()) == QLatin1String("Answered"));
  // The version of a fix never goes with an answered question.
  CHECK(report::cloudStatusText(QStringLiteral("answered"), QStringLiteral("0.64")) == QLatin1String("Answered"));
  CHECK(report::cloudNoticeText(QStringLiteral("feedback.status"), QStringLiteral("Mirror a component"),
                                QStringLiteral("answered")) == QStringLiteral("“Mirror a component” is now Answered."));
}

int reportKindsTests() {
  failures = 0;
  questionKind();
  answeredStatus();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(reportKindsTests);
