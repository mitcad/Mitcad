// SPDX-License-Identifier: MIT
#include "framework/StartupPreferences.hpp"

#include <QStringList>

namespace mitcad {

namespace {

StartupPreferences& inEffectState() {
  static StartupPreferences state;
  return state;
}

} // namespace

std::vector<StartupPreference> differingStartupPreferences(const StartupPreferences& a, const StartupPreferences& b) {
  std::vector<StartupPreference> differing;
  if (a.language != b.language) {
    differing.push_back(StartupPreference::Language);
  }
  if (a.interfaceSize != b.interfaceSize) {
    differing.push_back(StartupPreference::InterfaceSize);
  }
  if (a.textSize != b.textSize) {
    differing.push_back(StartupPreference::TextSize);
  }
  if (a.iconSize != b.iconSize) {
    differing.push_back(StartupPreference::IconSize);
  }
  if (a.panelIconSize != b.panelIconSize) {
    differing.push_back(StartupPreference::PanelIconSize);
  }
  if (a.fontFamily != b.fontFamily) {
    differing.push_back(StartupPreference::Font);
  }
  if (!a.layout.isEmpty() && !b.layout.isEmpty() && a.layout != b.layout) {
    differing.push_back(StartupPreference::Layout);
  }
  return differing;
}

bool startupRestartWanted(const StartupPreferences& inEffect, const StartupPreferences& before,
                          const StartupPreferences& after) {
  const std::vector<StartupPreference> changed = differingStartupPreferences(before, after);
  if (changed.empty()) {
    return false;
  }
  const std::vector<StartupPreference> pending = differingStartupPreferences(inEffect, after);
  for (const StartupPreference preference : changed) {
    for (const StartupPreference waiting : pending) {
      if (preference == waiting) {
        return true;
      }
    }
  }
  return false;
}

QString startupPreferenceId(StartupPreference preference) {
  switch (preference) {
  case StartupPreference::Language:
    return QStringLiteral("language");
  case StartupPreference::InterfaceSize:
    return QStringLiteral("interface size");
  case StartupPreference::TextSize:
    return QStringLiteral("text size");
  case StartupPreference::IconSize:
    return QStringLiteral("icon size");
  case StartupPreference::PanelIconSize:
    return QStringLiteral("command panel icon size");
  case StartupPreference::Font:
    return QStringLiteral("font");
  case StartupPreference::Layout:
    return QStringLiteral("layout");
  }
  return QString();
}

QString startupPreferenceIds(const std::vector<StartupPreference>& preferences) {
  if (preferences.empty()) {
    return QStringLiteral("none");
  }
  QStringList ids;
  for (const StartupPreference preference : preferences) {
    ids << startupPreferenceId(preference);
  }
  return ids.join(QStringLiteral(", "));
}

void rememberStartupPreferences(const StartupPreferences& atStart) { inEffectState() = atStart; }

StartupPreferences startupPreferencesInEffect() { return inEffectState(); }

} // namespace mitcad
