// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QHash>
#include <QRect>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad {

// The commands the user pinned to Recent Commands (R, mitcad#3803): the
// popup's Pinned grid above its Recent grid, in the order pinned or as
// dragged since, as many as the user pins. A preference of the user's, kept
// in the settings: "recentCommandPins", the command ids joined by commas;
// no key or an empty value is no pins. Carried by Export Settings with the
// other pins. Every change is saved at once. Plain Qt Core.
class RecentCommandPins {
public:
  // The command for an id read from the settings or pinned: the command's
  // own id, or the one an alias names; "" when there is no such command.
  using Resolve = std::function<QString(const QString& id)>;

  // The settings' key.
  static QString settingsKey();

  // The pins in the settings. An id that `resolve` does not know is
  // dropped with a log line ("Recent command pins: dropped solid.gone: no
  // such command"), an alias becomes its command's id and a repeated id is
  // kept once; the settings are then written again without them. Without a
  // `resolve` every id is kept.
  static RecentCommandPins load(const Resolve& resolve);

  // The pinned commands, in order.
  QStringList pins() const { return m_pins; }
  bool isPinned(const QString& id) const { return m_pins.contains(id); }

  // Each saves the pins and is false when nothing changed: pin() adds the
  // command at the end, unpin() removes it, move() puts it at `index` of
  // the pins (clamped to them).
  bool pin(const QString& id);
  bool unpin(const QString& id);
  bool move(const QString& id, int index);

private:
  void save() const;

  QStringList m_pins;
};

namespace search {

// The order of Recent Commands' Recent grid (mitcad#3803): the newest first
// (the default), or Most used: by the starts counted here, the newest first
// among equal counts. Kept in the settings ("recentCommandOrder": "newest"
// or "mostUsed"), carried by Export Settings with the preferences.
enum class RecentOrder { Newest, MostUsed };
QString recentCommandOrderKey();
RecentOrder recentCommandOrder();
void setRecentCommandOrder(RecentOrder order);

// The starts of each command that Recent Commands records
// (recordsRecentStart), counted from the version that brought the Most used
// order on: local settings "recentCommandCounts/<id>", never exported, apart
// from the command search's ranking, which does not read them.
QHash<QString, int> recentCommandCounts();
void countRecentStart(const QString& id, QSettings& settings);
// The same for the starts in a sketch, which Recent Commands opened in a
// sketch lists (recordsRecentSketchStart, mitcad#4127): local settings
// "recentSketchCommandCounts/<id>", never exported.
QHash<QString, int> recentSketchCommandCounts();
void countRecentSketchStart(const QString& id, QSettings& settings);

// All that a command's start puts in the settings: the command search's own
// list, and the model's list and count or, in sketch editing, the sketch's.
// Nothing for Command Search and Recent Commands themselves. The settings
// are written once for all of them (mitcad#7590): each write waits until the
// file is on the disk, on the thread of the click, and a QSettings of its
// own for each value made a slow disk hold every command's start up to
// three times.
void rememberStart(const QString& id, bool sketchEditing);

// The Recent grid: `used` (recentCommandList(), the newest first, at most
// 20) without the commands of `pinned`; in `order`. Most used sorts by
// `counts` (a command without one counts 0), the larger first, and keeps the
// order of `used` among equal counts, so the result is the same each time.
// The history itself keeps the pinned commands: unpinned, a command that is
// still among the last 20 is back in the grid.
QStringList recentGrid(const QStringList& used, const QStringList& pinned, const QHash<QString, int>& counts,
                       RecentOrder order);

// A grid's columns, and the rows it keeps room for: more rows scroll. Each
// grid keeps the room of kGridRowsShown rows, empty or not (mitcad#4104).
constexpr int kGridColumns = 5;
constexpr int kGridRowsShown = 2;
// The rows `count` icons fill, and those of them in view: none for no
// icons, one for up to five, two for more.
int gridRows(int count);
int gridRowsShown(int count);

// The popup's place: `wanted` moved into `area` (the screen's work area),
// no taller or wider than it.
QRect placeInArea(const QRect& wanted, const QRect& area);

// An icon's tooltip: the command's name and its place as the search's row
// says it, "Extrude (Solid › Create)"; for a command that cannot run now
// `why` on a line of its own (its mode hint, or why not).
QString iconToolTip(const QString& name, const QString& place, const QString& why = QString());

} // namespace search
} // namespace mitcad
