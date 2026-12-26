// SPDX-License-Identifier: MIT
// A picture of the results for a study's report: see ReportPicture.hpp.
#include "ReportPicture.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>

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

namespace mitcad::simulate {
namespace {

const char* const kMeshEdges = "simulate/report/meshEdges";
const char* const kColorBar = "simulate/report/colorBar";
const char* const kMinMax = "simulate/report/minMax";
const char* const kValueTable = "simulate/report/valueTable";
const char* const kCorner = "simulate/report/barCorner";
const char* const kBarSize = "simulate/report/barSize";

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

// The width inside the card's padding.
qreal legendWidth(const LegendLook& look) {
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

// The labels' cards and marks, then the color bar's card over them.
void drawOver(QPainter& painter, const ReportPicture& picture) {
  const double ratio = picture.ratio > 0.0 ? picture.ratio : 1.0;
  const QRectF whole(0.0, 0.0, picture.image.width() / ratio, picture.image.height() / ratio);
  painter.save();
  painter.scale(ratio, ratio);
  // The color bar in its corner, never larger than the picture.
  QRectF bar;
  double scale = 1.0;
  if (picture.legend) {
    const QSizeF size = legendSize(*picture.legend);
    scale = std::min({picture.barScale, (whole.width() - 2.0 * kMargin) / size.width(),
                      (whole.height() - 2.0 * kMargin) / size.height()});
    if (scale > 0.0) {
      const QSizeF drawn = size * scale;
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
    drawLegend(painter, QPointF(0.0, 0.0), *picture.legend);
  }
  painter.restore();
}

// The picture with its lines as drawings, a unit of the painter a pixel.
void drawVector(QPainter& painter, const ReportPicture& picture) {
  painter.setRenderHint(QPainter::Antialiasing);
  // A PDF would hold the surface with a photo's losses otherwise.
  painter.setRenderHint(QPainter::LosslessImageRendering);
  painter.drawImage(QRectF(QPointF(0.0, 0.0), QSizeF(picture.surface.size())), picture.surface);
  if (!picture.lines.empty()) {
    // One path: a line each would make the file many times larger.
    QPainterPath path;
    for (const QLineF& line : picture.lines) {
      path.moveTo(line.p1());
      path.lineTo(line.p2());
    }
    painter.setBrush(Qt::NoBrush);
    painter.setPen(QPen(picture.lineColor, 1.0, Qt::SolidLine, Qt::RoundCap));
    painter.drawPath(path);
  }
  drawOver(painter, picture);
}

QString notWritten() { return QCoreApplication::translate("SimulationReport", "the file cannot be written"); }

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
    parts << QStringLiteral("color bar %1 %2%").arg(barCornerKey(corner)).arg(barSize);
  }
  if (minMax) {
    parts << QStringLiteral("min and max");
  }
  if (valueTable) {
    parts << QStringLiteral("value table");
  }
  return parts.isEmpty() ? QStringLiteral("the shape alone") : parts.join(QStringLiteral(", "));
}

ReportInclude reportInclude(bool edges, bool marks) {
  const QSettings settings;
  ReportInclude include;
  include.meshEdges = settings.value(QLatin1String(kMeshEdges), edges).toBool();
  include.colorBar = settings.value(QLatin1String(kColorBar), true).toBool();
  include.minMax = settings.value(QLatin1String(kMinMax), marks).toBool();
  include.valueTable = settings.value(QLatin1String(kValueTable), false).toBool();
  include.corner = barCornerOf(settings.value(QLatin1String(kCorner)).toString());
  include.barSize = std::clamp(settings.value(QLatin1String(kBarSize), 100).toInt(), kSmallestBar, kLargestBar);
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
}

// ---------------------------------------------------------------------------
// The color bar's card

std::vector<ScaleTick> scaleTicks(const ResultsMesh& mesh) {
  std::vector<ScaleTick> ticks;
  const double low = mesh.colorMin();
  const double high = mesh.colorMax();
  if (!mesh.hasScale() || !(high > low) || !std::isfinite(low) || !std::isfinite(high)) {
    return ticks;
  }
  const bool logs = mesh.logarithmic && low > 0.0;
  const int count = mesh.bands >= 2 ? mesh.bands : kSmoothTicks;
  for (int k = 0; k < count; ++k) {
    ScaleTick tick;
    tick.at = mesh.bands >= 2 ? (k + 0.5) / count : (k + 1.0) / (count + 1.0);
    const double value = logs ? std::pow(10.0, std::log10(low) + tick.at * (std::log10(high) - std::log10(low)))
                              : low + tick.at * (high - low);
    // A zero that is only a rounding from it.
    const double shown = std::abs(value) < (high - low) * 1e-9 ? 0.0 : value;
    tick.text = mesh.unit == QLatin1String("cycles") ? cyclesText(shown) : QString::number(shown, 'g', 3);
    ticks.push_back(tick);
  }
  return ticks;
}

QSizeF legendSize(const LegendLook& look) {
  const qreal line = QFontMetrics(look.font).height();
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
  const qreal width = card.width() - 2.0 * kPadding;
  const qreal left = card.left() + kPadding;
  qreal row = card.top() + kPadding;
  painter.setFont(bold);
  painter.setPen(palette.color(QPalette::WindowText));
  painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.title);
  row += line + 3.0;
  // The scale from the lowest value to the highest, as the surface has it.
  const QRectF bar(left, row, width, look.hasScale ? kBarHeight : 0.0);
  painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
  if (look.bands >= 2) {
    // Banded colors (mitcad#5178): a flat block per band.
    const qreal step = bar.width() / look.bands;
    painter.setPen(Qt::NoPen);
    for (int band = 0; band < look.bands; ++band) {
      const double t = (band + 0.5) / look.bands;
      painter.setBrush(scaleColor(t, look.stops));
      painter.drawRect(QRectF(bar.left() + band * step, bar.top(), step, bar.height()));
    }
    painter.setPen(QPen(palette.color(QPalette::Mid), 1.0));
    painter.setBrush(Qt::NoBrush);
  } else if (look.stops.size() > 1) {
    QLinearGradient gradient(bar.topLeft(), bar.topRight());
    for (std::size_t k = 0; k < look.stops.size(); ++k) {
      gradient.setColorAt(static_cast<qreal>(k) / static_cast<qreal>(look.stops.size() - 1), look.stops[k]);
    }
    painter.setBrush(gradient);
  }
  painter.setFont(look.font);
  // The line written last; the zones' and the scene's go under it.
  row -= line;
  if (look.hasScale) {
    painter.drawRect(bar);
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
    painter.drawText(QRectF(left, row, width, line), Qt::AlignLeft | Qt::AlignVCenter, text.low);
    painter.drawText(QRectF(left, row, width, line), Qt::AlignRight | Qt::AlignVCenter, text.high);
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

std::vector<QLineF> visibleLines(const std::vector<double>& places, const std::vector<int>& triangles,
                                 const std::vector<int>& lines, const QSize& size, double slack) {
  std::vector<QLineF> visible;
  const int width = size.width();
  const int height = size.height();
  if (width <= 0 || height <= 0) {
    return visible;
  }
  constexpr double kFar = std::numeric_limits<double>::infinity();
  const std::size_t count = places.size() / 3;
  const auto known = [&places, count](int vertex) {
    if (vertex < 0 || static_cast<std::size_t>(vertex) >= count) {
      return false;
    }
    const double* p = &places[static_cast<std::size_t>(vertex) * 3];
    return std::isfinite(p[0]) && std::isfinite(p[1]) && std::isfinite(p[2]);
  };
  // The nearest surface's depth at each pixel's middle.
  std::vector<double> nearest(static_cast<std::size_t>(width) * static_cast<std::size_t>(height), kFar);
  const auto pixel = [width](int x, int y) {
    return static_cast<std::size_t>(y) * static_cast<std::size_t>(width) + static_cast<std::size_t>(x);
  };
  // The pixels whose middles lie from `low` to `high`, within 0 to `end`.
  const auto first = [](double low, int end) {
    return static_cast<int>(std::ceil(std::clamp(low - 0.5, 0.0, static_cast<double>(end))));
  };
  const auto last = [](double high, int end) {
    return static_cast<int>(std::floor(std::clamp(high - 0.5, -1.0, static_cast<double>(end - 1))));
  };
  for (std::size_t t = 0; t + 2 < triangles.size(); t += 3) {
    if (!known(triangles[t]) || !known(triangles[t + 1]) || !known(triangles[t + 2])) {
      continue;
    }
    const double* a = &places[static_cast<std::size_t>(triangles[t]) * 3];
    const double* b = &places[static_cast<std::size_t>(triangles[t + 1]) * 3];
    const double* c = &places[static_cast<std::size_t>(triangles[t + 2]) * 3];
    const double area = (b[0] - a[0]) * (c[1] - a[1]) - (c[0] - a[0]) * (b[1] - a[1]);
    if (std::abs(area) < 1e-12) {
      continue; // seen from its edge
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
        double& depth = nearest[pixel(x, y)];
        depth = std::min(depth, a[2] + wb * (b[2] - a[2]) + wc * (c[2] - a[2]));
      }
    }
  }
  // A place of a line is seen when no surface lies before it there. The
  // farthest of the pixels around it, since the line's own surface slopes from
  // pixel to pixel; those without a surface say nothing.
  const auto seen = [&](double x, double y, double depth) {
    const int column = std::clamp(static_cast<int>(std::floor(x)), 0, width - 1);
    const int line = std::clamp(static_cast<int>(std::floor(y)), 0, height - 1);
    double behind = -kFar;
    for (int v = std::max(0, line - 1); v <= std::min(height - 1, line + 1); ++v) {
      for (int u = std::max(0, column - 1); u <= std::min(width - 1, column + 1); ++u) {
        const double there = nearest[pixel(u, v)];
        if (std::isfinite(there)) {
          behind = std::max(behind, there);
        }
      }
    }
    return behind == -kFar || depth <= behind + slack;
  };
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
  drawOver(painter, picture);
  painter.end();
  return image;
}

QString writePicturePdf(const ReportPicture& picture, const QString& path, const QString& title) {
  QSaveFile file(path);
  if (picture.surface.isNull() || !file.open(QIODevice::WriteOnly)) {
    return picture.surface.isNull() ? notWritten() : file.errorString();
  }
  {
    constexpr int kResolution = 1200;
    QPdfWriter writer(&file);
    writer.setCreator(QStringLiteral("MitCad"));
    writer.setTitle(title);
    writer.setResolution(kResolution);
    const QSizeF points = QSizeF(picture.surface.size()) * 72.0 / kPagePixels;
    writer.setPageLayout(QPageLayout(QPageSize(points, QPageSize::Point, QString(), QPageSize::ExactMatch),
                                     QPageLayout::Portrait, QMarginsF()));
    QPainter painter;
    if (!painter.begin(&writer)) {
      file.cancelWriting();
      return notWritten();
    }
    painter.scale(static_cast<double>(kResolution) / kPagePixels, static_cast<double>(kResolution) / kPagePixels);
    drawVector(painter, picture);
    if (!painter.end()) {
      file.cancelWriting();
      return notWritten();
    }
  }
  return file.commit() ? QString() : file.errorString();
}

QString writePictureSvg(const ReportPicture& picture, const QString& path, const QString& title) {
  QSaveFile file(path);
  if (picture.surface.isNull() || !file.open(QIODevice::WriteOnly)) {
    return picture.surface.isNull() ? notWritten() : file.errorString();
  }
  {
    QSvgGenerator generator;
    generator.setOutputDevice(&file);
    generator.setResolution(kPagePixels);
    generator.setSize(picture.surface.size());
    generator.setViewBox(QRect(QPoint(0, 0), picture.surface.size()));
    generator.setTitle(title);
    QPainter painter;
    if (!painter.begin(&generator)) {
      file.cancelWriting();
      return notWritten();
    }
    drawVector(painter, picture);
    if (!painter.end()) {
      file.cancelWriting();
      return notWritten();
    }
  }
  return file.commit() ? QString() : file.errorString();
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
