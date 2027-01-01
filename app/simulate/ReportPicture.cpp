// SPDX-License-Identifier: MIT
// A picture of the results for a study's report: see ReportPicture.hpp.
#include "ReportPicture.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <functional>
#include <limits>
#include <map>
#include <numeric>
#include <queue>
#include <utility>

#include <QCoreApplication>
#include <QFontInfo>
#include <QFontMetrics>
#include <QIODevice>
#include <QLatin1String>
#include <QLinearGradient>
#include <QMarginsF>
#include <QPageLayout>
#include <QPageSize>
#include <QPainter>
#include <QPainterPath>
#include <QPdfWriter>
#include <QPen>
#include <QRect>
#include <QRectF>
#include <QSaveFile>
#include <QSettings>
#include <QStringList>
#include <QSvgGenerator>
#include <QTextLayout>
#include <QTextOption>

namespace mitcad::simulate {
namespace {

const char* const kMeshEdges = "simulate/report/meshEdges";
const char* const kColorBar = "simulate/report/colorBar";
const char* const kMinMax = "simulate/report/minMax";
const char* const kValueTable = "simulate/report/valueTable";
const char* const kCorner = "simulate/report/barCorner";
const char* const kBarSize = "simulate/report/barSize";
const char* const kVertical = "simulate/report/barVertical";
const char* const kSeparateBar = "simulate/report/separateBar";

constexpr int kSmoothTicks = 5;       // under smooth colors
constexpr qreal kPadding = 8.0;       // inside the card
constexpr qreal kBarWidth = 160.0;    // the color bar, at least
constexpr qreal kWidestBar = 640.0;   // and at most, for its values
constexpr qreal kBarHeight = 12.0;
constexpr qreal kTickHeight = 4.0;
constexpr qreal kTickGap = 8.0;       // between two values
constexpr qreal kMargin = 11.0;       // the card's from the picture's edges
constexpr qreal kLabelPaddingX = 5.0; // as the view's labels (view/ViewLabels.cpp)
constexpr qreal kLabelPaddingY = 2.0;
constexpr qreal kMarkRadius = 5.0;
constexpr int kPagePixels = 96;       // the picture's pixels to an inch of a page
// A bar that stands (mitcad#7830).
constexpr qreal kTallBarWidth = 16.0;
constexpr qreal kTallBarText = 4.0;     // between a value's mark and its number
constexpr qreal kLowestTallBar = 60.0;
constexpr qreal kHighestTallBar = 420.0;
constexpr qreal kTallLineShare = 1.3;   // from a number to the next, in lines
constexpr qreal kTallTextWidth = 26.0;  // its texts' lines at most, in letters
// The colored faces as drawings.
constexpr double kColorStep = 4.0;      // of 255, from one flat color to the next
constexpr double kColorOff = 1.5;       // how far a color may lie beside two mixed ones
constexpr double kColorOffThree = 4.0;  // where three are mixed
// The line in a patch's color that closes its seams, pixels. Half of it lies past
// the patch and has to reach over the rest of a pixel that the seam parts: one of
// 0.5 left 6 % of the background there, and 13 % where a page on the screen
// shows the picture at about half its size, as faint lines between the colors.
constexpr double kSeam = 1.5;
constexpr int kFaceRounds = 12;         // of cutting faces that go through each other
constexpr double kSmallestCut = 1.5;    // pixels; smaller ones go by their depth
constexpr std::size_t kMostFaces = 2000000;
constexpr double kLargestText = 2.5;    // times a label's size in the view
// Points of one path in a file: a viewer may leave out one of more than 32767.
constexpr int kLongestPath = 16000;

qreal widthOf(const QFontMetrics& metrics, const QString& text) {
  return static_cast<qreal>(metrics.horizontalAdvance(text));
}

// The widest value under the bar.
qreal widestTick(const LegendLook& look, const QFontMetrics& metrics) {
  qreal widest = 0.0;
  for (const ScaleTick& tick : look.ticks) {
    widest = std::max(widest, widthOf(metrics, tick.text));
  }
  return widest;
}

// `text` in lines at most `width` wide, broken between words, inside one only
// where it alone is wider: nothing is left out (mitcad#8158).
QStringList linesOf(const QString& text, const QFont& font, qreal width) {
  QStringList lines;
  if (text.isEmpty()) {
    return lines;
  }
  QTextLayout layout(text, font);
  QTextOption option;
  option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
  layout.setTextOption(option);
  layout.beginLayout();
  for (QTextLine line = layout.createLine(); line.isValid(); line = layout.createLine()) {
    line.setLineWidth(width);
    lines << text.mid(line.textStart(), line.textLength()).trimmed();
  }
  layout.endLayout();
  return lines;
}

// The texts of a bar that stands, each under the other and wrapped, so that the
// card is hardly wider than the bar with its values.
struct TallText {
  QStringList title;   // bold: the result
  QStringList heading; // its load case and study
  QStringList footer;
  QStringList scene;
  std::vector<QStringList> zones; // the lines of each
  QStringList notice;
  qreal width = 0.0; // of the bar with its values and of the widest line

