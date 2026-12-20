// SPDX-License-Identifier: MIT
#include "CamOperationSections.hpp"

#include <algorithm>
#include <utility>
#include <vector>

#include <QCoreApplication>
#include <QHash>
#include <QtLogging>

namespace mitcad::cam {
namespace {

const QHash<QString, OpSection>& sectionTable() {
  static const QHash<QString, OpSection> table = [] {
    QHash<QString, OpSection> t;
    const auto put = [&t](OpSection section, std::initializer_list<const char*> ids) {
      for (const char* id : ids) {
        t.insert(QString::fromLatin1(id), section);
      }
    };
    put(OpSection::Header, {"setup", "name"});
    put(OpSection::Geometry,
        {"bodies", "live", "plane_c", "plane_b", "sub_spindle", "spindle_order", "geometry", "text_left_out",
         "hole_mode", "hole_min", "hole_max", "hole_same_depth", "hole_same_top", "hole_partial", "hole_fix",
         "stock_contours", "extension_method", "stock_offset", "side", "flipped_outlines", "rest_source",
         "rest_operation", "from_tool", "slope", "chamfer_width", "chamfer_tip_offset", "chamfer_clearance"});
    put(OpSection::Tool, {"tool", "tool_from_holes", "oversize_ok"});
    put(OpSection::FeedsAndSpeeds,
        {"coolant", "calc_material", "calc_note", "spindle_rpm", "feed", "plunge_feed", "feed_per_rev"});
    put(OpSection::Depths, {"top", "bottom", "auto_bottom_from_selection", "legacy_auto_bottom", "pick_top",
                            "pick_bottom", "chamfer_diameter", "height_pick", "height_pick_note", "height_fix"});
    put(OpSection::Passes,
        {"step_down", "finishing_stepdowns", "finishing_stepdown", "stepover", "optimal_load", "max_engagement",
         "min_cutting_radius", "adaptive", "angle", "stock_to_leave", "axial_stock_to_leave", "finishing",
         "finishing_count", "finishing_stepover", "finish_feedrate", "repeat_finishing_pass", "finishing_overlap",
         "finish_only_at_final_depth", "direction", "order_by_depth", "order_by_step", "facing_rows", "one_way"});
    put(OpSection::Drilling,
        {"drill_cycle", "hole_order", "drill_dwell", "peck_reduction", "min_peck", "tip_through", "break_through", "canned"});
    put(OpSection::Tabs, {"tabs", "tab_layout", "tab_count", "tab_spacing", "tab_width", "tab_height"});
    put(OpSection::Entry,
        {"contour_ramp", "contour_ramp_angle", "contour_ramp_stepdown", "contour_ramp_feed", "entry", "ramp_angle",
         "helix_diameter", "helix_radius", "helix_angle", "min_ramp_diameter", "max_ramp_stepdown", "ramp_clearance",
         "lead", "lead_kind", "lead_radius", "lead_linear", "lead_out_same", "lead_out_kind", "lead_out_radius",
         "lead_out_linear", "entry_positions", "tangential_extension"});
    put(OpSection::Heights,
        {"clearance", "retract", "feed_height", "pick_clearance", "pick_retract", "pick_feed_height"});
    put(OpSection::Linking, {"transition_type", "no_engagement_feed", "lift_height"});
    // Coolant sits over Calculate… (user 2026-12-14): chosen first, the
    // calculator takes it.
    put(OpSection::SpindleAndCoolant, {"spindle"});
    put(OpSection::More, {"copy_from", "background", "notes", "suggest_tool", "drill_smaller", "drill_larger"});
    return t;
  }();
  return table;
}

} // namespace

OpSection operationSectionOf(const QString& id, bool* known) {
  const auto& table = sectionTable();
  const auto found = table.find(id);
  if (known != nullptr) {
    *known = found != table.end();
  }
  return found != table.end() ? found.value() : OpSection::More;
}

QString operationSectionHeading(OpSection section) {
  switch (section) {
  case OpSection::Header:
    return {};
  case OpSection::Geometry:
    return QCoreApplication::translate("CamOperationSections", "Geometry");
  case OpSection::Tool:
    return QCoreApplication::translate("CamOperationSections", "Tool");
  case OpSection::FeedsAndSpeeds:
    return QCoreApplication::translate("CamOperationSections", "Feeds and speeds");
  case OpSection::Depths:
    return QCoreApplication::translate("CamOperationSections", "Depths");
  case OpSection::Passes:
    return QCoreApplication::translate("CamOperationSections", "Passes");
  case OpSection::Drilling:
    return QCoreApplication::translate("CamOperationSections", "Drilling");
  case OpSection::Tabs:
    return QCoreApplication::translate("CamOperationSections", "Tabs");
  case OpSection::Entry:
    return QCoreApplication::translate("CamOperationSections", "Entry");
  case OpSection::Heights:
    return QCoreApplication::translate("CamOperationSections", "Heights");
  case OpSection::Linking:
    return QCoreApplication::translate("CamOperationSections", "Linking");
  case OpSection::SpindleAndCoolant:
    return QCoreApplication::translate("CamOperationSections", "Spindle");
  case OpSection::More:
    return QCoreApplication::translate("CamOperationSections", "More");
  }
  return {};
}

bool operationSectionFolded(OpSection section, bool drill, const CommandState& state) {
  switch (section) {
  case OpSection::FeedsAndSpeeds:
  case OpSection::Entry:
  case OpSection::Linking:
  case OpSection::SpindleAndCoolant:
  case OpSection::More:
    return true;
  case OpSection::Tabs:
    return !state.checked(QStringLiteral("tabs"));
  case OpSection::Heights:
    return !drill;
  default:
    return false;
  }
}

QString operationSectionRemembered(OpSection section, bool drill) {
  switch (section) {
  case OpSection::Header:
  case OpSection::Tabs:
    return {};
  case OpSection::Geometry:
    return QStringLiteral("cam_op.geometry");
  case OpSection::Tool:
    return QStringLiteral("cam_op.tool");
  case OpSection::FeedsAndSpeeds:
    return QStringLiteral("cam_op.feeds");
  case OpSection::Depths:
    return QStringLiteral("cam_op.depths");
  case OpSection::Passes:
    return QStringLiteral("cam_op.passes");
  case OpSection::Drilling:
    return QStringLiteral("cam_op.drilling");
  case OpSection::Entry:
    return QStringLiteral("cam_op.entry");
  case OpSection::Heights:
    return drill ? QStringLiteral("cam_op.heights_drill") : QStringLiteral("cam_op.heights");
  case OpSection::Linking:
    return QStringLiteral("cam_op.linking");
  case OpSection::SpindleAndCoolant:
    return QStringLiteral("cam_op.spindle");
  case OpSection::More:
    return QStringLiteral("cam_op.more");
  }
  return {};
}

void arrangeOperationSections(
    QVector<InputDef>& inputs, bool drill,
    const std::function<QString(OpSection, const CommandState&, const CommandContext&)>& summary) {
  // Each input's section; one beside the input before it takes its section.
  std::vector<std::pair<OpSection, int>> keyed;
  keyed.reserve(static_cast<std::size_t>(inputs.size()));
  OpSection previous = OpSection::Header;
  for (int i = 0; i < inputs.size(); ++i) {
    InputDef& input = inputs[i];
    OpSection section = previous;
    if (!input.besidePrevious) {
      bool known = false;
      section = operationSectionOf(input.id, &known);
      if (!known) {
        qDebug().noquote() << QStringLiteral("CAM operation panel: input %1 has no section: More").arg(input.id);
      }
    }
    previous = section;
    keyed.emplace_back(section, i);
    // Today's headings go: each section gets its own below.
    input.heading.clear();
    input.headingFolded = nullptr;
    input.headingSummary = nullptr;
    input.headingRemember.clear();
  }
  // By section; Coolant first in its section, over the calculator.
  const auto coolantFirst = [&inputs](int index) { return inputs[index].id == QStringLiteral("coolant") ? 0 : 1; };
  std::stable_sort(keyed.begin(), keyed.end(), [&coolantFirst](const auto& a, const auto& b) {
    if (a.first != b.first) {
      return static_cast<int>(a.first) < static_cast<int>(b.first);
    }
    return coolantFirst(a.second) < coolantFirst(b.second);
  });
  QVector<InputDef> sorted;
  sorted.reserve(inputs.size());
  bool first = true;
  OpSection current = OpSection::Header;
  for (const auto& entry : keyed) {
    const OpSection section = entry.first;
    InputDef input = std::move(inputs[entry.second]);
    if (section != OpSection::Header && (first || section != current) && !input.besidePrevious) {
      input.heading = operationSectionHeading(section);
      input.headingFolded = [section = section, drill](const CommandState& state) {
        return operationSectionFolded(section, drill, state);
      };
      if (summary) {
        input.headingSummary = [section = section, summary](const CommandState& state, const CommandContext& context) {
          return summary(section, state, context);
        };
      }
      input.headingRemember = operationSectionRemembered(section, drill);
    }
    first = false;
    current = section;
    sorted.push_back(std::move(input));
  }
  inputs = std::move(sorted);
}

} // namespace mitcad::cam
