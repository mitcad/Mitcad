// SPDX-License-Identifier: MIT
// The milling operation panel's sections (cam/CamOperationSections.hpp):
// inputs put in section order, stable inside a section, an input beside
// the one before kept with it, one heading per section with its fold and
// remembered key; ids the table lacks go to More.
#include "UnitTests.hpp"
#include "cam/CamOperationSections.hpp"

#include <cstdio>
#include <memory>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

#include <TopoDS_Shape.hxx>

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
using mitcad::CommandContext;
using mitcad::CommandState;
using mitcad::InputDef;

// A summary's context without a model behind it.
class NoModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject&) const override { return QJsonValue(); }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
};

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
  // Each section's summary here: its own heading.
  cam::arrangeOperationSections(inputs, false, [](cam::OpSection section, const CommandState&, const CommandContext&) {
    return cam::operationSectionHeading(section);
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
  CHECK(inputs[13].headingFolded && inputs[13].headingFolded(state));
  state.setChecked(QStringLiteral("tabs"), true);
  CHECK(!inputs[12].headingFolded(state));
  CHECK(inputs[12].headingRemember.isEmpty());
  CHECK(inputs[13].headingRemember == QStringLiteral("cam_op.heights"));
  CHECK(cam::operationSectionRemembered(cam::OpSection::Heights, true) == QStringLiteral("cam_op.heights_drill"));
  CHECK(!cam::operationSectionFolded(cam::OpSection::Heights, true, state));
  // Every section heading has its own section's summary.
  const NoModel context;
  for (const InputDef& def : inputs) {
    if (!def.heading.isEmpty()) {
      CHECK(def.headingSummary && def.headingSummary(state, context) == def.heading);
    }
  }
  bool known = true;
  cam::operationSectionOf(QStringLiteral("mystery"), &known);
  CHECK(!known);
  // A Contour's Tab Layout and Tab Spacing under Tabs (GitHub #1770), its
  // Tab Positions and Tab Shape too (mitcad#6197).
  for (const char* id : {"tab_layout", "tab_count", "tab_spacing", "tab_positions", "tab_shape", "tab_width",
                         "tab_height"}) {
    known = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &known) == cam::OpSection::Tabs);
    CHECK(known);
  }
  // A V-Carve's values and its Clearance Tools under V-Carve, after Depths
  // and before Passes; a V-Carve Clearance's V-Carve under Geometry
  // (mitcad#5844).
  for (const char* id : {"vcarve_start_depth", "vcarve_flat_depth", "vcarve_clearance_offer", "vcarve_corner_sharpen",
                         "vcarve_clearance_tools", "vcarve_clear_1", "vcarve_clear_12"}) {
    known = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &known) == cam::OpSection::VCarve);
    CHECK(known);
  }
  CHECK(cam::operationSectionOf(QStringLiteral("vcarve_of")) == cam::OpSection::Geometry);
  // A Deburr's rows: its edges and their break with the picks.
  for (const char* id : {"deburr_edges", "deburr_only", "deburr_no_holes", "deburr_hole_min",
                         "deburr_hole_max", "deburr_min_angle", "deburr_width", "deburr_tip_offset"}) {
    bool placed = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &placed) == cam::OpSection::Geometry && placed);
  }
  for (const char* id : {"deburr_passes", "deburr_clearance"}) {
    bool placed = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &placed) == cam::OpSection::Passes && placed);
  }
  // Thread Milling's rows: the thread with the picks, its depth with the
  // passes.
  for (const char* id : {"thread_standard", "thread_size", "thread_diameter", "thread_pitch", "thread_starts",
                         "thread_side", "thread_hand"}) {
    bool placed = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &placed) == cam::OpSection::Geometry && placed);
  }
  for (const char* id : {"thread_tip_radius", "thread_depth", "thread_passes", "thread_schedule",
                         "thread_spring_passes", "thread_break_through", "thread_already_drilled"}) {
    bool placed = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &placed) == cam::OpSection::Passes && placed);
  }
  // A Trace's rows in the sections every operation has.
  const auto traced = [](const char* id, cam::OpSection section) {
    bool placed = false;
    return cam::operationSectionOf(QString::fromLatin1(id), &placed) == section && placed;
  };
  for (const char* id : {"trace_sideways", "trace_text", "trace_font", "trace_text_at"}) {
    CHECK(traced(id, cam::OpSection::Geometry));
  }
  for (const char* id : {"trace_line_width", "trace_axial_offset"}) {
    CHECK(traced(id, cam::OpSection::Depths));
  }
  for (const char* id : {"trace_both_ways", "trace_repeat", "trace_preserve_order", "order_by_depth"}) {
    CHECK(traced(id, cam::OpSection::Passes));
  }
  for (const char* id : {"entry", "ramp_angle", "tangential_extension"}) {
    CHECK(traced(id, cam::OpSection::Entry));
  }
  CHECK(cam::operationSectionHeading(cam::OpSection::VCarve) == QStringLiteral("V-Carve"));
  CHECK(cam::operationSectionRemembered(cam::OpSection::VCarve, false) == QStringLiteral("cam_op.v_carve"));
  QVector<InputDef> carve{input("setup"), input("vcarve_flat_depth"), input("step_down"), input("top"),
                          input("vcarve_clear_1")};
  cam::arrangeOperationSections(carve, false, nullptr);
  QStringList carveIds;
  for (const InputDef& def : carve) {
    carveIds << def.id;
  }
  CHECK(carveIds == QStringList({"setup", "top", "vcarve_flat_depth", "vcarve_clear_1", "step_down"}));
  CHECK(carve[2].heading == QStringLiteral("V-Carve"));
  CHECK(!carve[2].headingFolded(state));
  // Waterline Finishing's Descent and its ramp under Passes (mitcad#6016).
  for (const char* id : {"descent", "descent_angle", "descent_stepdown", "descent_feed"}) {
    known = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &known) == cam::OpSection::Passes);
    CHECK(known);
  }
  // A Helical Bore's turns and finishing pass under Passes (mitcad#6014).
  for (const char* id : {"bore_pitch", "bore_angle", "bore_finish", "bore_finish_stock", "bore_finish_feed"}) {
    known = false;
    CHECK(cam::operationSectionOf(QString::fromLatin1(id), &known) == cam::OpSection::Passes);
    CHECK(known);
  }
  return failures;
}

MITCAD_UNIT_TEST(camOperationSectionsTests);