  qsizetype lines() const {
    qsizetype count = title.size() + heading.size() + footer.size() + scene.size() + notice.size();
    for (const QStringList& zone : zones) {
      count += zone.size();
    }
    return count;
  }
};

TallText tallText(const LegendLook& look) {
  QFont bold = look.font;
  bold.setBold(true);
  const QFontMetrics metrics(look.font);
  const QFontMetrics boldMetrics(bold);
  const qreal indent = metrics.ascent() + 6.0; // a zone's color before its lines
  const qreal ends = std::max(widthOf(metrics, look.text.low), widthOf(metrics, look.text.high));
  const qreal bar = kTallBarWidth + kTickHeight + kTallBarText + std::max(ends, widestTick(look, metrics));
  const qreal room = std::max(bar, kTallTextWidth * metrics.averageCharWidth());
  TallText text;
  const QStringList heading = look.text.heading.isEmpty() ? QStringList{look.text.title} : look.text.heading;
  text.title = linesOf(heading.first(), bold, room);
  for (const QString& said : heading.mid(1)) {
    text.heading << linesOf(said, look.font, room);
  }
  text.footer = linesOf(look.text.footer, look.font, room);
  for (const QString& said : look.text.scene) {
    text.scene << linesOf(said, look.font, room);
  }
  text.notice = linesOf(look.text.notice, look.font, room);
  text.width = bar;
  const auto widen = [&text](const QFontMetrics& of, const QStringList& lines, qreal before) {
    for (const QString& line : lines) {
      text.width = std::max(text.width, std::ceil(before + widthOf(of, line)));
    }
  };
  widen(boldMetrics, text.title, 0.0);
  widen(metrics, text.heading + text.footer + text.scene + text.notice, 0.0);
  for (const QString& zone : look.text.zones) {
    text.zones.push_back(linesOf(zone, look.font, room - indent));
    widen(metrics, text.zones.back(), indent);
  }
  return text;
}

// The width inside the card's padding.
qreal legendWidth(const LegendLook& look) {
  if (look.hasScale && look.vertical) {
    return tallText(look).width;
  }
  QFont bold = look.font;
  bold.setBold(true);
  const QFontMetrics metrics(look.font);
  const QFontMetrics boldMetrics(bold);
  // An infill's zones (mitcad#6068): a line each, its color before it.
  const qreal swatch = metrics.ascent();
  qreal lines = 0.0;
  for (const QString& zone : look.text.zones) {
    lines = std::max(lines, swatch + 6.0 + widthOf(metrics, zone));
  }
  // A flow study's lines (mitcad#6074).
  for (const QString& said : look.text.scene) {
    lines = std::max(lines, widthOf(metrics, said));
  }
  // Room for the values under the bar (mitcad#6974).
  qreal bar = kBarWidth;
  if (look.hasScale && look.ticks.size() > 1) {
    const double apart = look.ticks[1].at - look.ticks[0].at;
    if (apart > 0.0) {
      bar = std::clamp((widestTick(look, metrics) + kTickGap) / apart, kBarWidth, kWidestBar);
    }
  }
  return std::max({lines, bar, widthOf(boldMetrics, look.text.title), widthOf(metrics, look.text.footer),
                   widthOf(metrics, look.text.notice),
                   widthOf(metrics, look.text.low) + widthOf(metrics, look.text.high) + 12.0});
}

// The row of values under the bar.
qreal tickRow(const LegendLook& look, qreal line) {
  return look.hasScale && !look.ticks.empty() ? kTickHeight + line : 0.0;
}

// The bar from `lowEnd` to `highEnd`: a flat block a band, or the colors mixed.
void drawScale(QPainter& painter, const QRectF& bar, const LegendLook& look) {
  painter.setPen(QPen(look.palette.color(QPalette::Mid), 1.0));
  painter.setBrush(Qt::NoBrush);
  if (look.bands >= 2) {
    // Banded colors (mitcad#5178).
    const qreal step = (look.vertical ? bar.height() : bar.width()) / look.bands;
    painter.setPen(Qt::NoPen);
    for (int band = 0; band < look.bands; ++band) {
      painter.setBrush(scaleColor((band + 0.5) / look.bands, look.stops));
      painter.drawRect(look.vertical ? QRectF(bar.left(), bar.bottom() - (band + 1) * step, bar.width(), step)
                                     : QRectF(bar.left() + band * step, bar.top(), step, bar.height()));
    }
    painter.setPen(QPen(look.palette.color(QPalette::Mid), 1.0));
    painter.setBrush(Qt::NoBrush);
  } else if (look.stops.size() > 1) {
    QLinearGradient gradient(look.vertical ? bar.bottomLeft() : bar.topLeft(),
                             look.vertical ? bar.topLeft() : bar.topRight());
    for (std::size_t k = 0; k < look.stops.size(); ++k) {
      gradient.setColorAt(static_cast<qreal>(k) / static_cast<qreal>(look.stops.size() - 1), look.stops[k]);
    }
    painter.setBrush(gradient);
  }
  painter.drawRect(bar);
}

// The bar that stands with its values, the ends' at its ends.
void drawTallBar(QPainter& painter, const QRectF& bar, const LegendLook& look, qreal line, qreal right) {
  drawScale(painter, bar, look);
  painter.setPen(QPen(look.palette.color(QPalette::WindowText), 1.0));
  painter.setBrush(Qt::NoBrush);
  const auto write = [&](double at, const QString& text) {
    const qreal y = bar.bottom() - at * bar.height();
    painter.drawLine(QPointF(bar.right(), y), QPointF(bar.right() + kTickHeight, y));
    const qreal left = bar.right() + kTickHeight + kTallBarText;
    painter.drawText(QRectF(left, y - line / 2.0, right - left, line), Qt::AlignLeft | Qt::AlignVCenter, text);
  };
  if (look.text.low == look.text.high) {
    write(0.5, look.text.low); // one value everywhere
    return;
  }
  write(0.0, look.text.low);
  write(1.0, look.text.high);
  for (const ScaleTick& tick : look.ticks) {
    write(tick.at, tick.text);
  }
}

// The color bar's card in the picture: its size with a bar that stands made for
// a room of `whole`, and how much larger it is drawn; 0 without room.
double fitBar(LegendLook& look, const QSizeF& whole, double barScale) {
  const QSizeF room(whole.width() - 2.0 * kMargin, whole.height() - 2.0 * kMargin);
  if (!(barScale > 0.0) || !(room.width() > 0.0) || !(room.height() > 0.0)) {
    return 0.0;
  }
  fitLegend(look, room.height() / barScale);
  const QSizeF size = legendSize(look);
  return std::min({barScale, room.width() / size.width(), room.height() / size.height()});
}

// The labels' cards and marks, then the color bar's card over them, `ratio`
// pixels of the picture to a unit of theirs.
void drawOver(QPainter& painter, const ReportPicture& picture, double ratio) {
  const QRectF whole(0.0, 0.0, picture.image.width() / ratio, picture.image.height() / ratio);
  painter.save();
  painter.scale(ratio, ratio);
  // The color bar in its corner, never larger than the picture.
  QRectF bar;
  double scale = 1.0;
  LegendLook legend;
  if (picture.legend) {
    legend = *picture.legend;
    scale = fitBar(legend, whole.size(), picture.barScale);
    if (scale > 0.0) {
      const QSizeF drawn = legendSize(legend) * scale;
      const bool left = picture.corner == BarCorner::LowerLeft || picture.corner == BarCorner::UpperLeft;
      const bool upper = picture.corner == BarCorner::UpperLeft || picture.corner == BarCorner::UpperRight;
      bar = QRectF(QPointF(left ? kMargin : whole.width() - kMargin - drawn.width(),
                           upper ? kMargin : whole.height() - kMargin - drawn.height()),
                   drawn);
    }
  }
  const QFontMetrics metrics(picture.font);
  std::vector<LabelSpot> spots;
  std::vector<const PictureLabel*> shown;
  for (const PictureLabel& label : picture.labels) {
    const QPointF at = label.at / ratio;
    if (!whole.contains(at)) {
      continue; // its point is out of the picture
    }
    LabelSpot spot;
    spot.at = at;
    spot.along = label.along / ratio;
    spot.size = QSizeF(std::ceil(widthOf(metrics, label.text) + 2.0 * kLabelPaddingX) + 2.0,
                       std::ceil(metrics.height() + 2.0 * kLabelPaddingY) + 2.0);
    spots.push_back(spot);
    shown.push_back(&label);
  }
  std::vector<QRectF> keepOff;
  if (!bar.isEmpty()) {
    keepOff.push_back(bar);
  }
  const std::vector<LabelSide> sides = placeLabels(spots, whole, keepOff);
  for (std::size_t i = 0; i < shown.size(); ++i) {
    drawViewMark(painter, spots[i].at, shown[i]->mark, shown[i]->markColor, picture.palette.color(QPalette::Window),
                 kMarkRadius);
  }
  for (std::size_t i = 0; i < shown.size(); ++i) {
    const QRectF card = labelBox(spots[i].at, spots[i].size, sides[i]).adjusted(1.0, 1.0, -1.0, -1.0);
    drawViewCard(painter, card, picture.palette);
    painter.setFont(picture.font);
    painter.setPen(picture.palette.color(QPalette::WindowText));
    painter.drawText(card, Qt::AlignCenter, shown[i]->text);
  }
  if (!bar.isEmpty()) {
    painter.translate(bar.topLeft());
    painter.scale(scale, scale);
    drawLegend(painter, QPointF(0.0, 0.0), legend);
  }
  painter.restore();
}

double ratioOf(const ReportPicture& picture) { return picture.ratio > 0.0 ? picture.ratio : 1.0; }

// The picture with its faces and lines as drawings, a unit of the painter a
// pixel; the labels and the color bar at `ratio`.
void drawVector(QPainter& painter, const ReportPicture& picture, double ratio) {
  painter.setRenderHint(QPainter::Antialiasing);
  // A PDF would hold the surface with a photo's losses otherwise.
  painter.setRenderHint(QPainter::LosslessImageRendering);
  const QRectF whole(QPointF(0.0, 0.0), QSizeF(picture.surface.size()));
  painter.drawImage(whole, picture.surface);
  for (const FacePatch& patch : picture.faces) {
    // The line closes the hair of background a viewer shows between two
    // patches that only touch (kSeam).
    painter.setPen(QPen(patch.color, kSeam, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
    painter.setBrush(patch.color);
    painter.drawPath(patch.path);
  }
  if (!picture.lines.empty()) {
    // Many to a path: a path each would make the file many times larger.
    painter.setBrush(Qt::NoBrush);
    painter.setPen(QPen(picture.lineColor, 1.0, Qt::SolidLine, Qt::RoundCap));
    QPainterPath path;
    for (const QLineF& line : picture.lines) {
      if (path.elementCount() >= kLongestPath) {
        painter.drawPath(path);
        path = QPainterPath();
      }
      path.moveTo(line.p1());
      path.lineTo(line.p2());
    }
    painter.drawPath(path);
  }
  if (!picture.before.isNull()) {
    painter.drawImage(whole, picture.before);
  }
  drawOver(painter, picture, ratio);
}

QString notWritten() { return QCoreApplication::translate("SimulationReport", "the file cannot be written"); }

// A drawing of `pixels` as a PDF of its size; empty when written, else why not.
QString writePdf(const QString& path, const QString& title, const QSizeF& pixels,
                 const std::function<void(QPainter&)>& draw) {
  QSaveFile file(path);
  if (pixels.isEmpty() || !file.open(QIODevice::WriteOnly)) {
    return pixels.isEmpty() ? notWritten() : file.errorString();
  }
  {
    constexpr int kResolution = 1200;
    QPdfWriter writer(&file);
    writer.setCreator(QStringLiteral("MitCad"));
    writer.setTitle(title);
    writer.setResolution(kResolution);
    writer.setPageLayout(QPageLayout(
        QPageSize(pixels * 72.0 / kPagePixels, QPageSize::Point, QString(), QPageSize::ExactMatch),
        QPageLayout::Portrait, QMarginsF()));
    QPainter painter;
    if (!painter.begin(&writer)) {
      file.cancelWriting();
      return notWritten();
    }
    painter.scale(static_cast<double>(kResolution) / kPagePixels, static_cast<double>(kResolution) / kPagePixels);
    draw(painter);
    if (!painter.end()) {
      file.cancelWriting();
      return notWritten();
    }
  }
  return file.commit() ? QString() : file.errorString();
}

// The same as an SVG.
QString writeSvg(const QString& path, const QString& title, const QSize& pixels,
                 const std::function<void(QPainter&)>& draw) {
  QSaveFile file(path);
  if (pixels.isEmpty() || !file.open(QIODevice::WriteOnly)) {
    return pixels.isEmpty() ? notWritten() : file.errorString();
  }
  {
    QSvgGenerator generator;
    generator.setOutputDevice(&file);
    generator.setResolution(kPagePixels);
    generator.setSize(pixels);
    generator.setViewBox(QRect(QPoint(0, 0), pixels));
    generator.setTitle(title);
    QPainter painter;
    if (!painter.begin(&generator)) {
      file.cancelWriting();
      return notWritten();
    }
    draw(painter);
    if (!painter.end()) {
      file.cancelWriting();
      return notWritten();
    }
  }
  return file.commit() ? QString() : file.errorString();
}

// The picture as its own files have it: without a color bar that has files of
// its own.
void drawFile(QPainter& painter, const ReportPicture& picture) {
  if (hasOwnBar(picture)) {
    ReportPicture model = picture;
    model.legend.reset();
    drawVector(painter, model, ratioOf(model));
  } else {
    drawVector(painter, picture, ratioOf(picture));
  }
}

// The color bar alone, as large as the picture has it.
struct OwnBar {
  LegendLook look;
  double scale = 0.0; // pixels to a unit of the card
  QSize pixels;
};
OwnBar ownBar(const ReportPicture& picture) {
  OwnBar bar;
  if (!picture.legend) {
    return bar;
  }
  const double ratio = ratioOf(picture);
  bar.look = *picture.legend;
  bar.scale = ratio * fitBar(bar.look, QSizeF(picture.image.size()) / ratio, picture.barScale);
  const QSizeF size = legendSize(bar.look) * bar.scale;
  bar.pixels = QSize(static_cast<int>(std::ceil(size.width())), static_cast<int>(std::ceil(size.height())));
  return bar;
}

void drawOwnBar(QPainter& painter, const OwnBar& bar) {
  painter.setRenderHint(QPainter::Antialiasing);
  // The card is a little see-through: on the window's color, not the page's.
  painter.fillRect(QRectF(QPointF(0.0, 0.0), QSizeF(bar.pixels)), bar.look.palette.color(QPalette::Window));
  painter.scale(bar.scale, bar.scale);
  drawLegend(painter, QPointF(0.0, 0.0), bar.look);
}

} // namespace

// ---------------------------------------------------------------------------
// What a picture includes

QString barCornerKey(BarCorner corner) {
  switch (corner) {
  case BarCorner::LowerRight:
    return QStringLiteral("lower_right");
  case BarCorner::UpperLeft:
    return QStringLiteral("upper_left");
  case BarCorner::UpperRight:
    return QStringLiteral("upper_right");
  case BarCorner::LowerLeft:
    break;
  }
  return QStringLiteral("lower_left");
}

BarCorner barCornerOf(const QString& key) {
  for (const BarCorner corner : {BarCorner::LowerRight, BarCorner::UpperLeft, BarCorner::UpperRight}) {
    if (key == barCornerKey(corner)) {
      return corner;
    }
  }
  return BarCorner::LowerLeft;
}

QString ReportInclude::log() const {
  QStringList parts;
  if (meshEdges) {
    parts << QStringLiteral("mesh edges");
  }
  if (colorBar) {
    parts << QStringLiteral("color bar %1 %2%").arg(barCornerKey(corner)).arg(barSize) +
                 (vertical ? QStringLiteral(" vertical") : QString());
    if (separateBar) {
      parts << QStringLiteral("separate color bar");
    }
  }
  if (minMax) {
    parts << QStringLiteral("min and max");
  }
  if (valueTable) {
    parts << QStringLiteral("value table");
  }
  return parts.isEmpty() ? QStringLiteral("the shape alone") : parts.join(QStringLiteral(", "));
}

ReportInclude reportInclude(bool edges, bool marks, bool vertical) {
  const QSettings settings;
  ReportInclude include;
  include.meshEdges = settings.value(QLatin1String(kMeshEdges), edges).toBool();
  include.colorBar = settings.value(QLatin1String(kColorBar), true).toBool();
  include.minMax = settings.value(QLatin1String(kMinMax), marks).toBool();
  include.valueTable = settings.value(QLatin1String(kValueTable), false).toBool();
  include.corner = barCornerOf(settings.value(QLatin1String(kCorner)).toString());
  include.barSize = std::clamp(settings.value(QLatin1String(kBarSize), 100).toInt(), kSmallestBar, kLargestBar);
  include.vertical = settings.value(QLatin1String(kVertical), vertical).toBool();
  include.separateBar = settings.value(QLatin1String(kSeparateBar), false).toBool();
  return include;
}

void keepReportInclude(const ReportInclude& include, const ReportOffers& offers) {
  QSettings settings;
  if (offers.meshEdges) {
    settings.setValue(QLatin1String(kMeshEdges), include.meshEdges);
  }
  if (offers.minMax) {
    settings.setValue(QLatin1String(kMinMax), include.minMax);
  }
  if (offers.valueTable) {
    settings.setValue(QLatin1String(kValueTable), include.valueTable);
  }
  settings.setValue(QLatin1String(kColorBar), include.colorBar);
  settings.setValue(QLatin1String(kCorner), barCornerKey(include.corner));
  settings.setValue(QLatin1String(kBarSize), std::clamp(include.barSize, kSmallestBar, kLargestBar));
  settings.setValue(QLatin1String(kVertical), include.vertical);
  settings.setValue(QLatin1String(kSeparateBar), include.separateBar);
}

// ---------------------------------------------------------------------------
// The color bar's card

namespace {

bool spans(const ScaleSpan& span) {
  return span.high > span.low && std::isfinite(span.low) && std::isfinite(span.high);
}

bool byLogarithms(const ScaleSpan& span) { return span.logarithmic && span.low > 0.0; }

// The value `at` of the way along the bar.
double valueAt(const ScaleSpan& span, double at) {
  const double value = byLogarithms(span)
                           ? std::pow(10.0, std::log10(span.low) + at * (std::log10(span.high) - std::log10(span.low)))
                           : span.low + at * (span.high - span.low);
  // A zero that is only a rounding from it.
  return std::abs(value) < (span.high - span.low) * 1e-9 ? 0.0 : value;
}

// The values at `places` in the fewest digits, three at least, that tell each
// from the next.
std::vector<ScaleTick> ticksAt(const ScaleSpan& span, const std::vector<double>& places) {
  std::vector<ScaleTick> ticks;
  for (int digits = 3; digits <= 12; ++digits) {
    ticks.clear();
    bool apart = true;
    for (const double at : places) {
      ScaleTick tick;
      tick.at = at;
      const double value = valueAt(span, at);
      tick.text = span.cycles ? cyclesText(value) : QString::number(value, 'g', digits);
      apart = apart && (ticks.empty() || ticks.back().text != tick.text);
      ticks.push_back(tick);
    }
    if (apart || span.cycles) {
      break;
    }
  }
  return ticks;
}

// The smallest of 1, 2 and 5 times a power of ten that is not under `least`.
double roundStep(double least) {
  const double power = std::pow(10.0, std::floor(std::log10(least)));
  for (const double times : {1.0, 2.0, 5.0}) {
    if (times * power >= least * (1.0 - 1e-9)) {
      return times * power;
    }
  }
  return 10.0 * power;
}

// A multiple of `step`, with the digits the step has.
QString roundText(const ScaleSpan& span, double value, double step) {
  if (span.cycles) {
    return cyclesText(value);
  }
  const double most = std::max(std::abs(span.low), std::abs(span.high));
  if (most >= 1e6 || most < 1e-4) {
    const int digits = static_cast<int>(std::floor(std::log10(std::max(most / step, 1.0)) + 1e-9)) + 2;
    return QString::number(value, 'g', std::clamp(digits, 1, 15));
  }
  const int decimals = static_cast<int>(-std::floor(std::log10(step) + 1e-9));
  return QString::number(value, 'f', std::clamp(decimals, 0, 15));
}

} // namespace

ScaleSpan scaleSpan(const ResultsMesh& mesh) {
  ScaleSpan span;
  if (mesh.hasScale()) {
    span.low = mesh.colorMin();
    span.high = mesh.colorMax();
  }
  span.logarithmic = mesh.logarithmic;
  span.cycles = mesh.unit == QLatin1String("cycles");
  span.bands = mesh.bands;
  return span;
}

std::vector<ScaleTick> scaleTicks(const ResultsMesh& mesh) {
  const ScaleSpan span = scaleSpan(mesh);
  if (!spans(span)) {
    return {};
  }
  const int count = span.bands >= 2 ? span.bands : kSmoothTicks;
  std::vector<double> places;
  for (int k = 0; k < count; ++k) {
    places.push_back(span.bands >= 2 ? (k + 0.5) / count : (k + 1.0) / (count + 1.0));
  }
  return ticksAt(span, places);
}

std::vector<ScaleTick> roundTicks(const ScaleSpan& span, double length, double apart) {
  std::vector<ScaleTick> ticks;
  if (!spans(span) || !(length > 0.0) || !(apart > 0.0) || !(apart < length)) {
    return ticks;
  }
  const double gap = apart / length;
  const auto inside = [gap](double at) { return at >= gap && at <= 1.0 - gap; };
  if (span.bands >= 2) {
    // The middle band is always among them, as under a bar that lies.
    const int every = std::max(1, static_cast<int>(std::ceil(gap * span.bands - 1e-9)));
    std::vector<double> places;
    for (int band = 0; band < span.bands; ++band) {
      const double at = (band + 0.5) / span.bands;
      if ((band + every - (span.bands / 2) % every) % every == 0 && inside(at)) {
        places.push_back(at);
      }
    }
    return ticksAt(span, places);
  }
  const bool logs = byLogarithms(span);
  const double low = logs ? std::log10(span.low) : span.low;
  const double high = logs ? std::log10(span.high) : span.high;
  const auto add = [&](double value, const QString& text) {
    ScaleTick tick;
    tick.at = ((logs ? std::log10(value) : value) - low) / (high - low);
    tick.text = text;
    // Off the ends and the number before, and never the same words twice.
    if (inside(tick.at) && (ticks.empty() || (tick.at - ticks.back().at >= gap * (1.0 - 1e-9) &&
                                              tick.text != ticks.back().text))) {
      ticks.push_back(tick);
    }
  };
  if (logs) {
    const double decade = 1.0 / (high - low); // of the bar
    const int stride = std::max(1, static_cast<int>(std::ceil(gap / decade - 1e-9)));
    std::vector<double> times = {1.0};
    if (stride == 1 && decade * std::log10(2.0) >= gap) {
      times = {1.0, 2.0, 5.0};
    } else if (stride == 1 && decade * std::log10(3.0) >= gap) {
      times = {1.0, 3.0};
    }
    for (int power = static_cast<int>(std::floor(low)); power <= static_cast<int>(std::ceil(high)); ++power) {
      if (power % stride != 0) {
        continue;
      }
      for (const double digit : times) {
        const double value = digit * std::pow(10.0, power);
        add(value, span.cycles ? cyclesText(value) : QString::number(value, 'g', 6));
      }
    }
    if (ticks.size() >= 2) {
      return ticks;
    }
    ticks.clear(); // hardly a power of ten in it: evenly apart by their values
  }
  const double step = roundStep((span.high - span.low) * gap);
  if (!(step > 0.0) || std::max(std::abs(span.low), std::abs(span.high)) / step > 1e12) {
    return ticks; // no digits for them
  }
  const double last = std::floor(span.high / step);
  for (double k = std::ceil(span.low / step); k <= last; k += 1.0) {
    const double value = k == 0.0 ? 0.0 : k * step;
    if (!logs || value > 0.0) {
      add(value, roundText(span, value, step));
    }
  }
  return ticks;
}

namespace {

// The card's height without a bar that stands: its padding and its lines, one
// of them the halves of the ends' numbers over and under the bar.
qreal tallRest(const LegendLook& look, qreal line) {
  return static_cast<qreal>(1 + tallText(look).lines()) * line + 6.0 + 2.0 * kPadding;
}

// The card of a bar that stands, on its background `card`.
void drawTallLegend(QPainter& painter, const QRectF& card, const LegendLook& look) {
  const TallText text = tallText(look);
  const QPalette& palette = look.palette;
  const QFontMetrics metrics(look.font);
  const qreal line = metrics.height();
  const qreal swatch = metrics.ascent();
  const qreal left = card.left() + kPadding;
  const qreal width = card.width() - 2.0 * kPadding;
  qreal row = card.top() + kPadding;
  const auto write = [&](const QStringList& lines, qreal indent) {
    for (const QString& said : lines) {
      painter.drawText(QRectF(left + indent, row, width - indent, line), Qt::AlignLeft | Qt::AlignVCenter, said);
      row += line;
    }
  };
  QFont bold = look.font;
  bold.setBold(true);
  painter.setFont(bold);
  painter.setPen(palette.color(QPalette::WindowText));
  write(text.title, 0.0);
  painter.setFont(look.font);
  write(text.heading, 0.0);
  // Half a line over it and under it for the numbers at its ends.
  const QRectF tall(left, row + 3.0 + line / 2.0, kTallBarWidth, look.length);
  drawTallBar(painter, tall, look, line, card.right() - kPadding);
  row = tall.bottom() + 3.0 + line / 2.0;
  painter.setPen(palette.color(QPalette::WindowText));
  write(text.footer, 0.0);
  write(text.scene, 0.0);
  for (std::size_t zone = 0; zone < text.zones.size(); ++zone) {
    painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
    painter.setBrush(zone < look.zoneColors.size() ? look.zoneColors[zone] : QColor());
    painter.drawRect(QRectF(left, row + (line - swatch) / 2.0, swatch, swatch));
    painter.setPen(palette.color(QPalette::WindowText));
    write(text.zones[zone], swatch + 6.0);
  }
  // That simulation is experimental: last, in the quiet texts' color.
  painter.setPen(look.quiet);
  write(text.notice, 0.0);
}

} // namespace

void fitLegend(LegendLook& look, double height) {
  if (!look.vertical || !look.hasScale) {
    return;
  }
  const qreal line = QFontMetrics(look.font).height();
  look.length = std::clamp(height - tallRest(look, line) - 2.0, kLowestTallBar, kHighestTallBar);
  look.ticks = roundTicks(look.span, look.length, kTallLineShare * line);
}

QSizeF legendSize(const LegendLook& look) {
  const qreal line = QFontMetrics(look.font).height();
  if (look.vertical && look.hasScale) {
    return QSizeF(legendWidth(look) + 2.0 * kPadding + 2.0, tallRest(look, line) + look.length + 2.0);
  }
  const qreal rows = 1.0 + (look.hasScale ? 1.0 : 0.0) + (look.text.footer.isEmpty() ? 0.0 : 1.0) +
                     (look.text.notice.isEmpty() ? 0.0 : 1.0) +
                     static_cast<qreal>(look.text.zones.size() + look.text.scene.size());
  const qreal height =
      rows * line + (look.hasScale ? kBarHeight + 6.0 : 3.0) + tickRow(look, line) + 2.0 * kPadding;
  // A pixel around the card for its border.
  return QSizeF(legendWidth(look) + 2.0 * kPadding + 2.0, height + 2.0);
}

void drawLegend(QPainter& painter, const QPointF& corner, const LegendLook& look) {
  const LegendText& text = look.text;
  const QPalette& palette = look.palette;
  QFont bold = look.font;
  bold.setBold(true);
  const QFontMetrics metrics(look.font);
  const qreal line = metrics.height();
  const qreal swatch = metrics.ascent();
  const QRectF card = QRectF(corner, legendSize(look)).adjusted(1.0, 1.0, -1.0, -1.0);
  drawViewCard(painter, card, palette);
  if (look.hasScale && look.vertical) {
    drawTallLegend(painter, card, look);
    return;
  }
  const qreal width = card.width() - 2.0 * kPadding;
  const qreal left = card.left() + kPadding;
  qreal row = card.top() + kPadding;
  painter.setFont(bold);
  painter.setPen(palette.color(QPalette::WindowText));
  painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.title);
  row += line + 3.0;
  // The scale from the lowest value to the highest, as the surface has it.
  const QRectF bar(left, row, width, look.hasScale ? kBarHeight : 0.0);
  painter.setFont(look.font);
  // The line written last; the zones' and the scene's go under it.
  row -= line;
  if (look.hasScale) {
    drawScale(painter, bar, look);
    // The values between the ends (mitcad#6974): a mark each, and as many
    // numbers as have room.
    if (!look.ticks.empty()) {
      painter.setPen(QPen(palette.color(QPalette::WindowText), 1.0));
      const qreal apart = look.ticks.size() > 1 ? (look.ticks[1].at - look.ticks[0].at) * bar.width() : bar.width();
      const qreal room = widestTick(look, metrics) + kTickGap;
      const auto every = static_cast<std::size_t>(std::max(1.0, std::ceil(room / std::max(apart, 1.0) - 1e-6)));
      for (std::size_t k = 0; k < look.ticks.size(); ++k) {
        const qreal x = bar.left() + look.ticks[k].at * bar.width();
        painter.drawLine(QPointF(x, bar.bottom()), QPointF(x, bar.bottom() + kTickHeight));
        // The middle one is always among them.
        if ((k + every - (look.ticks.size() / 2) % every) % every == 0) {
          painter.drawText(QRectF(x - room, bar.bottom() + kTickHeight, 2.0 * room, line),
                           Qt::AlignHCenter | Qt::AlignVCenter, look.ticks[k].text);
        }
      }
    }
    row += line + kBarHeight + 3.0 + tickRow(look, line);
    painter.setPen(palette.color(QPalette::WindowText));
    if (text.low == text.high) {
      // One value everywhere, once (mitcad#7830).
      painter.drawText(QRectF(left, row, width, line), Qt::AlignHCenter | Qt::AlignVCenter, text.low);
    } else {
      painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.low);
      painter.drawText(QRectF(left, row, width, line), Qt::AlignRight | Qt::AlignVCenter, text.high);
    }
  }
  painter.setPen(palette.color(QPalette::WindowText));
  if (!text.footer.isEmpty()) {
    row += line;
    painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.footer);
  }
  for (const QString& said : text.scene) {
    row += line;
    painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, said);
  }
  for (qsizetype i = 0; i < text.zones.size(); ++i) {
    row += line;
    const auto zone = static_cast<std::size_t>(i);
    painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
    painter.setBrush(zone < look.zoneColors.size() ? look.zoneColors[zone] : QColor());
    painter.drawRect(QRectF(left, row + (line - swatch) / 2.0, swatch, swatch));
    painter.setPen(palette.color(QPalette::WindowText));
    painter.drawText(QRectF(left + swatch + 6.0, row, width - swatch - 6.0, line), Qt::AlignLeft | Qt::AlignVCenter,
                     text.zones.at(i));
  }
  // That simulation is experimental: last, in the quiet texts' color.
  if (!text.notice.isEmpty()) {
    row += line;
    painter.setPen(look.quiet);
    painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.notice);
  }
}

