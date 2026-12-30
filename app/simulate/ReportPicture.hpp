// SPDX-License-Identifier: MIT
// A picture of the results for a study's report (mitcad#6974,
// app/command-notes/simulate-report-pictures.md): what Add View to Report's
// Include checks put into it (kept in the settings, simulate/report/), the
// color bar's card with values between its ends, the lines of the mesh that
// the shape does not hide, its colored faces that nothing hides as drawings
// (mitcad#7830), and the picture put together: as pixels for a web page, and as
// drawings for a page of a PDF (simulate/ReportPages.hpp) or a PDF or an SVG of
// its size.
// Plain Qt: view/SimulationResultsOverlay.cpp takes the parts from the 3D
// view, whose legend card is drawn here too. Read by the unit test
// report_picture.
#pragma once

#include <optional>
#include <utility>
#include <vector>

#include <QColor>
#include <QFont>
#include <QImage>
#include <QLineF>
#include <QPainterPath>
#include <QPalette>
#include <QPointF>
#include <QRectF>
#include <QSize>
#include <QSizeF>
#include <QString>

#include "../view/ViewLabelPlace.hpp"
#include "SimulationResults.hpp"

class QPainter;

namespace mitcad::simulate {

// The corner of the picture the color bar's card stands in.
enum class BarCorner { LowerLeft, LowerRight, UpperLeft, UpperRight };
// "lower_left", ...; the lower left for any other text.
QString barCornerKey(BarCorner corner);
BarCorner barCornerOf(const QString& key);

// The color bar's size in the picture, in percent of the view's.
constexpr int kSmallestBar = 50;
constexpr int kLargestBar = 300;

// What a picture of the report has beside the shaded shape.
struct ReportInclude {
  bool meshEdges = false;
  bool colorBar = true;
  bool minMax = true;
  bool valueTable = false; // under the picture, not in it
  BarCorner corner = BarCorner::LowerLeft;
  int barSize = 100;
  bool vertical = false; // the color bar stands (mitcad#7830)
  // The views' own files have the model and the color bar apart; the report's
  // picture has both.
  bool separateBar = false;

