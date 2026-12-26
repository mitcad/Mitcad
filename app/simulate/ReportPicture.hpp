// SPDX-License-Identifier: MIT
// A picture of the results for a study's report (mitcad#6974,
// app/command-notes/simulate-report-pictures.md): what Add View to Report's
// Include checks put into it (kept in the settings, simulate/report/), the
// color bar's card with values between its ends, the lines of the mesh that
// the shape does not hide, and the picture put together: as pixels for the
// report, and as a PDF or an SVG of its size where only the shaded surface is
// pixels.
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
#include <QPalette>
#include <QPointF>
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

  // "mesh edges, color bar lower_left 100%, min and max, value table",
  // "the shape alone": for the log.
  QString log() const;
};

// The choices kept. One that was never made is as the view is: `edges` and
// `marks` say whether it draws the mesh's edges and the marks of the lowest
// and highest values.
ReportInclude reportInclude(bool edges, bool marks);

// Which of the choices a view offers: only those are kept.
struct ReportOffers {
  bool meshEdges = true;
  bool minMax = true;
  bool valueTable = true;
};
void keepReportInclude(const ReportInclude& include, const ReportOffers& offers);

// A value printed under the color bar, `at` 0 to 1 along it.
struct ScaleTick {
  double at = 0.0;
  QString text; // without its unit, which the ends have
};
// The values between the lowest and the highest: each band's middle one, or
// five evenly spaced over smooth colors. None without a scale or a width.
std::vector<ScaleTick> scaleTicks(const ResultsMesh& mesh);

// The legend card as it is drawn: in the view without `ticks`.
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
};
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
  QImage surface; // the shape without them
  std::vector<QLineF> lines;
  QColor lineColor;
  std::vector<PictureLabel> labels;
  std::optional<LegendLook> legend;
  BarCorner corner = BarCorner::LowerLeft;
  double barScale = 1.0;
  double ratio = 1.0; // the view's device pixel ratio: pixels to a text's unit
  QFont font;         // in pixels (pictureFont)
  QPalette palette;

  bool empty() const { return image.isNull(); }
};

// The font with its size in pixels: the same on a page as on the screen.
QFont pictureFont(const QFont& font);

// The report's picture.
QImage pixelPicture(const ReportPicture& picture);

// The picture as a file of its size, in points of three quarters of a pixel:
// lines, labels and color bar as drawings, the surface as an image. Empty when
// written, else why not.
QString writePicturePdf(const ReportPicture& picture, const QString& path, const QString& title);
QString writePictureSvg(const ReportPicture& picture, const QString& path, const QString& title);

// The value table: the lowest and the highest value and each probe's, with
// their names. Empty where nothing is colored by a value.
std::vector<std::pair<QString, QString>> reportValues(const ResultsMesh& mesh);

} // namespace mitcad::simulate