// ---------------------------------------------------------------------------
// The lines the shape does not hide

namespace {

using Place = std::array<double, 3>; // x and y in the picture, y down, and the depth

bool knownPlace(const std::vector<double>& places, int vertex) {
  if (vertex < 0 || static_cast<std::size_t>(vertex) >= places.size() / 3) {
    return false;
  }
  const double* p = &places[static_cast<std::size_t>(vertex) * 3];
  return std::isfinite(p[0]) && std::isfinite(p[1]) && std::isfinite(p[2]);
}

Place placeOf(const std::vector<double>& places, int vertex) {
  const std::size_t k = static_cast<std::size_t>(vertex) * 3;
  return {places[k], places[k + 1], places[k + 2]};
}

// `visit(pixel, depth)` for each pixel of a picture of `width` x `height` whose
// middle the triangle covers.
template <typename Visit>
void eachPixel(int width, int height, const Place& a, const Place& b, const Place& c, const Visit& visit) {
  // The pixels whose middles lie from `low` to `high`, within 0 to `end`.
  const auto first = [](double low, int end) {
    return static_cast<int>(std::ceil(std::clamp(low - 0.5, 0.0, static_cast<double>(end))));
  };
  const auto last = [](double high, int end) {
    return static_cast<int>(std::floor(std::clamp(high - 0.5, -1.0, static_cast<double>(end - 1))));
  };
  const double area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
  if (std::abs(area) < 1e-12) {
    return; // seen from its edge
  }
  const int right = last(std::max({a[0], b[0], c[0]}), width);
  const int bottom = last(std::max({a[1], b[1], c[1]}), height);
  for (int y = first(std::min({a[1], b[1], c[1]}), height); y <= bottom; ++y) {
    for (int x = first(std::min({a[0], b[0], c[0]}), width); x <= right; ++x) {
      const double px = x + 0.5;
      const double py = y + 0.5;
      const double wb = ((px - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (py - a[1])) / area;
      const double wc = ((b[0] - a[0]) * (py - a[1]) - (px - a[0]) * (b[1] - a[1])) / area;
      if (wb < 0.0 || wc < 0.0 || wb + wc > 1.0) {
        continue;
      }
      visit(static_cast<std::size_t>(y) * static_cast<std::size_t>(width) + static_cast<std::size_t>(x),
            a[2] + wb * (b[2] - a[2]) + wc * (c[2] - a[2]));
    }
  }
}

// The nearest surface's depth at each pixel's middle; endless without one.
struct DepthPicture {
  static constexpr double kFar = std::numeric_limits<double>::infinity();

  DepthPicture(int across, int down)
      : width(across), height(down), nearest(static_cast<std::size_t>(across) * static_cast<std::size_t>(down), kFar) {}

  std::size_t pixelAt(double x, double y) const {
    const int column = std::clamp(static_cast<int>(std::floor(x)), 0, width - 1);
    const int line = std::clamp(static_cast<int>(std::floor(y)), 0, height - 1);
    return static_cast<std::size_t>(line) * static_cast<std::size_t>(width) + static_cast<std::size_t>(column);
  }

  // Whether no surface lies before a place, more than `slack`. The farthest of
  // the pixels around it, since the place's own surface slopes from pixel to
  // pixel; those without a surface say nothing.
  bool seen(double x, double y, double depth, double slack) const {
    const int column = std::clamp(static_cast<int>(std::floor(x)), 0, width - 1);
    const int line = std::clamp(static_cast<int>(std::floor(y)), 0, height - 1);
    double behind = -kFar;
    for (int v = std::max(0, line - 1); v <= std::min(height - 1, line + 1); ++v) {
      for (int u = std::max(0, column - 1); u <= std::min(width - 1, column + 1); ++u) {
        const double there =
            nearest[static_cast<std::size_t>(v) * static_cast<std::size_t>(width) + static_cast<std::size_t>(u)];
        if (std::isfinite(there)) {
          behind = std::max(behind, there);
        }
      }
    }
    return behind == -kFar || depth <= behind + slack;
  }

  int width;
  int height;
  std::vector<double> nearest;
};

} // namespace

std::vector<QLineF> visibleLines(const std::vector<double>& places, const std::vector<int>& triangles,
                                 const std::vector<int>& lines, const QSize& size, double slack) {
  std::vector<QLineF> visible;
  const int width = size.width();
  const int height = size.height();
  if (width <= 0 || height <= 0) {
    return visible;
  }
  const auto known = [&places](int vertex) { return knownPlace(places, vertex); };
  // The nearest surface's depth at each pixel's middle.
  DepthPicture depths(width, height);
  for (std::size_t t = 0; t + 2 < triangles.size(); t += 3) {
    if (!known(triangles[t]) || !known(triangles[t + 1]) || !known(triangles[t + 2])) {
      continue;
    }
    eachPixel(width, height, placeOf(places, triangles[t]), placeOf(places, triangles[t + 1]),
              placeOf(places, triangles[t + 2]), [&depths](std::size_t pixel, double depth) {
                depths.nearest[pixel] = std::min(depths.nearest[pixel], depth);
              });
  }
  const auto seen = [&depths, slack](double x, double y, double depth) { return depths.seen(x, y, depth, slack); };
  for (std::size_t k = 0; k + 1 < lines.size(); k += 2) {
    if (!known(lines[k]) || !known(lines[k + 1])) {
      continue;
    }
    const double* a = &places[static_cast<std::size_t>(lines[k]) * 3];
    const double* b = &places[static_cast<std::size_t>(lines[k + 1]) * 3];
    // The part of it in the picture.
    double from = 0.0;
    double to = 1.0;
    const auto clip = [&from, &to](double start, double way, double end) {
      if (way == 0.0) {
        if (start < 0.0 || start > end) {
          to = -1.0;
        }
        return;
      }
      const double enter = way > 0.0 ? -start / way : (end - start) / way;
      const double leave = way > 0.0 ? (end - start) / way : -start / way;
      from = std::max(from, enter);
      to = std::min(to, leave);
    };
    const double dx = b[0] - a[0];
    const double dy = b[1] - a[1];
    clip(a[0], dx, width);
    clip(a[1], dy, height);
    if (!(to > from)) {
      continue;
    }
    const double length = std::max(std::abs(dx), std::abs(dy)) * (to - from);
    const int steps = std::max(1, static_cast<int>(std::ceil(length)));
    const auto at = [&](int step) { return from + (to - from) * step / steps; };
    int begun = -1;
    for (int step = 0; step <= steps; ++step) {
      bool shown = false;
      if (step < steps) {
        const double t = 0.5 * (at(step) + at(step + 1));
        shown = seen(a[0] + t * dx, a[1] + t * dy, a[2] + t * (b[2] - a[2]));
      }
      if (shown && begun < 0) {
        begun = step;
      } else if (!shown && begun >= 0) {
        visible.emplace_back(a[0] + at(begun) * dx, a[1] + at(begun) * dy, a[0] + at(step) * dx,
                             a[1] + at(step) * dy);
        begun = -1;
      }
    }
  }
  return visible;
}

// ---------------------------------------------------------------------------
// The colored faces nothing hides

namespace {

using Channels = std::array<double, 3>; // red, green and blue, 0 to 255

struct Face {
  std::array<Place, 3> at;
  std::array<Channels, 3> colors;
};

template <typename Triple>
Triple middleOf(const Triple& a, const Triple& b) {
  return {(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0, (a[2] + b[2]) / 2.0};
}

double farthest(const Channels& a, const Channels& b) {
  return std::max({std::abs(a[0] - b[0]), std::abs(a[1] - b[1]), std::abs(a[2] - b[2])});
}

double longestSide(const Face& face) {
  double longest = 0.0;
  for (std::size_t k = 0; k < 3; ++k) {
    const Place& a = face.at[k];
    const Place& b = face.at[(k + 1) % 3];
    longest = std::max(longest, std::hypot(b[0] - a[0], b[1] - a[1]));
  }
  return longest;
}

double middleDepth(const Face& face) { return (face.at[0][2] + face.at[1][2] + face.at[2][2]) / 3.0; }

// In four at its sides' middles.
std::array<Face, 4> cutInFour(const Face& face) {
  std::array<Place, 3> at{};
  std::array<Channels, 3> colors{};
  for (std::size_t k = 0; k < 3; ++k) {
    at[k] = middleOf(face.at[k], face.at[(k + 1) % 3]);
    colors[k] = middleOf(face.colors[k], face.colors[(k + 1) % 3]);
  }
  return {Face{{face.at[0], at[0], at[2]}, {face.colors[0], colors[0], colors[2]}},
          Face{{at[0], face.at[1], at[1]}, {colors[0], face.colors[1], colors[1]}},
          Face{{at[2], at[1], face.at[2]}, {colors[2], colors[1], face.colors[2]}},
          Face{{at[0], at[1], at[2]}, {colors[0], colors[1], colors[2]}}};
}

// A corner of a flat piece, `along` the way its face's color changes.
struct Corner {
  double x = 0.0;
  double y = 0.0;
  double along = 0.0;
};

// The part of a convex shape where `value(corner)` is not under zero.
template <typename Value>
std::vector<Corner> clipped(const std::vector<Corner>& shape, const Value& value) {
  std::vector<Corner> kept;
  for (std::size_t k = 0; k < shape.size(); ++k) {
    const Corner& from = shape[k];
    const Corner& to = shape[(k + 1) % shape.size()];
    const double a = value(from);
    const double b = value(to);
    if (a >= 0.0) {
      kept.push_back(from);
    }
    if ((a >= 0.0) != (b >= 0.0)) {
      const double share = a / (a - b);
      kept.push_back({from.x + share * (to.x - from.x), from.y + share * (to.y - from.y),
                      from.along + share * (to.along - from.along)});
    }
  }
  return kept;
}

// The patches of a level by their color: in a level nothing hides another.
class PatchBook {
public:
  explicit PatchBook(const QSize& size) : m_right(size.width() + kPast), m_bottom(size.height() + kPast) {}

  // A face in flat pieces, each as good as the color mixed there.
  void add(std::size_t level, const Face& face, int depth = 0) {
    // The two corners whose colors are farthest apart, and the third.
    std::size_t a = 0;
    double most = -1.0;
    for (std::size_t k = 0; k < 3; ++k) {
      const double apart = farthest(face.colors[k], face.colors[(k + 1) % 3]);
      if (apart > most) {
        most = apart;
        a = k;
      }
    }
    const std::size_t b = (a + 1) % 3;
    const std::size_t c = (a + 2) % 3;
    const Channels& from = face.colors[a];
    const Channels& to = face.colors[b];
    double length = 0.0;
    double share = 0.0;
    for (std::size_t k = 0; k < 3; ++k) {
      length += (to[k] - from[k]) * (to[k] - from[k]);
      share += (to[k] - from[k]) * (face.colors[c][k] - from[k]);
    }
    share = length > 0.0 ? share / length : 0.0;
    Channels on{};
    for (std::size_t k = 0; k < 3; ++k) {
      on[k] = from[k] + share * (to[k] - from[k]);
    }
    // A face of three quite different colors: in two at its longest color side.
    if (depth < kDeepest && farthest(on, face.colors[c]) > (depth == 0 ? kColorOff : kColorOffThree)) {
      const Place place = middleOf(face.at[a], face.at[b]);
      const Channels color = middleOf(from, to);
      add(level, Face{{face.at[a], place, face.at[c]}, {from, color, face.colors[c]}}, depth + 1);
      add(level, Face{{place, face.at[b], face.at[c]}, {color, to, face.colors[c]}}, depth + 1);
      return;
    }
    std::vector<Corner> whole = {{face.at[a][0], face.at[a][1], 0.0},
                                 {face.at[b][0], face.at[b][1], 1.0},
                                 {face.at[c][0], face.at[c][1], std::clamp(share, 0.0, 1.0)}};
    // What is far out of the picture has no place on a page.
    whole = clipped(whole, [](const Corner& at) { return at.x + kPast; });
    whole = clipped(whole, [this](const Corner& at) { return m_right - at.x; });
    whole = clipped(whole, [](const Corner& at) { return at.y + kPast; });
    whole = clipped(whole, [this](const Corner& at) { return m_bottom - at.y; });
    const int strips = std::max(1, static_cast<int>(std::ceil(most / kColorStep)));
    for (int strip = 0; strip < strips; ++strip) {
      std::vector<Corner> piece = whole;
      if (strip > 0) {
        const double low = static_cast<double>(strip) / strips;
        piece = clipped(piece, [low](const Corner& at) { return at.along - low; });
      }
      if (strip + 1 < strips) {
        const double high = static_cast<double>(strip + 1) / strips;
        piece = clipped(piece, [high](const Corner& at) { return high - at.along; });
      }
      const double middle = (strip + 0.5) / strips;
      // Even steps: the same colors come again, in the same path.
      const auto channel = [&](std::size_t k) {
        return std::clamp(2 * static_cast<int>(std::lround((from[k] + middle * (to[k] - from[k])) / 2.0)), 0, 255);
      };
      put(level, qRgb(channel(0), channel(1), channel(2)), piece);
    }
  }

  std::vector<FacePatch> patches() const {
    std::vector<FacePatch> made;
    made.reserve(m_paths.size());
    for (const auto& [key, paths] : m_paths) {
      for (const QPainterPath& path : paths) {
        made.push_back({QColor(key.second), path});
      }
    }
    return made;
  }

private:
  static constexpr double kPast = 4.0; // pixels past the picture
  static constexpr int kDeepest = 12;

  void put(std::size_t level, QRgb color, std::vector<Corner>& piece) {
    double area = 0.0;
    for (std::size_t k = 0; k < piece.size(); ++k) {
      const Corner& from = piece[k];
      const Corner& to = piece[(k + 1) % piece.size()];
      area += from.x * to.y - to.x * from.y;
    }
    if (piece.size() < 3 || std::abs(area) < 1e-9) {
      return;
    }
    // All the same way round, so that two that overlap by a hair fill it.
    if (area < 0.0) {
      std::reverse(piece.begin(), piece.end());
    }
    std::vector<QPainterPath>& paths = m_paths[{level, color}];
    if (paths.empty() || paths.back().elementCount() >= kLongestPath) {
      paths.emplace_back();
      paths.back().setFillRule(Qt::WindingFill);
    }
    QPainterPath& path = paths.back();
    path.moveTo(piece[0].x, piece[0].y);
    for (std::size_t k = 1; k < piece.size(); ++k) {
      path.lineTo(piece[k].x, piece[k].y);
    }
    path.closeSubpath();
  }

  double m_right;
  double m_bottom;
  std::map<std::pair<std::size_t, QRgb>, std::vector<QPainterPath>> m_paths;
};

constexpr std::size_t kNone = std::numeric_limits<std::size_t>::max();

// Which faces are seen, and the level each is painted at: over every face that
// it hides at some pixel. `tangled`: those that have no such level, since each
// hides a part of the next around to the first.
struct FaceOrder {
  std::vector<char> drawn;
  std::vector<std::size_t> levels;
  std::vector<std::size_t> tangled;
};

FaceOrder orderOf(const std::vector<Face>& faces, const QSize& size, double slack) {
  FaceOrder order;
  order.drawn.assign(faces.size(), 0);
  order.levels.assign(faces.size(), 0);
  const int width = size.width();
  const int height = size.height();
  DepthPicture depths(width, height);
  std::vector<std::size_t> owner(depths.nearest.size(), kNone);
  for (std::size_t i = 0; i < faces.size(); ++i) {
    eachPixel(width, height, faces[i].at[0], faces[i].at[1], faces[i].at[2], [&](std::size_t pixel, double depth) {
      if (depth < depths.nearest[pixel]) {
        depths.nearest[pixel] = depth;
        owner[pixel] = i;
      }
    });
  }
  for (const std::size_t face : owner) {
    if (face != kNone) {
      order.drawn[face] = 1;
    }
  }
  // Those between the pixels' middles, a hole where a page is enlarged without
  // them: by the middle and the sides' middles. One is a chain at the pixel its
  // own middle is in.
  std::vector<std::size_t> smallAt(depths.nearest.size(), kNone);
  std::vector<std::size_t> nextSmall(faces.size(), kNone);
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (order.drawn[i] != 0) {
      continue;
    }
    const std::array<Place, 3>& at = faces[i].at;
    const auto seen = [&](const Place& place) {
      return place[0] >= 0.0 && place[0] <= width && place[1] >= 0.0 && place[1] <= height &&
             depths.seen(place[0], place[1], place[2], slack);
    };
    const Place middle = {(at[0][0] + at[1][0] + at[2][0]) / 3.0, (at[0][1] + at[1][1] + at[2][1]) / 3.0,
                          middleDepth(faces[i])};
    const bool own = seen(middle);
    if (!own && !seen(middleOf(at[0], at[1])) && !seen(middleOf(at[1], at[2])) && !seen(middleOf(at[2], at[0]))) {
      continue;
    }
    order.drawn[i] = 1;
    if (own) {
      const std::size_t pixel = depths.pixelAt(middle[0], middle[1]);
      nextSmall[i] = smallAt[pixel];
      smallAt[pixel] = i;
    }
  }
  // Pairs: the first is painted before the second.
  std::vector<std::pair<std::size_t, std::size_t>> pairs;
  const double same = slack * 1e-3; // on both sides of a common edge
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (order.drawn[i] == 0) {
      continue;
    }
    std::size_t before = kNone; // the pair said last
    eachPixel(width, height, faces[i].at[0], faces[i].at[1], faces[i].at[2], [&](std::size_t pixel, double depth) {
      const std::size_t over = owner[pixel];
      if (over != i && over != before && depth > depths.nearest[pixel] + same) {
        pairs.emplace_back(i, over);
        before = over;
      }
      for (std::size_t small = smallAt[pixel]; small != kNone; small = nextSmall[small]) {
        if (small != i && depth > middleDepth(faces[small]) + slack) {
          pairs.emplace_back(i, small);
        }
      }
    });
  }
  std::sort(pairs.begin(), pairs.end());
  pairs.erase(std::unique(pairs.begin(), pairs.end()), pairs.end());
  std::vector<std::size_t> starts(faces.size() + 1, 0); // each face's first pair
  std::vector<std::size_t> under(faces.size(), 0);      // how many are still to be painted before it
  for (const auto& [first, second] : pairs) {
    ++starts[first + 1];
    ++under[second];
  }
  std::partial_sum(starts.begin(), starts.end(), starts.begin());
  std::queue<std::size_t> ready;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (order.drawn[i] != 0 && under[i] == 0) {
      ready.push(i);
    }
  }
  std::vector<char> done(faces.size(), 0);
  while (!ready.empty()) {
    const std::size_t i = ready.front();
    ready.pop();
    done[i] = 1;
    for (std::size_t k = starts[i]; k < starts[i + 1]; ++k) {
      const std::size_t over = pairs[k].second;
      order.levels[over] = std::max(order.levels[over], order.levels[i] + 1);
      if (--under[over] == 0) {
        ready.push(over);
      }
    }
  }
  // What is left is a ring, or over one: the latter are taken off from the top.
  std::vector<std::size_t> above(faces.size(), 0);
  std::vector<std::vector<std::size_t>> below(faces.size());
  for (const auto& [first, second] : pairs) {
    if (done[first] == 0 && done[second] == 0) {
      ++above[first];
      below[second].push_back(first);
    }
  }
  std::vector<char> loose = done;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (order.drawn[i] != 0 && done[i] == 0 && above[i] == 0) {
      loose[i] = 1;
      ready.push(i);
    }
  }
  while (!ready.empty()) {
    const std::size_t i = ready.front();
    ready.pop();
    for (const std::size_t lower : below[i]) {
      if (--above[lower] == 0) {
        loose[lower] = 1;
        ready.push(lower);
      }
    }
  }
  std::vector<std::size_t> left;
  std::size_t top = 0;
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (order.drawn[i] == 0) {
      continue;
    }
    if (done[i] != 0) {
      top = std::max(top, order.levels[i] + 1);
    } else {
      left.push_back(i);
      if (loose[i] == 0) {
        order.tangled.push_back(i);
      }
    }
  }
  // Until they are cut: the farther ones first.
  std::stable_sort(left.begin(), left.end(), [&faces](std::size_t a, std::size_t b) {
    return middleDepth(faces[a]) > middleDepth(faces[b]);
  });
  for (const std::size_t i : left) {
    order.levels[i] = top++;
  }
  return order;
}

} // namespace

