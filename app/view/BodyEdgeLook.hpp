// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Body edge color and Body edge width (mitcad#3839,
// GitHub mitcad/Mitcad#1235; app/COMMANDS.md "Body edge color and width"):
// the colour and the width of a body's plain edges in the modeling view,
// so that small fillets and chamfers and edges close together stand out.
//   - Body edge color: the Edge role's blue-grey by default (the look the
//     edges always had); any opaque colour.
//   - Body edge width: Thin (the default: one device pixel, as before),
//     Medium or Thick. Medium and Thick are in logical pixels: the view
//     multiplies them by its device pixel ratio, so that they look as wide
//     on a 200 % display as on a 100 % one. Every one is narrower than a
//     selected edge (view/SelectionLook.hpp).
// The view draws the shaded styles' edges (face boundaries, faces with
// colours of their own, the edges in sight of the hidden-edge styles) and
// the wireframe styles' edges with them; a body whose appearance has a
// colour keeps its darker colour in the wireframe styles, with the width.
// The edges behind faces, the selection and the hover keep their own looks.
// While a sketch is edited the bodies under it keep the default look
// (BodyDisplay::sketchBackdrop), so that the sketch's lines stand apart.
// Kept in the application's settings ("view/bodyEdgeColor": "#rrggbb",
// "view/bodyEdgeWidth": "thin", "medium" or "thick"); a change goes to every
// open window at once (BodyEdgeLookNotifier::changed,
// OcctViewer::setBodyEdgeLook).

#include <optional>

#include <QColor>
#include <QObject>
#include <QString>

class QSettings;

namespace mitcad {

enum class BodyEdgeWidth { Thin, Medium, Thick };

// The Edge role's colour, the default Body edge color.
QColor defaultBodyEdgeColor();

struct BodyEdgeLook {
  QColor color = defaultBodyEdgeColor();
  BodyEdgeWidth width = BodyEdgeWidth::Thin;

  bool operator==(const BodyEdgeLook& other) const {
    return color.rgb() == other.color.rgb() && width == other.width;
  }
  bool operator!=(const BodyEdgeLook& other) const { return !(*this == other); }
  // The default colour and width: the look the edges always had.
  bool isDefault() const { return *this == BodyEdgeLook(); }

  // The settings above; a colour that is not one, or an unknown width, is
  // the default.
  static BodyEdgeLook load(const QSettings& settings);
  void save(QSettings& settings) const;
  // "color #61646b, width thin", for the log.
  QString describe() const;
};

QString bodyEdgeWidthId(BodyEdgeWidth width);
std::optional<BodyEdgeWidth> bodyEdgeWidthFromId(const QString& id);

// The width OCCT draws a plain body edge with, in device pixels, on a
// display of `deviceRatio` device pixels per logical one: Thin one device
// pixel whatever the ratio (the width before mitcad#3839), Medium 1.5 and
// Thick 2 logical pixels.
double bodyEdgeDevicePixels(BodyEdgeWidth width, double deviceRatio);

// The application's choice (QSettings of the application), read each time.
BodyEdgeLook savedBodyEdgeLook();
// Saves the choice (opaque) and tells BodyEdgeLookNotifier; false when it
// was already so.
bool saveBodyEdgeLook(const BodyEdgeLook& look);

// Tells the windows that the choice changed (saveBodyEdgeLook), so that
// they draw their bodies' edges with it.
class BodyEdgeLookNotifier : public QObject {
  Q_OBJECT

public:
  static BodyEdgeLookNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
