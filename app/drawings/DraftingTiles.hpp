// SPDX-License-Identifier: MIT
#pragma once

// The drafting view's tiles (mitcad#4737, app/COMMANDS.md "2D drafting: the
// Model tab and the drafting view"): what the model's `drafting_view` query
// gives of a window of a drawing's space at a pixel size, kept by chunk
// token and painted with QPainter. A view asks again with the tokens it
// holds (`known`), so that an edit brings back only the tiles of the chunks
// it changed; the tiles are kept for one window and pixel size (the key)
// and one style (the drawing's header and tables), and dropped when either
// changes.
//
// QPainter, not GL: a view paints its tiles into an image once per change
// of what it shows (a pan or a zoom moves that image until it is painted
// again), and the query leaves out what a pixel does not show, so that a
// frame paints at most what the window holds at the screen's resolution.

#include <functional>
#include <optional>

#include <QColor>
#include <QFont>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPainterPath>
#include <QPointF>
#include <QPolygonF>
#include <QRectF>
#include <QSizeF>
#include <QString>
#include <QStringList>
#include <QVector>

class QPainter;
class QTransform;

namespace mitcad::drawings {

// A text as the tiles give it: its baseline's start, its height, its turn
// (radians counter-clockwise) and its width, in the space's coordinates.
// Its style's font, slant and mirroring and its own bold and italic
// (mitcad#4744): the font as the style names it (a file or a family, empty
// for the sheets' font), the slant from upright in radians, mirror 2 along
// its baseline and 4 across it (bits, about `at`).
struct DraftingText {
  QPointF at;
  double height = 0.0;
  double rotation = 0.0;
  double width = 0.0;
  QString text;
  QString font;
  double oblique = 0.0;
  int mirror = 0;
  bool bold = false;
  bool italic = false;
  // The clip boundaries of the clipped references it is drawn through
  // (mitcad#5215), in the space's coordinates, even-odd: it is painted
  // only within each (an inverted one's area round its boundary).
  QVector<QPainterPath> clips;
};

// The font a text run of a style's font is painted in (mitcad#4744): the
// application's resolver (DraftFonts.cpp: the font files of Preferences'
// folders, the installed families); the default font where none is set or
// it knows the name not. Asked once per name until it is set again.
using DraftingFontResolver = std::function<std::optional<QFont>(const QString& font)>;
void setDraftingFontResolver(DraftingFontResolver resolver);
// A text in a shape font (.shx, mitcad#4903) never comes as a run: the
// model draws its strokes as the pen's lines.

// A hatch's gradient (mitcad#4746): its area (even-odd), how its colors
// run (`linear`, `cylinder`, `spherical`, `hemispherical`, `curved`, each
// also `inv…`), their direction (radians in the space), how far the
// middle is shifted (0 to 1) and the colors from first to last (none: the
// pen's colour).
struct DraftingGradient {
  QPainterPath area;
  QString kind;
  double angle = 0.0;
  double shift = 0.0;
  QVector<std::optional<QColor>> colors;
};

// A raster image (mitcad#5219, DraftImages.hpp), in the space's coordinates.
struct DraftingImage {
  // Its path as the drawing names it, and where the model last found it
  // (absolute; empty when not known).
  QString file;
  QString found;
  // Its definition's handle, the same for every image of the file.
  QString definition;
  // The outer corner of its lower left pixel; its whole width along its
  // rows and its whole height up its columns.
  QPointF at;
  QPointF u;
  QPointF v;
  // Its size in pixels as the drawing has it.
  QSizeF pixels;
  // Its clip boundary (closed); empty when it is not clipped.
  QPolygonF clip;
  // The boundary keeps what is outside it.
  bool inverted = false;
  // 0 to 100: 50, 50 and 0 show the file as it is.
  int brightness = 50;
  int contrast = 50;
  int fade = 0;
  // Its transparent pixels left transparent; else laid over white.
  bool transparent = false;
  // An image of a PDF underlay's page (mitcad#5319): the area (even-odd)
  // the page clips it to, painted within it as well as within `clip`;
  // empty when the page does not clip it.
  QPainterPath pageClip;
};

// An image of a tile's JSON (`images` of a pen group).
DraftingImage parseDraftingImage(const QJsonObject& image);

// What paints a tile's images under its lines (the app's: DraftImages.cpp,
// a pyramid of each file's resolutions); none paints nothing, the model's
// frame of each image still drawn.
using DraftingImagePainter =
    std::function<void(QPainter& painter, const QTransform& toDevice, const DraftingImage& image)>;
void setDraftingImagePainter(DraftingImagePainter painter);

// What a tile draws with one pen, in the space's coordinates.
struct DraftingPen {
  // None: the view's ink (black on paper, white on a dark background).
  std::optional<QColor> color;
  // The line weight in millimetres; 0 for the thinnest line.
  double weight = 0.0;
  int alpha = 255;
  QPainterPath lines;
  QPainterPath fills;
  // The areas polylines' widths cover (mitcad#6196), their rings all one
  // way round and overlapping: filled by the winding rule.
  QPainterPath bands;
  QPainterPath wipeouts;
  QVector<DraftingGradient> gradients;
  QVector<QPointF> dots;
  QVector<DraftingText> texts;
  // Raster images, painted first (mitcad#5219).
  QVector<DraftingImage> images;
  int lineCount = 0;
};

// One chunk's tile.
struct DraftingTile {
  QString token;
  int entities = 0;
  QVector<DraftingPen> pens;
};

// A tile from the query's JSON.
DraftingTile parseDraftingTile(const QJsonObject& tile);
// Paints one text run as the tiles paint it, in `color` (a drafting
// command's preview, mitcad#5542); not when it lies wholly outside
// `visible` (unless that is empty).
void paintDraftingText(QPainter& painter, const QTransform& toDevice, const DraftingText& text, const QColor& color,
                       const QRectF& visible = QRectF());

// The user coordinate system a view shows (mitcad#4902, the answer's
// `ucs`): its origin and its x axis's angle (radians counter-clockwise) in
// the space's coordinates, its name, and how the UCS icon is shown.
struct DraftingUcs {
  QPointF origin;
  double angle = 0.0;
  QString name;
  bool world = true;
  bool iconShown = true;
  bool iconAtOrigin = true;