std::vector<FacePatch> visibleFaces(const std::vector<double>& places, const std::vector<int>& triangles,
                                    const std::vector<QColor>& colors, const QSize& size, double slack) {
  if (size.isEmpty()) {
    return {};
  }
  std::vector<Face> faces;
  for (std::size_t t = 0; t + 2 < triangles.size(); t += 3) {
    Face face;
    bool whole = true;
    for (std::size_t k = 0; k < 3 && whole; ++k) {
      const int vertex = triangles[t + k];
      whole = knownPlace(places, vertex) && static_cast<std::size_t>(vertex) < colors.size();
      if (whole) {
        const QColor& color = colors[static_cast<std::size_t>(vertex)];
        face.at[k] = placeOf(places, vertex);
        face.colors[k] = {255.0 * color.redF(), 255.0 * color.greenF(), 255.0 * color.blueF()};
      }
    }
    if (whole) {
      faces.push_back(face);
    }
  }
  FaceOrder order = orderOf(faces, size, slack);
  for (int round = 0; round < kFaceRounds && !order.tangled.empty(); ++round) {
    std::vector<char> cut(faces.size(), 0);
    bool any = false;
    for (const std::size_t i : order.tangled) {
      if (longestSide(faces[i]) > kSmallestCut) {
        cut[i] = 1;
        any = true;
      }
    }
    if (!any || faces.size() + 3 * order.tangled.size() > kMostFaces) {
      break; // smaller than a pixel: as near as a picture tells
    }
    std::vector<Face> next;
    next.reserve(faces.size() + 3 * order.tangled.size());
    for (std::size_t i = 0; i < faces.size(); ++i) {
      if (cut[i] != 0) {
        const std::array<Face, 4> parts = cutInFour(faces[i]);
        next.insert(next.end(), parts.begin(), parts.end());
      } else if (order.drawn[i] != 0) {
        next.push_back(faces[i]);
      }
    }
    faces = std::move(next);
    order = orderOf(faces, size, slack);
  }
  PatchBook book(size);
  for (std::size_t i = 0; i < faces.size(); ++i) {
    if (order.drawn[i] != 0) {
      book.add(order.levels[i], faces[i]);
    }
  }
  return book.patches();
}

