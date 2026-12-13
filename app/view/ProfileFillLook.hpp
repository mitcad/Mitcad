// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Sketch › Profile fill (mitcad#4496, GitHub
// mitcad/Mitcad#1507; app/COMMANDS.md "Profile fill"): the colour and the
// opacity every sketch's closed regions are filled with in the view: the
// finished sketches shown in the design, the edited sketch in sketch mode
// and the regions on offer while an input takes profiles.
//   - Color: none of its own by default, which follows the `ProfileFill`
//     view role (defaultProfileFillColor); any opaque colour.
//   - Opacity: 0 to 60 % (kMaxProfileFillOpacity), 40 % by default (the
//     fill's 0.6 transparency of before); 0 % draws the outlines only.
// From them the view takes a region outside the active component paler in
// the same proportion as before (paleTransparency), the faint copies
// through the bodies half the region's opacity, and the hover over a
// region no more opaque than the fill (hoverTransparency).
// Kept in the application's settings ("sketch/profileFillColor":
// "#rrggbb", no key while it follows the role; "sketch/profileFillOpacity":
// a percentage); a change goes to every open window at once
// (ProfileFillLookNotifier::changed, OcctViewer::setProfileFillLook).

#include <optional>

#include <QColor>
#include <QObject>
#include <QString>

class QSettings;

namespace mitcad {

constexpr int kMinProfileFillOpacity = 0;
constexpr int kMaxProfileFillOpacity = 60;
constexpr int kDefaultProfileFillOpacity = 40;

// The fill without a colour of the user's own: the `ProfileFill` view role.
QColor defaultProfileFillColor();

struct ProfileFillLook {
  // The user's own colour, opaque; none follows the role.
  std::optional<QColor> color;
  // In percent, within kMinProfileFillOpacity..kMaxProfileFillOpacity.
  int opacity = kDefaultProfileFillOpacity;

  bool operator==(const ProfileFillLook& other) const {
    return opacity == other.opacity && color.has_value() == other.color.has_value() &&
           (!color || color->rgb() == other.color->rgb());
  }
  bool operator!=(const ProfileFillLook& other) const { return !(*this == other); }

  // The colour the regions are filled with: `color`, or the role's.
  QColor fill() const;
  // How see-through a region's fill is: 1 - opacity, 0.4 to 1.
  double transparency() const;
  // A region outside the active component: paler than the fill by the
  // same proportion as `defaultPale` (its transparency at the default
  // opacity) is paler than the default, so the default look stays as it
  // was and 0 % stays without fill.
  double paleTransparency(double defaultPale) const;
  // The hover's fill over a region: no more opaque than the region's own
  // fill, the larger of `hover` (the hover's usual transparency) and the
  // fill's.
  float hoverTransparency(float hover) const;

  // The settings above; a colour that is not one is none of its own, an
  // opacity that is no number the default's, one out of range clamped.
  static ProfileFillLook load(const QSettings& settings);
  // Saves them; without a colour of its own the colour's key is removed.
  void save(QSettings& settings) const;
  // "color #8cb3f2 (role), opacity 40 %" or "color #202020, opacity 10 %",
  // for the log.
  QString describe() const;
};

// The application's choice (QSettings of the application), read once and
// kept until saveProfileFillLook changes it.
ProfileFillLook savedProfileFillLook();
// Saves the choice and tells ProfileFillLookNotifier; false when it was
// already so.
bool saveProfileFillLook(const ProfileFillLook& look);

// Tells the windows that the choice changed (saveProfileFillLook).
class ProfileFillLookNotifier : public QObject {
  Q_OBJECT

public:
  static ProfileFillLookNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
