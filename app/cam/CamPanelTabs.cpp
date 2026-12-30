// SPDX-License-Identifier: MIT
#include "CamPanelTabs.hpp"

#include <QCoreApplication>
#include <QHash>

#include "CamOperationSections.hpp"

namespace mitcad::cam {
namespace {

PanelTab geometryTab() {
  return {QStringLiteral("geometry"), QCoreApplication::translate("CamPanelTabs", "Geometry"),
          QStringLiteral("panel-tab-geometry")};
}
PanelTab toolTab() {
  return {QStringLiteral("tool"), QCoreApplication::translate("CamPanelTabs", "Tool"), QStringLiteral("panel-tab-tool")};
}
PanelTab heightsTab() {
  return {QStringLiteral("heights"), QCoreApplication::translate("CamPanelTabs", "Heights"),
          QStringLiteral("panel-tab-heights")};
}
PanelTab passesTab() {
  return {QStringLiteral("passes"), QCoreApplication::translate("CamPanelTabs", "Passes"),
          QStringLiteral("panel-tab-passes")};
}
PanelTab movesTab() {
  return {QStringLiteral("moves"), QCoreApplication::translate("CamPanelTabs", "Moves"),
          QStringLiteral("panel-tab-moves")};
}

QString tabOfInput(const QString& id) {
  // Which tool the holes ask for: with the tool, not under More.
  if (id == QStringLiteral("suggest_tool") || id == QStringLiteral("drill_smaller") ||
      id == QStringLiteral("drill_larger")) {
    return QStringLiteral("tool");
  }
  switch (operationSectionOf(id)) {
  case OpSection::Header:
    return {};
  case OpSection::Tool:
  case OpSection::FeedsAndSpeeds:
  case OpSection::SpindleAndCoolant:
    return QStringLiteral("tool");
  case OpSection::Depths:
  case OpSection::Heights:
    return QStringLiteral("heights");
  case OpSection::VCarve:
  case OpSection::Passes:
  case OpSection::Drilling:
  case OpSection::Tabs:
    return QStringLiteral("passes");
  case OpSection::Entry:
  case OpSection::Linking:
    return QStringLiteral("moves");
  case OpSection::Geometry:
  case OpSection::More: // Copy Settings From, Notes: of the operation as a whole
    return QStringLiteral("geometry");
  }
  return QStringLiteral("geometry");
}

// Each input on the tab of the last input of `starts` at or before it.
void tabFrom(CommandDef& def, const QHash<QString, QString>& starts) {
  QString tab;
  for (InputDef& input : def.inputs) {
    if (const auto start = starts.constFind(input.id); start != starts.cend()) {
      tab = *start;
    }
    input.tab = tab;
  }
}

} // namespace

void tabOperationPanel(CommandDef& def) {
  def.tabs = {geometryTab(), toolTab(), heightsTab(), passesTab(), movesTab()};
  def.tabsRemember = QStringLiteral("cam_op");
  QString previous;
  for (InputDef& input : def.inputs) {
    // One beside the input before it is on its line, and so on its tab.
    input.tab = input.besidePrevious ? previous : tabOfInput(input.id);
    previous = input.tab;
  }
}

void tabSetupPanel(CommandDef& def) {
  def.tabs = {
      {QStringLiteral("part"), QCoreApplication::translate("CamPanelTabs", "Part"), QStringLiteral("panel-tab-geometry")},
      {QStringLiteral("stock"), QCoreApplication::translate("CamPanelTabs", "Stock"), QStringLiteral("panel-tab-stock")},
      {QStringLiteral("zero"), QCoreApplication::translate("CamPanelTabs", "Zero"), QStringLiteral("panel-tab-zero")},
      {QStringLiteral("machine"), QCoreApplication::translate("CamPanelTabs", "Machine"),
       QStringLiteral("panel-tab-machine")},
      {QStringLiteral("program"), QCoreApplication::translate("CamPanelTabs", "Program"),
       QStringLiteral("panel-tab-program")}};
  def.tabsRemember = QStringLiteral("cam_setup");
  tabFrom(def, {{QStringLiteral("bodies"), QStringLiteral("part")},
                {QStringLiteral("stock"), QStringLiteral("stock")},
                {QStringLiteral("origin"), QStringLiteral("zero")},
                {QStringLiteral("machine"), QStringLiteral("machine")},
                {QStringLiteral("program_number"), QStringLiteral("program")}});
}

void tabPatternPanel(CommandDef& def) {
  def.tabs = {{QStringLiteral("copies"), QCoreApplication::translate("CamPanelTabs", "Copies"),
               QStringLiteral("panel-tab-copies")},
              {QStringLiteral("order"), QCoreApplication::translate("CamPanelTabs", "Order"),
               QStringLiteral("panel-tab-program")}};
  def.tabsRemember = QStringLiteral("cam_pattern");
  tabFrom(def, {{QStringLiteral("placement"), QStringLiteral("copies")}, {QStringLiteral("order"), QStringLiteral("order")}});
}

void tabRouterEdgePanel(CommandDef& def) {
  def.tabs = {geometryTab(), toolTab(), heightsTab(), passesTab()};
  def.tabsRemember = QStringLiteral("cam_op");
  tabFrom(def, {{QStringLiteral("router_edge"), QStringLiteral("geometry")},
                {QStringLiteral("tool"), QStringLiteral("tool")},
                {QStringLiteral("step_down"), QStringLiteral("passes")},
                {QStringLiteral("clearance"), QStringLiteral("heights")},
                {QStringLiteral("spindle_rpm"), QStringLiteral("tool")}});
}

} // namespace mitcad::cam