QImage whatDiffers(const QImage& whole, const QImage& without) {
  if (whole.isNull() || whole.size() != without.size()) {
    return QImage();
  }
  const QImage one = whole.convertToFormat(QImage::Format_RGB32);
  const QImage other = without.convertToFormat(QImage::Format_RGB32);
  QImage image(whole.size(), QImage::Format_ARGB32);
  image.fill(Qt::transparent);
  bool any = false;
  for (int y = 0; y < one.height(); ++y) {
    const auto* a = reinterpret_cast<const QRgb*>(one.constScanLine(y));
    const auto* b = reinterpret_cast<const QRgb*>(other.constScanLine(y));
    auto* out = reinterpret_cast<QRgb*>(image.scanLine(y));
    for (int x = 0; x < one.width(); ++x) {
      const int apart = std::max({std::abs(qRed(a[x]) - qRed(b[x])), std::abs(qGreen(a[x]) - qGreen(b[x])),
                                  std::abs(qBlue(a[x]) - qBlue(b[x]))});
      if (apart > 2) {
        out[x] = qRgb(qRed(a[x]), qGreen(a[x]), qBlue(a[x]));
        any = true;
      }
    }
  }
  return any ? image : QImage();
}

// ---------------------------------------------------------------------------
// The picture

QFont pictureFont(const QFont& font) {
  QFont sized = font;
  sized.setPixelSize(std::max(1, QFontInfo(font).pixelSize()));
  return sized;
}

