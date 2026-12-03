// SPDX-License-Identifier: MIT
// Feedback and error reports through MitCad Cloud (mitcad#1961): every
// text section of a report in the text group (the report's own visibility),
// the diagnostics, the recent log and the contact in groups of their own;
// the parts sent with the masking as previewed (nothing masked again,
// nothing left out but the unchecked sections); the kind by the duplicate
// key; the platform's name; My Reports' status and visibility in words.
#include "UnitTests.hpp"
#include "report/ReportText.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "report_cloud.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace report = mitcad::report;

report::Report crash() {
  report::Report r;
  r.title = QStringLiteral("Crash: SIGSEGV in mitcad::fillet [mitcad-0123456789ab]");
  r.key = QStringLiteral("0123456789ab");
  r.sections << report::Section{QStringLiteral("description"), QStringLiteral("What I was doing"),
                                QStringLiteral("A fillet on <path>/<file>.mitcad"), true, false, true};
  r.sections << report::Section{QStringLiteral("error"), QStringLiteral("What happened"),
                                QStringLiteral("MitCad crashed: SIGSEGV."), true, false, true};
  r.sections << report::Section{QStringLiteral("stack"), QStringLiteral("Stack"),
                                QStringLiteral("mitcad: mitcad::fillet() + 0x1a"), true, true, true};
  r.sections << report::Section{QStringLiteral("actions"), QStringLiteral("Recent actions"),
                                QStringLiteral("10:00:00 command solid.fillet"), false, true, true};
  r.sections << report::Section{QStringLiteral("contact"), QStringLiteral("Contact"),
                                QStringLiteral("ada@example.invalid"), true, false, false};
  r.sections << report::Section{QStringLiteral("diagnostics"), QStringLiteral("Diagnostics"),
                                QStringLiteral("MitCad 0.70\nSystem: <host>"), true, true, true};
  r.sections << report::Section{QStringLiteral("log"), QStringLiteral("Recent log"),
                                QStringLiteral("Opened <path>/<file>.mitcad"), true, true, true};
  return r;
}

void groups() {
  CHECK(report::visibilityGroup(QStringLiteral("description")) == QLatin1String("text"));
  CHECK(report::visibilityGroup(QStringLiteral("error")) == QLatin1String("text"));
  CHECK(report::visibilityGroup(QStringLiteral("stack")) == QLatin1String("text"));
  CHECK(report::visibilityGroup(QStringLiteral("actions")) == QLatin1String("text"));
  CHECK(report::visibilityGroup(QStringLiteral("diagnostics")) == QLatin1String("diagnostics"));
  CHECK(report::visibilityGroup(QStringLiteral("log")) == QLatin1String("logs"));
  CHECK(report::visibilityGroup(QStringLiteral("contact")) == QLatin1String("contact"));
}

void parts() {
  const report::CloudParts parts = report::cloudParts(crash());
  // The text sections as Markdown, as previewed (masked already).
  CHECK(parts.text.startsWith(QStringLiteral("### What I was doing\n\nA fillet on <path>/<file>.mitcad")));
  CHECK(parts.text.contains(QStringLiteral("### What happened\n\nMitCad crashed: SIGSEGV.")));
  CHECK(parts.text.contains(QStringLiteral("### Stack\n\n```\nmitcad: mitcad::fillet() + 0x1a\n```")));
  // An unchecked section is left out.
  CHECK(!parts.text.contains(QStringLiteral("Recent actions")));
  // No footer: the key and the version are fields of their own.
  CHECK(!parts.text.contains(QStringLiteral("duplicate key")));
  CHECK(!parts.text.contains(QStringLiteral("Sent from MitCad")));
  // The other groups apart, never in the text.
  CHECK(parts.diagnostics == QLatin1String("MitCad 0.70\nSystem: <host>"));
  CHECK(!parts.text.contains(QStringLiteral("Diagnostics")));
  CHECK(parts.log == QLatin1String("Opened <path>/<file>.mitcad"));
  CHECK(!parts.text.contains(QStringLiteral("Recent log")));
  CHECK(parts.contact == QLatin1String("ada@example.invalid"));
  CHECK(!parts.text.contains(QStringLiteral("ada@example.invalid")));

  report::Report none = crash();
  for (report::Section& section : none.sections) {
    section.included = false;
  }
  const report::CloudParts empty = report::cloudParts(none);
  CHECK(empty.text.isEmpty() && empty.diagnostics.isEmpty() && empty.log.isEmpty() && empty.contact.isEmpty());
}

void kinds() {
  report::Report feedback;
  feedback.kind = QStringLiteral("wish");
  CHECK(report::reportKind(feedback) == QLatin1String("wish"));
  feedback.kind.clear();
  CHECK(report::reportKind(feedback) == QLatin1String("other"));
  CHECK(report::reportKind(crash()) == QLatin1String("bug"));
  const QString platform = report::cloudPlatform();
  CHECK(!platform.isEmpty());
#if defined(Q_OS_LINUX)
  CHECK(platform == QLatin1String("linux"));
#elif defined(Q_OS_WIN)
  CHECK(platform == QLatin1String("windows"));
#elif defined(Q_OS_MACOS)
  CHECK(platform == QLatin1String("macos"));
#endif
}

void words() {
  CHECK(report::cloudStatusText(QStringLiteral("needs_info"), QString()) == QLatin1String("Needs info"));
  CHECK(report::cloudStatusText(QStringLiteral("fixed"), QStringLiteral("0.64")) == QLatin1String("Fixed in 0.64"));
  CHECK(report::cloudStatusText(QStringLiteral("fixed"), QString()) == QLatin1String("Fixed"));
  CHECK(report::cloudStatusText(QStringLiteral("wont_do"), QString()) == QLatin1String("Won't do"));
  CHECK(report::cloudStatusText(QStringLiteral("in_progress"), QString()) == QLatin1String("In progress"));
  CHECK(report::cloudVisibilityText(QStringLiteral("public"), QStringLiteral("Example Machines")) ==
        QLatin1String("Public"));
  CHECK(report::cloudVisibilityText(QStringLiteral("private"), QString()) == QLatin1String("Private"));
  CHECK(report::cloudVisibilityText(QStringLiteral("private"), QStringLiteral("Example Machines")) ==
        QLatin1String("Private to Example Machines"));
}

int reportCloudTests() {
  failures = 0;
  groups();
  parts();
  kinds();
  words();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(reportCloudTests);
