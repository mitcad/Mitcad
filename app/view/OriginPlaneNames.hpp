// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Origin planes › Names (mitcad#3284, GitHub
// mitcad/Mitcad#1088; app/COMMANDS.md "Names of the origin planes"): a name
// of the user's own for each of the three origin planes, XY, XZ and YZ,
// which the Browser's Origin rows (the root's and every component's), the
// picked item's text of a command's selection field and the view's pick list
// show instead of the built-in label. Only what a person sees changes: the
// planes keep their ids ("xy", "xz", "yz"), which the commands, the model and
// the saved designs use, so a sketch or feature on an origin plane reopens
// and rebuilds as before whatever the names are.
//   - An empty name (the default) is the built-in label.
//   - A name is trimmed and at most kOriginPlaneNameMaxLength characters.
// Kept in the application's settings ("view/originPlaneNames/xy", ".../xz",
// ".../yz"), so that they apply to every design, new or opened; a change goes
// to every open window at once (OriginPlaneNamesNotifier::changed, the
// Browser rebuilt by BrowserController).
//
// Plain Qt Core.

#include <QObject>
#include <QString>
#include <QStringList>

class QSettings;

namespace mitcad {

// The longest name kept; a longer one is cut.
constexpr int kOriginPlaneNameMaxLength = 64;

// The three origin planes' ids in the Browser's order: "xy", "xz", "yz".
const QStringList& originPlaneIds();

// Whether `uid` is one of them.
bool isOriginPlaneId(const QString& uid);

struct OriginPlaneNames {
  QString xy;
  QString xz;
  QString yz;

  bool operator==(const OriginPlaneNames& other) const {
    return xy == other.xy && xz == other.xz && yz == other.yz;
  }
  bool operator!=(const OriginPlaneNames& other) const { return !(*this == other); }

  // The name of the plane `uid` ("xy", "xz" or "yz"); empty for none or
  // another uid.
  QString of(const QString& uid) const;
  // Sets the name of the plane `uid` (cleaned as clean() does); another uid
  // changes nothing.
  void set(const QString& uid, const QString& name);
  // Whether any plane has a name.
  bool any() const { return !xy.isEmpty() || !xz.isEmpty() || !yz.isEmpty(); }

  // The settings above, each cleaned.
  static OriginPlaneNames load(const QSettings& settings);
  // An empty name is removed from the settings.
  void save(QSettings& settings) const;
  // "XY Top, XZ Front, YZ built-in", for the log.
  QString describe() const;

  // A name as kept: trimmed, line breaks and tabs as spaces, at most
  // kOriginPlaneNameMaxLength characters.
  static QString clean(const QString& name);
};

// The application's choice (QSettings of the application).
OriginPlaneNames savedOriginPlaneNames();
// Saves the choice and tells OriginPlaneNamesNotifier; false when it was
// already so.
bool saveOriginPlaneNames(const OriginPlaneNames& names);

// What a person sees for the origin plane `uid`: the user's name, or
// `builtIn` when it has none (or `uid` is no origin plane).
QString originPlaneLabel(const QString& uid, const QString& builtIn);

// Tells the windows that the names changed (saveOriginPlaneNames).
class OriginPlaneNamesNotifier : public QObject {
  Q_OBJECT

public:
  static OriginPlaneNamesNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