QImage pixelPicture(const ReportPicture& picture) {
  QImage image = picture.image.convertToFormat(QImage::Format_RGB32);
  if (image.isNull()) {
    return image;
  }
  QPainter painter(&image);
  painter.setRenderHint(QPainter::Antialiasing);
  drawOver(painter, picture, ratioOf(picture));
  painter.end();
  return image;
}

QSize reportPictureSize(const QSize& view) {
  constexpr double kLonger = 1200.0;
  constexpr double kShorter = 300.0;
  if (view.isEmpty()) {
    return QSize(1200, 800);
  }
  const double width = view.width();
  const double height = view.height();
  const double scale = std::max(kLonger / std::max(width, height), kShorter / std::min(width, height));
  return QSize(static_cast<int>(std::lround(width * scale)), static_cast<int>(std::lround(height * scale)));
}

void drawPicture(QPainter& painter, const QRectF& target, const ReportPicture& picture, double smallest) {
  const QSizeF size(picture.surface.size());
  if (size.isEmpty() || target.isEmpty()) {
    return;
  }
  const double scale = target.width() / size.width();
  const double own = ratioOf(picture);
  const double text = std::max(1, picture.font.pixelSize()) * own * scale;
  painter.save();
  painter.setClipRect(target, Qt::IntersectClip);
  painter.translate(target.topLeft());
  painter.scale(scale, target.height() / size.height());
  drawVector(painter, picture, own * std::clamp(smallest / text, 1.0, kLargestText));
  painter.restore();
}

