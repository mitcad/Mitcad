// SPDX-License-Identifier: MIT
#pragma once

// Preferences › Display › Selection color and Selected line width
// (mitcad#1803, GitHub mitcad/Mitcad#309; app/COMMANDS.md "Selection color
// and line width"): the colour the 3D view and sketch mode draw the
// selection in, and how wide the selection's and the hover's lines are
// (edges, curves, wires, face boundaries).
//   - Selection color: the selection role's blue (ColorRole::Select) by
//     default; any opaque colour.
//   - Selected line width: Thin (about the widths before mitcad#1803),
//     Normal (the default), Thick. The widths are in logical pixels: the
//     view multiplies them by its device pixel ratio, so that a highlight
//     looks as wide on a 200 % display as on a 100 % one.
// Kept in the application's settings ("view/selectionColor": "#rrggbb",
// "view/selectedLineWidth": "thin", "normal" or "thick"; Selected face
// color, mitcad#4295, "view/selectedFaceColor": "#rrggbb", no key while it
// follows Selection color); a change goes to
// every open window at once (SelectionLookNotifier::changed,
// MainWindow::applySelectionLook). Hover color (below, mitcad#3270) is
// kept beside them and goes to the windows the same way.

#include <optional>

#include <QColor>
#include <QObject>
#include <QString>

class QSettings;

namespace mitcad {

enum class SelectedLineWidth { Thin, Normal, Thick };

// The width of a plain body edge in the view (device pixels, as OCCT draws
// it): what a selected edge is wider than.
constexpr double kPlainEdgeWidth = 1.0;

// The selection role's blue, the default Selection color.
QColor defaultSelectionColor();

struct SelectionLook {
  QColor color = defaultSelectionColor();
  SelectedLineWidth width = SelectedLineWidth::Normal;
  // Preferences › Display › Selected face color (mitcad#4295, GitHub
  // mitcad/Mitcad#1452): the fill of the selected faces, features' faces,
  // profiles, planes, bodies and components outside a command, so that a
  // bright Selection color for edges does not wash out a selected face or
  // body. Empty (no "view/selectedFaceColor" key, the default) follows
  // Selection color. Their boundary lines, edges, curves and points keep
  // Selection color.
  std::optional<QColor> faceColor;

  bool operator==(const SelectionLook& other) const {
    return color.rgb() == other.color.rgb() && width == other.width &&
           faceColor.has_value() == other.faceColor.has_value() &&
           (!faceColor || faceColor->rgb() == other.faceColor->rgb());
  }
  bool operator!=(const SelectionLook& other) const { return !(*this == other); }

  // The colour selected faces and bodies are filled with: faceColor, or
  // Selection color when there is none.
  QColor faceFill() const { return faceColor ? *faceColor : color; }

  // The settings above; a colour that is not one, or an unknown width,
  // is the default (for the face colour: none, Selection color's).
  static SelectionLook load(const QSettings& settings);
  // Saves them; without a face colour its key is removed.
  void save(QSettings& settings) const;
  // "color #1f7aff, line width normal", for the log.
  QString describe() const;
  // "faces #806000", or "faces = selection" without a colour of their own.
  QString describeFaces() const;
};

QString selectedLineWidthId(SelectedLineWidth width);
std::optional<SelectedLineWidth> selectedLineWidthFromId(const QString& id);

// The widths of the selection's and the hover's lines in logical pixels:
// edges, curves and wires, and the boundaries of selected faces.
//   Thin 3 and 2, Normal 4 and 3, Thick 6 and 4.
double selectedEdgeWidth(SelectedLineWidth width);
double selectedBoundaryWidth(SelectedLineWidth width);

// The application's choice (QSettings of the application), read once and
// kept until saveSelectionLook changes it.
SelectionLook savedSelectionLook();
// Saves the choice and tells SelectionLookNotifier; false when it was
// already so.
bool saveSelectionLook(const SelectionLook& look);
// The colour the selection is drawn in: savedSelectionLook().color.
QColor selectionColor();
// The colour selected faces and bodies are filled with outside a command
// (mitcad#4295): savedSelectionLook().faceFill().
QColor selectedFaceColor();

// Preferences › Display › Hover color (mitcad#3270, GitHub
// mitcad/Mitcad#1100): the colour of what the pointer is over outside a
// command, in the 3D view (faces, edges, vertices, bodies, the Browser's
// and the Timeline's hover, a tangent chain) and in sketch mode (curves,
// points, constraint symbols and dimensions, in the view and the
// overlay). The hover role's magenta (ColorRole::Hover) by default, apart
// from the selection's and the sketch curves' blue; any opaque colour.
// Kept in "view/hoverColor" ("#rrggbb"), apart from the selection's
// settings: the one does not change the other. A command's inputs keep
// their own hover colours.
QColor defaultHoverColor();
// The setting above; a colour that is not one is the default.
QColor loadHoverColor(const QSettings& settings);
void storeHoverColor(QSettings& settings, const QColor& color);
// The application's choice, read once and kept until saveHoverColor
// changes it.
QColor savedHoverColor();
// Saves the choice (opaque) and tells SelectionLookNotifier, as
// saveSelectionLook does; false when it was already so.
bool saveHoverColor(const QColor& color);
// The colour the hover is drawn in: savedHoverColor().
QColor hoverColor();

// Tells the windows that the choice changed (saveSelectionLook,
// saveHoverColor).
class SelectionLookNotifier : public QObject {
  Q_OBJECT

public:
  static SelectionLookNotifier& instance();

signals:
  void changed();
};

} // namespace mitcad
