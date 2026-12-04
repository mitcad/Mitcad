// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Sketch › Custom style for fully constrained curves
// (mitcad#3201, GitHub mitcad/Mitcad#746; app/COMMANDS.md "Fully
// constrained curves' style"): whether fully constrained sketch curves are
// drawn as the view chooses (automatic: their colour by the background,
// 2 logical pixels wide, with an outline over a body's face where the tone
// calls for one) or with a colour and a line width of the user's own and
// no outline.
//   - Custom style: off by default (automatic).
//   - Color: a green by default (defaultConstrainedCurveColor); any opaque
//     colour.
//   - Line width: Thin (2 logical pixels, as the other curves), Normal (3,
//     the default), Thick (4). The view multiplies them by its device pixel
//     ratio, as the selection's widths.
// The colour and the width are kept while the custom style is off, for the
// next time it is chosen. Kept in the application's settings
// ("sketch/constrainedCustomStyle": true or false,
// "sketch/constrainedColor": "#rrggbb", "sketch/constrainedLineWidth":
// "thin", "normal" or "thick"); a change goes to every open window at once
// (ConstrainedCurveLookNotifier::changed, OcctViewer::setConstrainedCurveLook).

#include <optional>

#include <QColor>
#include <QObject>
#include <QString>

class QSettings;

namespace mitcad {

enum class ConstrainedLineWidth { Thin, Normal, Thick };

// The default custom colour: a green apart from the free curves' blue and
// the selection's, readable on the light and the dark background.
QColor defaultConstrainedCurveColor();

struct ConstrainedCurveLook {
  bool custom = false;
  QColor color = defaultConstrainedCurveColor();
  ConstrainedLineWidth width = ConstrainedLineWidth::Normal;

  bool operator==(const ConstrainedCurveLook& other) const {
    return custom == other.custom && color.rgb() == other.color.rgb() && width == other.width;
  }
  bool operator!=(const ConstrainedCurveLook& other) const { return !(*this == other); }

  // The settings above; a colour that is not one, or an unknown width, is
  // the default.
  static ConstrainedCurveLook load(const QSettings& settings);
  void save(QSettings& settings) const;
  // "automatic (color #209a48, line width normal kept)" or "custom, color
  // #209a48, line width normal", for the log.
  QString describe() const;
};

QString constrainedLineWidthId(ConstrainedLineWidth width);
std::optional<ConstrainedLineWidth> constrainedLineWidthFromId(const QString& id);

// The custom line width in logical pixels: Thin 2, Normal 3, Thick 4.
double constrainedCurveWidth(ConstrainedLineWidth width);

// The application's choice (QSettings of the application), read once and
// kept until saveConstrainedCurveLook changes it.
ConstrainedCurveLook savedConstrainedCurveLook();
// Saves the choice and tells ConstrainedCurveLookNotifier; false when it
// was already so.
bool saveConstrainedCurveLook(const ConstrainedCurveLook& look);

// Tells the windows that the choice changed (saveConstrainedCurveLook).
class ConstrainedCurveLookNotifier : public QObject {
  Q_OBJECT

public:
  static ConstrainedCurveLookNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
