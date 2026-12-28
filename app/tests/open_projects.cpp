// SPDX-License-Identifier: MIT
// The Projects panel's projects (mitcad#2469): only the open ones, in the
// order they were opened. Two projects opened in two tabs are both listed,
// first come first; a project whose last design closed leaves and the
// others keep their order; one opened again comes last; a loose design or
// a window without a project ("") adds nothing; a project open in two
// tabs is listed once and stays while one of them is open.
#include "UnitTests.hpp"
#include "projects/OpenProjects.hpp"

#include <cstdio>

#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "open_projects.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kAlpha = QStringLiteral("/work/Alpha");
const QString kBeta = QStringLiteral("/work/Beta");
const QString kGamma = QStringLiteral("/work/Gamma");

void orderTests() {
  // Nothing open: nothing listed; a loose design's window has no project.
  CHECK(openProjectOrder({}, {}).isEmpty());
  CHECK(openProjectOrder({}, {QString(), QString()}).isEmpty());
  // Two projects in two tabs, in the windows' order.
  QStringList order = openProjectOrder({}, {kAlpha, QString(), kBeta});
  CHECK(order == (QStringList{kAlpha, kBeta}));
  // The windows' order changes (a tab dragged): the projects keep theirs.
  order = openProjectOrder(order, {kBeta, kAlpha});
  CHECK(order == (QStringList{kAlpha, kBeta}));
  // A third one opened: last.
  order = openProjectOrder(order, {kBeta, kGamma, kAlpha});
  CHECK(order == (QStringList{kAlpha, kBeta, kGamma}));
  // The last design of the first one closed: it leaves, the others keep
  // their order.
  order = openProjectOrder(order, {kGamma, kBeta});
  CHECK(order == (QStringList{kBeta, kGamma}));
  // Opened again: after the others.
  order = openProjectOrder(order, {kAlpha, kBeta, kGamma});
  CHECK(order == (QStringList{kBeta, kGamma, kAlpha}));
  // Open in two tabs: listed once, and still listed while one tab has it.
  order = openProjectOrder(order, {kAlpha, kAlpha, kBeta, kGamma});
  CHECK(order == (QStringList{kBeta, kGamma, kAlpha}));
  order = openProjectOrder(order, {kAlpha, kGamma});
  CHECK(order == (QStringList{kGamma, kAlpha}));
  // The same folder written otherwise (a trailing separator, "..").
  order = openProjectOrder(order, {QStringLiteral("/work/Gamma/"), QStringLiteral("/work/x/../Alpha")});
  CHECK(order == (QStringList{kGamma, kAlpha}));
  CHECK(openProjectOrder({}, {QStringLiteral("/work/x/../Alpha/")}) == QStringList{kAlpha});
#ifdef _WIN32
  // Windows' folders ignore case and take either separator.
  CHECK(openProjectOrder({QStringLiteral("C:/Work/Alpha")}, {QStringLiteral("c:\\work\\alpha")}) ==
        QStringList{QStringLiteral("C:/Work/Alpha")});
#endif
  // Every design closed: none.
  CHECK(openProjectOrder(order, {QString()}).isEmpty());
}

} // namespace

int openProjectsTests() {
  failures = 0;
  orderTests();
  return failures;
}
MITCAD_UNIT_TEST(openProjectsTests);
