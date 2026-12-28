// SPDX-License-Identifier: MIT
#pragma once

// What the user left open and folded in a design's Browser and timeline,
// kept on this computer (mitcad#6572, GitHub mitcad/Mitcad#1918;
// app/COMMANDS.md "The Browser's and the timeline's folds kept"): given
// back when the design is opened again. Only the view: nothing is written
// into the design's file, so a shared design imposes nobody's folds.
//
// Kept in this computer's settings, never in Export Settings (they name its
// files):
//   designFolds/<key>   a design's folds as JSON text, by designSettingsKey
//                       (framework/DesignTags.hpp)
//   designFolds/order   those keys, the design kept last at the end; the
//                       oldest beyond kKeptDesigns are forgotten
//
// And whether the Browser's card and the History list's card are collapsed
// to their headers, one state for every design (the Floating layout):
//   browser/cardCollapsed, timeline/listCardCollapsed

#include <QHash>
#include <QSet>
#include <QString>

class QSettings;

namespace mitcad {

// Whether folds and the cards' states are read and kept: on unless
// MITCAD_REMEMBER_DESIGN_FOLDS is 0, which the UI test libraries set (as
// MITCAD_REMEMBER_PANEL_VALUES), so that each start of a test opens its
// design as if for the first time.
bool designFoldsRemembered();

struct DesignFolds {
  // How many designs' folds are kept.
  static constexpr int kKeptDesigns = 200;

  QHash<QString, bool> rows;   // the Browser's rows by key: open or folded
  QHash<QString, bool> groups; // timeline groups by groupKey: folded or open
  // The timeline's trees of mounts (mitcad#7328), folded at first: the
  // operations open, by their first mount's component, and in the History
  // list the mounts open under them, by theirs.
  QSet<QString> openMountSets;
  QSet<QString> openMounts;

  bool isEmpty() const {
    return rows.isEmpty() && groups.isEmpty() && openMountSets.isEmpty() && openMounts.isEmpty();
  }
  bool operator==(const DesignFolds& other) const {
    return rows == other.rows && groups == other.groups && openMountSets == other.openMountSets &&
           openMounts == other.openMounts;
  }

  // A timeline group's key: its name and its first feature.
  static QString groupKey(const QString& name, const QString& firstFeature);
  static QString groupName(const QString& key);

  // The setting's text (its lists sorted), and the folds read from it;
  // what does not read is passed over.
  QString toText() const;
  static DesignFolds fromText(const QString& text);

  // A saved design's folds by its file's path: none for an empty path or a
  // design without any. Saving none forgets the design's.
  static DesignFolds load(const QSettings& settings, const QString& path);
  void save(QSettings& settings, const QString& path) const;
};

inline constexpr const char* kBrowserCardCollapsedKey = "browser/cardCollapsed";
inline constexpr const char* kTimelineListCardCollapsedKey = "timeline/listCardCollapsed";

} // namespace mitcad
