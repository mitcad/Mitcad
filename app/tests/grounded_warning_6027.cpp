// SPDX-License-Identifier: MIT
// Warn when no component is grounded (mitcad#6027, GitHub mitcad/Mitcad#1858):
// Preferences › Assembly's setting, off by default and saved; the rule the
// open applies (no occurrences: no warning; occurrences, none grounded: a
// warning; one grounded: none; a grounded occurrence deeper down does not
// count, the root's own occurrences do); and the warning's text, which
// names no design, id or place.
#include "UnitTests.hpp"
#include "browser/GroundedWarning.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QSettings>
#include <QTemporaryDir>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "grounded_warning_6027.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Occurrence occurrence(const QString& uid, bool grounded) {
  DocumentSnapshot::Occurrence placed;
  placed.uid = uid;
  placed.name = uid;
  placed.path = uid;
  placed.component = QStringLiteral("C1");
  placed.grounded = grounded;
  return placed;
}

// Off by default; saved; a second save of the same value changes nothing.
void settingTests() {
  QSettings().remove(QStringLiteral("assembly/warnNoGroundedComponent"));
  CHECK(!warnNoGroundedComponent());
  CHECK(setWarnNoGroundedComponent(true));
  CHECK(warnNoGroundedComponent());
  CHECK(QSettings().value(QStringLiteral("assembly/warnNoGroundedComponent")).toBool());
  CHECK(!setWarnNoGroundedComponent(true));
  CHECK(setWarnNoGroundedComponent(false));
  CHECK(!warnNoGroundedComponent());
  CHECK(!setWarnNoGroundedComponent(false));
}

void ruleTests() {
  // No occurrences (bodies in the root only, or a new design): none.
  CHECK(!lacksGroundedComponent({}));
  // Occurrences, none grounded: the warning.
  CHECK(lacksGroundedComponent({occurrence(QStringLiteral("O1"), false)}));
  CHECK(lacksGroundedComponent({occurrence(QStringLiteral("O1"), false), occurrence(QStringLiteral("O2"), false)}));
  // One grounded: none, wherever it is in the list.
  CHECK(!lacksGroundedComponent({occurrence(QStringLiteral("O1"), true)}));
  CHECK(!lacksGroundedComponent({occurrence(QStringLiteral("O1"), false), occurrence(QStringLiteral("O2"), true)}));
  // A grounded occurrence inside a sub-assembly holds only its own parent's
  // contents: the root's occurrences are what a drag moves.
  DocumentSnapshot::Occurrence sub = occurrence(QStringLiteral("O1"), false);
  sub.children.append(occurrence(QStringLiteral("O1/O2"), true));
  CHECK(lacksGroundedComponent({sub}));
}

void messageTests() {
  const QString message = noGroundedComponentMessage();
  CHECK(message.contains(QStringLiteral("no grounded component")));
  CHECK(message.contains(QStringLiteral("Ground")));
  CHECK(!message.contains(QStringLiteral("O1")));
}

} // namespace

int groundedWarning6027Tests() {
  failures = 0;
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("grounded_warning_6027"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir folder;
  CHECK(folder.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, folder.path());
  settingTests();
  ruleTests();
  messageTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(groundedWarning6027Tests);
