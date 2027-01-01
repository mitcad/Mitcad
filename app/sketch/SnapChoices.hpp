// SPDX-License-Identifier: MIT
#pragma once

// What the Object snap menu sets at a sketch's point prompts (mitcad#8194,
// app/command-notes/sketch-object-snap-menu.md), for the 2D and the 3D
// sketch: which object snaps run, by their names in the menu
// (drawings/DraftSnapMenu.hpp: "endpoint"), and the action for the next point
// only. Nothing of it is saved: it ends with the edit of the sketch. Plain Qt
// Core, for the unit tests.

#include <optional>

#include <QHash>
#include <QLatin1String>
#include <QSet>
#include <QString>
#include <QStringList>

namespace mitcad::sketch {

// The menu's object snaps, in its order.
inline const QStringList& objectSnapKinds() {
  static const QStringList kinds{
      QStringLiteral("endpoint"),  QStringLiteral("midpoint"),      QStringLiteral("intersection"),
      QStringLiteral("apparent_intersection"),                      QStringLiteral("extension"),
      QStringLiteral("center"),    QStringLiteral("quadrant"),      QStringLiteral("tangent"),
      QStringLiteral("perpendicular"),                              QStringLiteral("parallel"),
      QStringLiteral("node"),      QStringLiteral("insertion"),     QStringLiteral("nearest"),
      QStringLiteral("origin")};
  return kinds;
}

// The snaps checked and unchecked in the menu during one edit of a sketch; a
// kind never touched runs as the sketch has it.
class SnapChoices {
public:
  bool runs(const QString& kind, bool usually = true) const { return m_changes.value(kind, usually); }
  void set(const QString& kind, bool on) { m_changes.insert(kind, on); }
  // The kind as the sketch has it again (its switch in the palette used).
  void forget(const QString& kind) { m_changes.remove(kind); }
  void clear() { m_changes.clear(); }
  // The kinds that do not run, as the snappers leave them out; every kind
  // for a point placed without one (`none`).
  QSet<QString> off(bool none) const {
    QSet<QString> kinds;
    for (const QString& kind : objectSnapKinds()) {
      if (none || !runs(kind)) {
        kinds.insert(kind);
      }
    }
    return kinds;
  }

private:
  QHash<QString, bool> m_changes;
};

// The menu's action for the next point only: None (no object snap),
// Temporary Track Point (level and plumb with a point picked first), From (at
// an offset from a base point picked first), Mid Between 2 Points.
enum class SnapOnce { Off, None, Track, From, Middle };

// The action of a menu entry ("non", "tt", "from", "m2p"); Off for another.
inline SnapOnce snapOnceOf(const QString& key) {
  return key == QLatin1String("non")    ? SnapOnce::None
         : key == QLatin1String("tt")   ? SnapOnce::Track
         : key == QLatin1String("from") ? SnapOnce::From
         : key == QLatin1String("m2p")  ? SnapOnce::Middle
                                        : SnapOnce::Off;
}

// For the log.
inline const char* snapOnceName(SnapOnce action) {
  switch (action) {
  case SnapOnce::None:
    return "None";
  case SnapOnce::Track:
    return "Temporary Track Point";
  case SnapOnce::From:
    return "From";
  case SnapOnce::Middle:
    return "Mid Between 2 Points";
  case SnapOnce::Off:
    break;
  }
  return "off";
}

// What the menu shows at a point prompt.
struct SnapPrompt {
  QStringList running;             // the kinds checked
  QHash<QString, QString> without; // the kinds this prompt has none of, each with why
  QString onceWhy;                 // why it takes no action for the next point; empty: it does
};

} // namespace mitcad::sketch