QString writePicturePdf(const ReportPicture& picture, const QString& path, const QString& title) {
  return writePdf(path, title, QSizeF(picture.surface.size()),
                  [&picture](QPainter& painter) { drawFile(painter, picture); });
}

QString writePictureSvg(const ReportPicture& picture, const QString& path, const QString& title) {
  return writeSvg(path, title, picture.surface.size(), [&picture](QPainter& painter) { drawFile(painter, picture); });
}

bool hasOwnBar(const ReportPicture& picture) { return picture.separateBar && picture.legend.has_value(); }

int barValues(const ReportPicture& picture) { return static_cast<int>(ownBar(picture).look.ticks.size()); }

QString writeBarPdf(const ReportPicture& picture, const QString& path, const QString& title) {
  const OwnBar bar = ownBar(picture);
  return writePdf(path, title, QSizeF(bar.pixels), [&bar](QPainter& painter) { drawOwnBar(painter, bar); });
}

QString writeBarSvg(const ReportPicture& picture, const QString& path, const QString& title) {
  const OwnBar bar = ownBar(picture);
  return writeSvg(path, title, bar.pixels, [&bar](QPainter& painter) { drawOwnBar(painter, bar); });
}

// ---------------------------------------------------------------------------
// The value table

std::vector<std::pair<QString, QString>> reportValues(const ResultsMesh& mesh) {
  std::vector<std::pair<QString, QString>> values;
  if (!mesh.hasScale() || mesh.oneColor) {
    return values;
  }
  // Show Mesh without Color by Quality: one color, which stands for no value.
  const bool same = std::all_of(mesh.values.begin(), mesh.values.end(),
                                [&mesh](float value) { return value == mesh.values.front(); });
  if (mesh.quantity == QLatin1String("element_quality") && same) {
    return values;
  }
  values.emplace_back(QCoreApplication::translate("SimulationReport", "Lowest"), mesh.valueText(mesh.min));
  values.emplace_back(QCoreApplication::translate("SimulationReport", "Highest"), mesh.valueText(mesh.max));
  // Those the picture does not show.
  const bool cut = mesh.cutTriangles > 0;
  for (const ResultsMarker& marker : mesh.markers) {
    if (marker.kind == ResultsMarker::Kind::HiddenLowest) {
      values.emplace_back(cut ? QCoreApplication::translate("SimulationReport", "Lowest not shown")
                              : QCoreApplication::translate("SimulationReport", "Lowest inside"),
                          mesh.valueText(marker.value));
    } else if (marker.kind == ResultsMarker::Kind::HiddenHighest) {
      values.emplace_back(cut ? QCoreApplication::translate("SimulationReport", "Highest not shown")
                              : QCoreApplication::translate("SimulationReport", "Highest inside"),
                          mesh.valueText(marker.value));
    }
  }
  for (const ResultsProbe& probe : mesh.probes) {
    QString value;
    if (probe.notReached) {
      value = QCoreApplication::translate("SimulationReport", "not reached");
    } else if (probe.unknown) {
      value = QCoreApplication::translate("SimulationReport", "no value");
    } else if (!probe.hasValue) {
      value = QCoreApplication::translate("SimulationReport", "outside the bodies");
    } else {
      value = mesh.valueText(probe.value);
    }
    values.emplace_back(probe.name, value);
  }
  return values;
}

} // namespace mitcad::simulate
