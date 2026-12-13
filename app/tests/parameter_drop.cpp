// SPDX-License-Identifier: MIT
// Dragged user parameters in the Parameters table (browser/ParameterDrop,
// mitcad#2180, mitcad#4501, GitHub mitcad/Mitcad#1570): which group a row
// takes them into, the same answer for the green or red frame and for the
// move on release; refused outside User Parameters with No grouping, for
// blank space and for a drag from elsewhere; and the frame inside the
// viewport at any width and horizontal scroll.
#include "UnitTests.hpp"
#include "browser/ParameterDrop.hpp"

#include <cstdio>
#include <optional>

#include <QRect>
#include <QRectF>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "parameter_drop.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

ParameterDropRow sectionRow(const QString& section) {
  ParameterDropRow row;
  row.section = section;
  row.sectionRow = true;
  return row;
}

ParameterDropRow groupRow(const QString& path) {
  ParameterDropRow row;
  row.section = QStringLiteral("users");
  row.group = path;
  return row;
}

ParameterDropRow parameterRow(const QString& section, const QString& inGroup) {
  ParameterDropRow row;
  row.section = section;
  row.inGroup = inGroup;
  return row;
}

// Taken into `group` ("" User Parameters itself).
bool takes(const std::optional<ParameterDropRow>& row, const QString& group) {
  const std::optional<QString> to = parameterDropGroup(true, row);
  return to.has_value() && *to == group;
}

bool refuses(const std::optional<ParameterDropRow>& row) { return !parameterDropGroup(true, row).has_value(); }

void allowedRows() {
  // A group's row and a nested group's row: that group.
  CHECK(takes(groupRow(QStringLiteral("Cabinet")), QStringLiteral("Cabinet")));
  CHECK(takes(groupRow(QStringLiteral("Cabinet/Doors")), QStringLiteral("Cabinet/Doors")));
  // A parameter's row in a group, a nested one too: its group.
  CHECK(takes(parameterRow(QStringLiteral("users"), QStringLiteral("Cabinet")), QStringLiteral("Cabinet")));
  CHECK(takes(parameterRow(QStringLiteral("users"), QStringLiteral("Cabinet/Doors")),
              QStringLiteral("Cabinet/Doors")));
  // User Parameters' own row and a row directly under it (an ungrouped
  // parameter, the empty row): User Parameters, not a group.
  const std::optional<QString> heading = parameterDropGroup(true, sectionRow(QStringLiteral("users")));
  CHECK(heading.has_value() && heading->isEmpty());
  const std::optional<QString> ungrouped = parameterDropGroup(true, parameterRow(QStringLiteral("users"), QString()));
  CHECK(ungrouped.has_value() && ungrouped->isEmpty());
}

void refusedRows() {
  // Model Parameters and Published, their own rows and their parameters.
  CHECK(refuses(sectionRow(QStringLiteral("models"))));
  CHECK(refuses(parameterRow(QStringLiteral("models"), QString())));
  CHECK(refuses(sectionRow(QStringLiteral("favorites"))));
  CHECK(refuses(parameterRow(QStringLiteral("favorites"), QStringLiteral("Cabinet"))));
  // The grouped views (mitcad#3255): their headings and parameters are
  // no groups, also when the parameter is in one of the user's groups.
  CHECK(refuses(sectionRow(QStringLiteral("grouped"))));
  CHECK(refuses(parameterRow(QStringLiteral("grouped"), QStringLiteral("Cabinet"))));
  // Blank space under the rows.
  CHECK(refuses(std::nullopt));
  // A drag from elsewhere (another window, a file): refused on every row.
  CHECK(!parameterDropGroup(false, groupRow(QStringLiteral("Cabinet"))).has_value());
  CHECK(!parameterDropGroup(false, sectionRow(QStringLiteral("users"))).has_value());
}

void frameInsideTheViewport() {
  // A row indented one level (the branch's room 20 px): the frame from the
  // branch's room to 2 px before the viewport's right edge, 1 px inside
  // the row's top, to its bottom.
  const QRect row(40, 60, 900, 22);
  const QRectF wide = parameterDropFrame(row, 20, 600);
  CHECK(wide.left() == 21.0);
  CHECK(wide.right() == 598.0);
  CHECK(wide.top() == 61.0);
  CHECK(wide.bottom() == row.bottom());
  // A narrow viewport: still inside it.
  const QRectF narrow = parameterDropFrame(row, 20, 160);
  CHECK(narrow.left() >= 0.0 && narrow.right() <= 160.0 && narrow.width() > 0.0);
  // Scrolled sideways: the row's left before the viewport, the frame from
  // the viewport's left edge.
  const QRectF scrolled = parameterDropFrame(QRect(-300, 60, 900, 22), 20, 400);
  CHECK(scrolled.left() == 1.0 && scrolled.right() == 398.0);
  // The Name column scrolled away to the right of a very narrow view: a
  // frame at the viewport's right end, never past it.
  const QRectF far = parameterDropFrame(QRect(700, 60, 900, 22), 20, 100);
  CHECK(far.left() < far.right() && far.right() <= 100.0 && far.left() >= 0.0);
  // A top-level row (a section's) with no room before it.
  const QRectF top = parameterDropFrame(QRect(0, 0, 500, 20), 20, 500);
  CHECK(top.left() == 1.0);
  // No row, no frame.
  CHECK(parameterDropFrame(QRect(), 20, 500).isEmpty());
}

} // namespace

int parameterDropTests() {
  allowedRows();
  refusedRows();
  frameInsideTheViewport();
  return failures;
}
MITCAD_UNIT_TEST(parameterDropTests);