  // A point of the space in the UCS's own coordinates.
  QPointF fromWorld(const QPointF& point) const;
  bool operator==(const DraftingUcs& other) const {
    return origin == other.origin && angle == other.angle && name == other.name && world == other.world &&
           iconShown == other.iconShown && iconAtOrigin == other.iconAtOrigin;
  }
  bool operator!=(const DraftingUcs& other) const { return !(*this == other); }
};

// The UCS of the query's `ucs`; the world's when there is none.
DraftingUcs parseDraftingUcs(const QJsonObject& ucs);

// Where the UCS icon is drawn, in the painter's pixels: the corner where
// its axes meet and the ends of its x and y axes.
struct DraftingUcsIcon {
  QPointF corner;
  QPointF xEnd;
  QPointF yEnd;
  // At the UCS's origin (else in the area's lower left corner).
  bool atOrigin = false;
  bool world = true;
};

// The icon of `ucs` in `area` (the view's pixels), `toDevice` mapping the
// space's coordinates to them: at the origin when the UCS shows it there
// and the whole icon fits in the area, else in its lower left corner; none
// when the icon is off.
std::optional<DraftingUcsIcon> draftingUcsIcon(const DraftingUcs& ucs, const QTransform& toDevice,
                                               const QRectF& area);

// Paints the icon: its two axes with X and Y at their ends, a square
// where they meet in the world's coordinates and a cross at the origin.
void paintDraftingUcsIcon(QPainter& painter, const DraftingUcsIcon& icon, const QColor& color);

// What the log says of the icon, for the UI tests.
QString draftingUcsIconText(const DraftingUcs& ucs, const std::optional<DraftingUcsIcon>& icon);

// The grid's points in `window` (the space's coordinates): the multiples
// of `step` along the UCS's own axes from its origin, as snapping to the
// grid finds them (mitcad#5015); none for a step that is not a length or
// when more than `most` would be drawn.
QVector<QPointF> draftingGridPoints(const DraftingUcs& ucs, double step, const QRectF& window, int most);

// What the log says of the grid drawn, for the UI tests.
QString draftingGridText(const DraftingUcs& ucs, double step);

// What a view asks the query for: its space, window and pixel size.
struct DraftingViewKey {
  // `model`, `sheet <n>` or `view <sheet> <id>`.
  QString space;
  QRectF window;
  double pixel = 0.0;

  bool operator==(const DraftingViewKey& other) const {
    return space == other.space && window == other.window && pixel == other.pixel;
  }
  bool operator!=(const DraftingViewKey& other) const { return !(*this == other); }
};

class DraftingTiles {
public:
  // The tokens held for `key`, for the query's `known`; none when the
  // tiles held are another key's.
  QJsonArray known(const DraftingViewKey& key) const;
  // Whether the tiles held are `key`'s.
  bool holds(const DraftingViewKey& key) const { return m_hasKey && m_key == key; }
  // Takes the query's answer for `key`: its new tiles kept, those of
  // chunks it no longer shows dropped, the draw order its `chunks`. False
  // when a tile it names is not held (the style changed since the tokens
  // were sent): the asker then asks again without `known`. `fresh` gets
  // how many tiles came.
  bool take(const DraftingViewKey& key, const QJsonObject& answer, int* fresh = nullptr);
  // Paints the tiles in draw order. `toDevice` maps the space's
  // coordinates to the painter's; `pixelsPerMillimetre` sizes the line
  // weights; `ink` is the colour of entities without one of their own,
  // `background` the wipeouts'. `visible`, in the painter's coordinates,
  // is what the painter shows: a text run wholly outside it is not
  // painted (its font not asked, mitcad#5321); an empty one paints every
  // run.
  void paint(QPainter& painter, const QTransform& toDevice, double pixelsPerMillimetre, const QColor& ink,
             const QColor& background, const QRectF& visible = QRectF()) const;
  void clear();

  int tileCount() const { return static_cast<int>(m_order.size()); }
  int entityCount() const;
  int lineCount() const;
  // The space's extents and units of the last answer.
  std::optional<QRectF> extents() const { return m_extents; }
  QJsonObject units() const { return m_units; }
  // A model space viewport's place on the sheet (the answer's `viewport`).
  QJsonObject viewport() const { return m_viewport; }
  // The user coordinate system of the last answer (mitcad#4902).
  const DraftingUcs& ucs() const { return m_ucs; }
  // What the last answer draws of the space's constraints (mitcad#4753,
  // DraftConstraintMarks.hpp); empty without constraints.
  const QJsonObject& constraints() const { return m_constraints; }

private:
  DraftingViewKey m_key;
  bool m_hasKey = false;
  QString m_style;
  QHash<QString, DraftingTile> m_tiles;
  QStringList m_order;
  std::optional<QRectF> m_extents;
  QJsonObject m_units;
  QJsonObject m_viewport;
  DraftingUcs m_ucs;
  QJsonObject m_constraints;
};

// A length in the drawing's units and format for the coordinates' readout:
// decimal with the drawing's precision (the `units` of `drafting_view`).
QString draftingLength(double value, const QJsonObject& units);

} // namespace mitcad::drawings