  // "mesh edges, color bar lower_left 100%, min and max, value table", a bar's
  // "color bar lower_left 100% vertical, separate color bar",
  // "the shape alone": for the log.
  QString log() const;
};

// The choices kept. One that was never made is as the view is: `edges` and
// `marks` say whether it draws the mesh's edges and the marks of the lowest
// and highest values, `vertical` whether its color bar stands.
ReportInclude reportInclude(bool edges, bool marks, bool vertical = false);

// Which of the choices a view offers: only those are kept.
struct ReportOffers {
  bool meshEdges = true;
  bool minMax = true;
  bool valueTable = true;
};
void keepReportInclude(const ReportInclude& include, const ReportOffers& offers);

// A value printed beside the color bar, `at` 0 to 1 along it.
struct ScaleTick {
  double at = 0.0;
  QString text; // without its unit, which the ends have
};
// The values between the lowest and the highest: each band's middle one, or
// five evenly spaced over smooth colors, with the digits that tell them apart.
// None without a scale or a width.
std::vector<ScaleTick> scaleTicks(const ResultsMesh& mesh);

// The values the color bar spans.
struct ScaleSpan {
  double low = 0.0;
  double high = 0.0;
  bool logarithmic = false; // the colors go by the values' logarithms
  bool cycles = false;      // written in full, as cyclesText
  int bands = 0;
};
ScaleSpan scaleSpan(const ResultsMesh& mesh);

// The values beside a bar `length` long that stands, at least `apart` from each
// other and from its ends, where the lowest and the highest value are written
// (mitcad#7830): round ones (1, 2 or 5 times a power of ten) at their places;
// over bands each band's middle one, or every second or third; by logarithms
// the powers of ten, with 2 and 5 times them where there is room.
std::vector<ScaleTick> roundTicks(const ScaleSpan& span, double length, double apart);

// The legend card as it is drawn: one that lies has no `ticks` in the view.
struct LegendLook {
  LegendText text;
  bool hasScale = false;
  int bands = 0;
  std::vector<QColor> stops;      // the scale's colors
  std::vector<QColor> zoneColors; // one per zone of the text
  std::vector<ScaleTick> ticks;
  QPalette palette;
  QColor quiet; // the notice's
  QFont font;
  // The bar stands, `length` high (fitLegend).
  bool vertical = false;
  ScaleSpan span;
  double length = 0.0;
};
// A bar that stands made as high as a card of at most `height` has room for,
// with its values; a bar that lies is as it was.
void fitLegend(LegendLook& look, double height);
// The card's size with its border.
QSizeF legendSize(const LegendLook& look);
void drawLegend(QPainter& painter, const QPointF& corner, const LegendLook& look);

// The lines, two vertices each, that the triangles do not hide, clipped to a
// picture of `size` pixels. `places` has three numbers a vertex: its place in
// the picture (pixels, y down) and its depth, larger farther away and linear
// over the picture; not a number behind the eye. A line up to `slack` behind
// the surface is on it.
std::vector<QLineF> visibleLines(const std::vector<double>& places, const std::vector<int>& triangles,
                                 const std::vector<int>& lines, const QSize& size, double slack);

// One color's part of the colored faces.
struct FacePatch {
  QColor color;
  QPainterPath path;
};
// The colored triangles nothing hides, as patches to be painted in their order
// (mitcad#7830): `places` as visibleLines has them, `colors` a color a vertex,
// mixed over each triangle as the view mixes them, to within five of the 255
// steps of a channel (eight where a triangle has three quite different colors).
// A triangle that is partly hidden is there whole and painted over by what is
// before it; triangles that go through each other are cut until the order tells
// which is before.
std::vector<FacePatch> visibleFaces(const std::vector<double>& places, const std::vector<int>& triangles,
                                    const std::vector<QColor>& colors, const QSize& size, double slack);

// `whole` where it differs from `without`, cleared elsewhere: what was drawn
// before the faces. Null when they are the same.
QImage whatDiffers(const QImage& whole, const QImage& without);

// A label of the picture: its point in the picture's pixels.
struct PictureLabel {
  QString text;
  QPointF at;
  QPointF along; // the way its arrow goes; null without one
  ViewMark mark = ViewMark::None;
  QColor markColor;
};

struct ReportPicture {
  QImage image;   // the shape with its lines, for a picture of pixels
  // What a drawing has as an image under its lines: the shape without them; the
  // scene without the shape where `faces` draw it.
  QImage surface;
  std::vector<FacePatch> faces;
  QImage before; // over the faces and the lines: supports, loads and the like; null without them
  std::vector<QLineF> lines;
  QColor lineColor;
  std::vector<PictureLabel> labels;
  std::optional<LegendLook> legend;
  BarCorner corner = BarCorner::LowerLeft;
  double barScale = 1.0;
  bool separateBar = false; // its files have the bar apart (ReportInclude)
  double ratio = 1.0; // the view's device pixel ratio: pixels to a text's unit
  QFont font;         // in pixels (pictureFont)
  QPalette palette;

  bool empty() const { return image.isNull(); }
};

// The size of a picture that shows what a view of `view` pixels shows, all of
// it from side to side (mitcad#7830): 1200 pixels on its longer side, more where
// the shorter one would be under 300.
QSize reportPictureSize(const QSize& view);

// The font with its size in pixels: the same on a page as on the screen.
QFont pictureFont(const QFont& font);

// The report's picture.
QImage pixelPicture(const ReportPicture& picture);

// The picture as drawings in `target`, no text in it smaller than `smallest`
// high (both in the painter's units), as far as the picture has room.
void drawPicture(QPainter& painter, const QRectF& target, const ReportPicture& picture, double smallest);

// The picture as a file of its size, in points of three quarters of a pixel:
// faces, lines, labels and color bar as drawings, the rest of the scene as an
// image. Without the color bar when it is to be a file of its own. Empty when
// written, else why not.
QString writePicturePdf(const ReportPicture& picture, const QString& path, const QString& title);
QString writePictureSvg(const ReportPicture& picture, const QString& path, const QString& title);

// The picture's color bar alone, as it is in the picture; a picture without one
// has none to write.
bool hasOwnBar(const ReportPicture& picture);
// How many values stand between the ends of the picture's color bar.
int barValues(const ReportPicture& picture);
QString writeBarPdf(const ReportPicture& picture, const QString& path, const QString& title);
QString writeBarSvg(const ReportPicture& picture, const QString& path, const QString& title);

// The value table: the lowest and the highest value and each probe's, with
// their names. Empty where nothing is colored by a value.
std::vector<std::pair<QString, QString>> reportValues(const ResultsMesh& mesh);

} // namespace mitcad::simulate
