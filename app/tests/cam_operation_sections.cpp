// SPDX-License-Identifier: MIT
// The milling operation panel's sections (cam/CamOperationSections.hpp):
// inputs put in section order, stable inside a section, an input beside
// the one before kept with it, one heading per section with its fold and
// remembered key; ids the table lacks go to More.
#include "UnitTests.hpp"
#include "cam/CamOperationSections.hpp"

#include <cstdio>

#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_operation_sections.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace cam = mitcad::cam;
using mitcad::CommandState;
using mitcad::InputDef;

InputDef input(const char* id, bool beside = false) {
  InputDef def;
  def.id = QString::fromLatin1(id);
  def.besidePrevious = beside;
  return def;
}

} // namespace

int camOperationSectionsTests() {
  // In today's order, with an old heading and a Pick box beside Top.
  QVector<InputDef> inputs{input("setup"),     input("name"),    input("geometry"),   input("tool"),
                           input("top"),       input("pick_top", true), input("bottom"), input("step_down"),
                           input("clearance"), input("retract"), input("spindle_rpm"), input("feed"),
                           input("stepover"),  input("coolant"), input("tabs"),        input("notes"),
                           input("mystery")};
  inputs[8].heading = QStringLiteral("Heights");
  int asked = 0;
  cam::arrangeOperationSections(inputs, false, [&asked](cam::OpSection, const CommandState&, const auto&) {
    ++asked;
    return QString();
  });
  QStringList ids;
  for (const InputDef& def : inputs) {
    ids << def.id;
  }
  // Coolant first under Feeds and speeds, over the calculator (user
  // 2026-12-14).
  CHECK(ids == QStringList({"setup", "name", "geometry", "tool", "coolant", "spindle_rpm", "feed", "top", "pick_top",
                            "bottom", "step_down", "stepover", "tabs", "clearance", "retract", "notes", "mystery"}));
  // One heading per section, on its first input; none on the header or
  // on the box beside Top.
  QStringList headings;
  for (const InputDef& def : inputs) {
    if (!def.heading.isEmpty()) {
      headings << def.id + QLatin1Char('=') + def.heading;
    }
  }
  CHECK(headings == QStringList({"geometry=Geometry", "tool=Tool", "coolant=Feeds and speeds", "top=Depths",
                                 "step_down=Passes", "tabs=Tabs", "clearance=Heights", "notes=More"}));
  // Folded: feeds, heights (not on a drilling), tabs while off; open:
  // depths. Remembered: not tabs.
  CommandState state;
  CHECK(inputs[4].headingFolded && inputs[4].headingFolded(state));
  CHECK(inputs[7].headingFolded && !inputs[7].headingFolded(state));
  CHECK(inputs[12].headingFolded && inputs[12].headingFolded(state));
  state.setChecked(QStringLiteral("tabs"), true);
  CHECK(!inputs[12].headingFolded(state));
  CHECK(inputs[12].headingRemember.isEmpty());
  CHECK(inputs[13].headingRemember == QStringLiteral("cam_op.heights"));
  CHECK(cam::operationSectionRemembered(cam::OpSection::Heights, true) == QStringLiteral("cam_op.heights_drill"));
  CHECK(!cam::operationSectionFolded(cam::OpSection::Heights, true, state));
  // Every section heading has its summary.
  CHECK(inputs[4].headingSummary != nullptr);
  bool known = true;
  cam::operationSectionOf(QStringLiteral("mystery"), &known);
  CHECK(!known);
  // A Contour's Tab Layout and Tab Spacing under Tabs (GitHub #1770).
  for (const char* id : {"tab_layout", "tab_count", "tab_spacing", "tab_width", "tab_height"}) {
    known = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &known) == cam::OpSection::Tabs);
    CHECK(known);
  }
  return failures;
}

MITCAD_UNIT_TEST(camOperationSectionsTests);
