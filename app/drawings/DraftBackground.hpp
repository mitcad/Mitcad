// SPDX-License-Identifier: MIT
#pragma once

// The backgrounds of 2D drafting (mitcad#5227, app/COMMANDS.md "2D drafting:
// the backgrounds"): Preferences › Display's Model space background, Sheet
// paper and Around the sheet, kept in the user's settings
// ("drafting/background/model", "drafting/background/paper" and
// "drafting/background/workspace", each a color #rrggbb; none for the
// default) and carried by Export Settings as the other preferences are.
// The Model tab's drawing area and the workspace round a sheet follow the
// theme by default (DrawingSheetView::backgroundColor), the paper is white.
//
// What is drawn on a background follows the color drawn, not the theme: the
// ink of index color 7 and of the entities without a color of their own is
// black on a light background and white on a dark one, and the marks drawn
// over it (the selection, the hover, the grips, the snap marker, the
// constraints' marks, the grid, the UCS icon, the pointer's coordinates)
// take the light or the dark variant of their theme roles. The other index
// colors are drawn as they are. On the screen only: a plot (PDF, SVG, a
// printer) is written by the model on white paper with index 7 black,
// whatever is chosen here.

#include <optional>

#include <QColor>
#include <QObject>
#include <QPalette>
#include <QSettings>
#include <QString>

namespace mitcad::drawings {

struct DraftBackgrounds {
  // The Model tab's drawing area; none: the theme's (Follow the theme).
  std::optional<QColor> model;
  // A sheet's paper; none: white.
  std::optional<QColor> paper;
  // The workspace round a sheet; none: the theme's (Follow the theme).
  std::optional<QColor> workspace;

  bool operator==(const DraftBackgrounds& other) const;
  bool operator!=(const DraftBackgrounds& other) const { return !(*this == other); }

  // For the log: "model #202020, paper white, workspace theme".
  QString describe() const;

  // The settings above; a color that is not one is the default.
  static DraftBackgrounds load(const QSettings& settings);
  void save(QSettings& settings) const;
};

// The application's choice (QSettings of the application).
DraftBackgrounds savedDraftBackgrounds();
// Saves it and tells DraftBackgroundsNotifier; false when it was already so.
bool saveDraftBackgrounds(const DraftBackgrounds& backgrounds);

// Tells every open drawing that the backgrounds changed
// (saveDraftBackgrounds), so that its drawing areas are painted again at
// once, without asking the model again.
class DraftBackgroundsNotifier : public QObject {
  Q_OBJECT

public:
  static DraftBackgroundsNotifier& instance();

signals:
  void changed();
};

// The theme's background of the drafting areas on `palette`: the sheet's
// surroundings, light or dark with the theme.
QColor draftThemeBackground(const QPalette& palette);
// The colors drawn: the model space's and the workspace's chosen one or the
// theme's, the paper's chosen one or white.
QColor draftModelBackground(const DraftBackgrounds& backgrounds, const QPalette& palette);
QColor draftWorkspaceBackground(const DraftBackgrounds& backgrounds, const QPalette& palette);
QColor draftPaperColor(const DraftBackgrounds& backgrounds);

// Whether a background is a dark one, judged from the color itself (its
// lightness under the middle, as isDarkPalette judges a palette's window).
bool draftBackgroundIsDark(const QColor& background);
// The ink of index color 7 and of the entities without a color of their
// own on `background`: white on a dark one, black on a light one.
QColor draftInk(const QColor& background);

// The marks drawn over a drafting area on `background`: the light or the
// dark variant of their theme roles.
struct DraftMarkColors {
  // The selection, its grips and a window's band (Select).
  QColor select;
  // The grip under the pointer (Hover).
  QColor hover;
  // The snap marker and its tracking lines (Handle).
  QColor snap;
  // The grid's points (faint), the UCS icon and the pointer's coordinates
  // (Text).
  QColor text;
};
DraftMarkColors draftMarkColors(const QColor& background);

} // namespace mitcad::drawings
