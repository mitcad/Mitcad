// SPDX-License-Identifier: MIT
#pragma once

// Two colours of the user's own for what the view draws in the datums'
// orange (mitcad#4680, GitHub mitcad/Mitcad#1616; app/COMMANDS.md "Plane
// color and Construction curve color"):
//   - Preferences › Display › Plane color: the fill of the origin's and the
//     construction planes (a component's origin planes and Create Sketch's
//     origin planes over the bodies included). Their outline is drawn from
//     it (planeOutlineColor), so that the plane's edge stays visible on a
//     light and on a dark background. Construction axes and points keep the
//     DatumAxis role's colour.
//   - Preferences › Sketch › Construction curve color: free construction
//     curves (Construction (X)) in 2D and 3D sketches, in the edited sketch
//     and in sketches shown outside sketch mode, with their dashes; the
//     construction preview while drawing, the dimmed guide lines, the 3D
//     sketch tool's preview and the cursor's construction badge follow it.
//     Fully constrained construction curves keep the constrained colour or
//     the custom constrained style; projected curves keep theirs.
// Without a colour of the user's own (no key, or a colour equal to the
// default) everything is drawn exactly as before: the DatumPlane fill with
// the DatumAxis outline, the SketchConstruction orange.
// Kept in the application's settings ("view/planeColor" and
// "sketch/constructionColor": "#rrggbb", opaque); a change goes to every
// open window at once (PlaneAndConstructionColorsNotifier::changed,
// OcctViewer::setPlaneColor and setConstructionCurveColor).

#include <optional>

#include <QColor>
#include <QObject>
#include <QString>

class QSettings;

namespace mitcad {

// The DatumPlane role's colour: planes without a colour of the user's own.
QColor defaultPlaneColor();
// The setting above; nothing for no key, a value that is not a colour or
// the default colour.
std::optional<QColor> loadPlaneColor(const QSettings& settings);
// Stores `color` opaque; nothing, or the default colour, takes the key away.
void storePlaneColor(QSettings& settings, const std::optional<QColor>& color);
// The application's choice, read once and kept until savePlaneColor
// changes it.
std::optional<QColor> savedPlaneColor();
// Saves the choice and tells PlaneAndConstructionColorsNotifier; false when
// it was already so.
bool savePlaneColor(const std::optional<QColor>& color);
// The colour the Preferences button shows: the choice or the default.
QColor shownPlaneColor();
// The outline of a plane filled with `fill` (a colour of the user's own):
// its hue and saturation at a middle lightness (0.45 to 0.58, 0.2 under the
// fill's where that is inside), so that it reads on a light and on a dark
// background alike and stands apart from the paler fill.
QColor planeOutlineColor(const QColor& fill);

// The SketchConstruction role's colour: construction curves without a
// colour of the user's own.
QColor defaultConstructionCurveColor();
std::optional<QColor> loadConstructionCurveColor(const QSettings& settings);
void storeConstructionCurveColor(QSettings& settings, const std::optional<QColor>& color);
std::optional<QColor> savedConstructionCurveColor();
bool saveConstructionCurveColor(const std::optional<QColor>& color);
// The colour free construction curves are drawn in: the choice or the
// default (the overlay's previews and guides, the cursor badge).
QColor constructionCurveColor();

// "#rrggbb", or "default" for none, for the log.
QString describeChosenColor(const std::optional<QColor>& color);

// Tells the windows that a choice changed (savePlaneColor,
// saveConstructionCurveColor).
class PlaneAndConstructionColorsNotifier : public QObject {
  Q_OBJECT

public:
  static PlaneAndConstructionColorsNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
