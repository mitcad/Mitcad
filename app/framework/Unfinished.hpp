// SPDX-License-Identifier: MIT
#pragma once

// The unfinished features this run hides (mitcad#7998, docs/experimental.md):
// those of the one list (core/appinfo/src/unfinished.rs) while the program was
// started without --experimental. main.cpp reads the list once, before the
// first window (UnfinishedStart.hpp); what shows something of a feature asks
// here. Until then, as in the unit tests, nothing is hidden.

#include <QString>
#include <QStringList>

namespace mitcad::unfinished {

// What the list says for this run.
struct Hidden {
  // Started with --experimental.
  bool experimental = false;
  // The features the option shows, by id; empty without it.
  QStringList shownByOption;
  // The hidden features, their commands' ids, tabs' layout names and study
  // kinds; empty with the option.
  QStringList features;
  QStringList commands;
  QStringList tabs;
  QStringList studyKinds;
};

inline Hidden& state() {
  static Hidden own;
  return own;
}

inline bool experimental() { return state().experimental; }
// A feature the option shows whatever its own rule says (Piping).
inline bool shownByOption(const QString& feature) { return state().shownByOption.contains(feature); }
inline const QStringList& hiddenCommands() { return state().commands; }
inline bool commandHidden(const QString& id) { return state().commands.contains(id); }
inline bool tabHidden(const QString& tab) { return state().tabs.contains(tab); }
inline bool studyKindHidden(const QString& kind) { return state().studyKinds.contains(kind); }

// `tabs` without the hidden ones.
inline QStringList withoutHiddenTabs(QStringList tabs) {
  for (const QString& tab : state().tabs) {
    tabs.removeAll(tab);
  }
  return tabs;
}

} // namespace mitcad::unfinished
