// SPDX-License-Identifier: MIT
// The CAM panels' tabs (cam/CamPanelTabs.hpp): which tab an input is on,
// Setup and Name above them, one beside another on its tab, the rows'
// order left as it is; and a tab's name on lines that fit it.
#include "UnitTests.hpp"
#include "cam/CamPanelTabs.hpp"
#include "framework/TabCaption.hpp"

#include <algorithm>
#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_panel_tabs.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandDef;
using mitcad::InputDef;

CommandDef panel(std::initializer_list<const char*> ids) {
  CommandDef def;
  for (const char* id : ids) {
    InputDef input;
    input.id = QString::fromLatin1(id);
    def.inputs.push_back(input);
  }
  return def;
}

QString tabOf(const CommandDef& def, const char* id) {
  const auto input = std::find_if(def.inputs.begin(), def.inputs.end(),
                                  [id](const InputDef& each) { return each.id == QLatin1String(id); });
  return input != def.inputs.end() ? input->tab : QStringLiteral("none such");
}

// Every tab an input names is one the panel has.
bool whole(const CommandDef& def) {
  return std::all_of(def.inputs.begin(), def.inputs.end(), [&def](const InputDef& input) {
    return input.tab.isEmpty() || std::any_of(def.tabs.begin(), def.tabs.end(),
                                              [&input](const mitcad::PanelTab& tab) { return tab.id == input.tab; });
  });
}

int camPanelTabsTests() {
  CommandDef op = panel({"setup", "name", "bodies", "tool", "coolant", "feed", "top", "pick_top", "optimal_load",
                         "vcarve_flat_depth", "peck_reduction", "tabs", "entry", "lift_height", "clearance", "spindle",
                         "notes", "suggest_tool", "an_input_of_tomorrow"});
  op.inputs[7].besidePrevious = true;
  mitcad::cam::tabOperationPanel(op);
  CHECK(op.tabs.size() == 5 && op.tabs.front().id == QStringLiteral("geometry"));
  CHECK(whole(op));
  CHECK(tabOf(op, "setup").isEmpty() && tabOf(op, "name").isEmpty());
  CHECK(tabOf(op, "bodies") == QStringLiteral("geometry") && tabOf(op, "notes") == QStringLiteral("geometry"));
  for (const char* id : {"tool", "coolant", "feed", "spindle", "suggest_tool"}) {
    CHECK(tabOf(op, id) == QStringLiteral("tool"));
  }
  for (const char* id : {"top", "pick_top", "clearance"}) {
    CHECK(tabOf(op, id) == QStringLiteral("heights"));
  }
  for (const char* id : {"optimal_load", "vcarve_flat_depth", "peck_reduction", "tabs"}) {
    CHECK(tabOf(op, id) == QStringLiteral("passes"));
  }
  CHECK(tabOf(op, "entry") == QStringLiteral("moves") && tabOf(op, "lift_height") == QStringLiteral("moves"));
  // An input the table does not know is on a tab all the same.
  CHECK(!tabOf(op, "an_input_of_tomorrow").isEmpty());
  CHECK(op.inputs.front().id == QStringLiteral("setup") && op.inputs.back().id == QStringLiteral("an_input_of_tomorrow"));

  CommandDef setup = panel({"name", "bodies", "fixtures", "stock", "stock_bore", "origin", "clamp_height", "machine",
                            "probe", "program_number", "notes"});
  mitcad::cam::tabSetupPanel(setup);
  CHECK(whole(setup));
  CHECK(tabOf(setup, "name").isEmpty() && tabOf(setup, "fixtures") == QStringLiteral("part"));
  CHECK(tabOf(setup, "stock_bore") == QStringLiteral("stock") && tabOf(setup, "clamp_height") == QStringLiteral("zero"));
  CHECK(tabOf(setup, "probe") == QStringLiteral("machine") && tabOf(setup, "notes") == QStringLiteral("program"));

  CommandDef pattern = panel({"operations", "name", "placement", "direction", "spacing2", "order", "skipped"});
  mitcad::cam::tabPatternPanel(pattern);
  CHECK(whole(pattern) && tabOf(pattern, "operations").isEmpty());
  CHECK(tabOf(pattern, "spacing2") == QStringLiteral("copies") && tabOf(pattern, "skipped") == QStringLiteral("order"));

  CommandDef edge = panel({"setup", "name", "router_edge", "tool", "step_down", "clearance", "retract", "spindle_rpm",
                           "coolant"});
  mitcad::cam::tabRouterEdgePanel(edge);
  CHECK(whole(edge) && tabOf(edge, "name").isEmpty());
  CHECK(tabOf(edge, "coolant") == QStringLiteral("tool") && tabOf(edge, "retract") == QStringLiteral("heights"));

  // A long name, as a translation may have: on two lines, broken where they
  // are the most alike; a single long word stays whole for the tab to cut.
  const auto lines = [](const char* name) {
    return mitcad::tabCaptionLines(
        QString::fromLatin1(name), [](const QString& text) { return static_cast<int>(text.size()); }, 10);
  };
  CHECK(lines("Geometry") == QStringList{QStringLiteral("Geometry")});
  CHECK(lines("Heights of the cut") == (QStringList{QStringLiteral("Heights"), QStringLiteral("of the cut")}));
  CHECK(lines("Bearbeitungsgeometrie") == QStringList{QStringLiteral("Bearbeitungsgeometrie")});
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(camPanelTabsTests);
