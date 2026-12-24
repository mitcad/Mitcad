// SPDX-License-Identifier: MIT
#include "DraftingTiles.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QBrush>
#include <QFont>
#include <QFontMetricsF>
#include <QJsonValue>
#include <QLinearGradient>
#include <QPainter>
#include <QPen>
#include <QPolygonF>
#include <QRadialGradient>
#include <QSet>
#include <QSizeF>
#include <QTransform>
#include <QtMath>

namespace mitcad::drawings {
namespace {

// A flat [x0, y0, x1, y1, …] list as a path's open polyline (closed when
// `closed`).
void addPolyline(QPainterPath& path, const QJsonArray& flat, bool closed) {
  const int n = static_cast<int>(flat.size()) / 2;
  if (n < 2) {
    return;
  }
  path.moveTo(flat.at(0).toDouble(), flat.at(1).toDouble());
  for (int i = 1; i < n; ++i) {
    path.lineTo(flat.at(2 * i).toDouble(), flat.at(2 * i + 1).toDouble());
  }
  if (closed) {
    path.closeSubpath();
  }
}

std::optional<QColor> colorOf(const QJsonValue& value) {
  if (!value.isString()) {
    return std::nullopt;
  }
  const QColor color(value.toString());
  if (!color.isValid()) {
    return std::nullopt;
  }
  return color;
}

std::optional<QRectF> rectOf(const QJsonValue& value) {
  const QJsonObject rect = value.toObject();
  const QJsonArray min = rect.value(QStringLiteral("min")).toArray();
  const QJsonArray max = rect.value(QStringLiteral("max")).toArray();
  if (min.size() < 2 || max.size() < 2) {
    return std::nullopt;
  }
  return QRectF(QPointF(min.at(0).toDouble(), min.at(1).toDouble()),
                QPointF(max.at(0).toDouble(), max.at(1).toDouble()))
      .normalized();
}

DraftingFontResolver& fontResolver() {
  static DraftingFontResolver resolver;
  return resolver;
}

// The resolver's fonts by name, asked once each (texts are painted on the
// GUI thread only).
QHash<QString, std::optional<QFont>>& resolvedFonts() {
  static QHash<QString, std::optional<QFont>> fonts;
  return fonts;
}

// The font a run is painted in, at 64 pixels: its style's, bold and
// italic as the run is.
QFont runFont(const DraftingText& text) {
  QFont font;
  if (!text.font.isEmpty() && fontResolver()) {
    auto& fonts = resolvedFonts();
    auto found = fonts.constFind(text.font);
    if (found == fonts.constEnd()) {
      found = fonts.insert(text.font, fontResolver()(text.font));
    }
    if (found.value()) {
      font = *found.value();
    }
  }
  font.setPixelSize(64);
  if (text.bold) {
    font.setBold(true);
  }
  if (text.italic) {
    font.setItalic(true);
  }
  return font;
}

// A text along its baseline: the font's cap height scaled to the text's
// height, stretched to its width, slanted and mirrored as its style is.
// Not painted when it lies wholly outside `visible` (unless that is
// empty).
void paintText(QPainter& painter, const QTransform& toDevice, const DraftingText& text, const QColor& color,
               const QRectF& visible) {
  if (text.text.isEmpty() || !(text.height > 0.0)) {
    return;
  }
  // The text's own frame: x along the baseline, y up, one unit one unit
  // of the space; the painter's y goes down, so the frame's y is turned.
  QTransform frame;
  frame.translate(text.at.x(), text.at.y());
  frame.rotateRadians(text.rotation);
  const QTransform toText = frame * toDevice;
  if (!visible.isEmpty()) {
    // Its box about its start, either way along and across its baseline
    // (mirrored), grown by its height and slant on each side (mitcad#5321):
    // a long text's runs off the screen cost no font work.
    const double h = text.height;
    const double w = text.width > 0.0 ? text.width : h * static_cast<double>(text.text.size());
    const double slant =
        std::isfinite(text.oblique) ? std::abs(std::tan(std::clamp(text.oblique, -1.5, 1.5))) : 0.0;
    const double grow = h * (1.0 + slant);
    const QRectF around(QPointF(-w - grow, -h - grow), QPointF(w + grow, h + grow));
    if (!toText.mapRect(around).intersects(visible)) {
      return;
    }
  }
  // How large a unit of the space is on the device.
  const QPointF a = toText.map(QPointF(0.0, 0.0));
  const QPointF b = toText.map(QPointF(0.0, text.height));
  const double pixels = std::hypot(b.x() - a.x(), b.y() - a.y());
  if (pixels < 2.0) {
    return; // too small to read: no text, as the query leaves out a dot
  }
  // Mirrored about its start: 2 along the baseline, 4 across it.
  const QTransform mirrored = QTransform::fromScale((text.mirror & 2) != 0 ? -1.0 : 1.0,
                                                    (text.mirror & 4) != 0 ? -1.0 : 1.0) *
                              toText;
  const QFont font = runFont(text);
  const QFontMetricsF metrics(font);
  const double capital = std::max(1.0, metrics.capHeight());
  const double natural = std::max(1.0, metrics.horizontalAdvance(text.text));
  const double sy = text.height / capital;
  const double sx = text.width > 0.0 ? text.width / natural : sy;
  // The slant: x moves by tan(oblique) of the height above the baseline.
  const double slant = std::isfinite(text.oblique) ? std::tan(std::clamp(text.oblique, -1.5, 1.5)) : 0.0;
  const QTransform sheared(1.0, 0.0, slant, 1.0, 0.0, 0.0);
  painter.save();
  // Within the clip boundaries of the clipped references (mitcad#5215).
  for (const QPainterPath& clip : text.clips) {
    painter.setClipPath(toDevice.map(clip), Qt::IntersectClip);
  }
  // On what the painter's own transform already does (a device's scale).
  painter.setTransform(QTransform::fromScale(sx, -sy) * sheared * mirrored, true);
  painter.setFont(font);
  painter.setPen(color);
  painter.drawText(QPointF(0.0, 0.0), text.text);
  painter.restore();
}

// A gradient's brush on the device: its colors laid out over the box of
// its area there, along its direction (mitcad#4746). The kinds after the
// DXF names: linear from the first color to the last; cylinder the last
// in the middle, the first at both sides; spherical the last at the
// middle, the first around; hemispherical so from one side; curved
// linear but bent towards the last; `inv…` each with the colors swapped.
QBrush gradientBrush(const DraftingGradient& gradient, const QRectF& box, const QTransform& toDevice,
                     const QColor& ink, int alpha) {
  QColor first = gradient.colors.isEmpty() ? ink : gradient.colors.first().value_or(ink);
  QColor last = gradient.colors.size() < 2 ? first : gradient.colors.last().value_or(ink);
  first.setAlpha(alpha);
  last.setAlpha(alpha);
  QString kind = gradient.kind.toLower();
  if (kind.startsWith(QLatin1String("inv"))) {
    kind = kind.mid(3);
    std::swap(first, last);
  }
  // The direction on the device (its y down), and half the box's extent
  // along it.
  const QPointF origin = toDevice.map(QPointF(0.0, 0.0));
  QPointF along = toDevice.map(QPointF(std::cos(gradient.angle), std::sin(gradient.angle))) - origin;
  const double length = std::hypot(along.x(), along.y());
  along = length > 0.0 ? along / length : QPointF(1.0, 0.0);
  const double half =
      std::max(0.5, 0.5 * (std::abs(along.x()) * box.width() + std::abs(along.y()) * box.height()));
  const double shift = std::clamp(gradient.shift, 0.0, 1.0);
  const QPointF middle = box.center() + along * (shift * half);
  if (kind == QLatin1String("spherical") || kind == QLatin1String("hemispherical")) {
    const QPointF center = kind == QLatin1String("hemispherical") ? middle - along * half : middle;
    const double radius = kind == QLatin1String("hemispherical") ? 2.0 * half : half;
    QRadialGradient radial(center, std::max(1.0, radius));
    radial.setColorAt(0.0, last);
    radial.setColorAt(1.0, first);
    return QBrush(radial);
  }
  QLinearGradient linear(middle - along * half, middle + along * half);
  if (kind == QLatin1String("cylinder")) {
    linear.setColorAt(0.0, first);
    linear.setColorAt(0.5, last);
    linear.setColorAt(1.0, first);
  } else if (kind == QLatin1String("curved")) {
    linear.setColorAt(0.0, first);
    linear.setColorAt(0.3, last);
    linear.setColorAt(1.0, last);
  } else {
    linear.setColorAt(0.0, first);
    linear.setColorAt(1.0, last);
  }
  return QBrush(linear);
}

} // namespace

void setDraftingFontResolver(DraftingFontResolver resolver) {
  fontResolver() = std::move(resolver);
  resolvedFonts().clear();
}

namespace {

DraftingImagePainter& imagePainter() {
  static DraftingImagePainter painter;
  return painter;
}

QPointF pairOf(const QJsonValue& value) {
  const QJsonArray p = value.toArray();
  if (p.size() < 2) {
    return {};
  }
  return {p.at(0).toDouble(), p.at(1).toDouble()};
}

} // namespace

void setDraftingImagePainter(DraftingImagePainter painter) { imagePainter() = std::move(painter); }

DraftingImage parseDraftingImage(const QJsonObject& image) {
  DraftingImage out;
  out.file = image.value(QStringLiteral("file")).toString();
  out.found = image.value(QStringLiteral("found")).toString();
  out.definition = image.value(QStringLiteral("definition")).toString();
  out.at = pairOf(image.value(QStringLiteral("at")));
  out.u = pairOf(image.value(QStringLiteral("u")));
  out.v = pairOf(image.value(QStringLiteral("v")));
  const QPointF pixels = pairOf(image.value(QStringLiteral("pixels")));
  out.pixels = QSizeF(pixels.x(), pixels.y());
  const QJsonArray clip = image.value(QStringLiteral("clip")).toArray();
  for (int i = 0; i + 1 < clip.size(); i += 2) {
    out.clip.append(QPointF(clip.at(i).toDouble(), clip.at(i + 1).toDouble()));
  }
  out.inverted = image.value(QStringLiteral("inverted")).toBool();
  out.brightness = std::clamp(image.value(QStringLiteral("brightness")).toInt(50), 0, 100);
  out.contrast = std::clamp(image.value(QStringLiteral("contrast")).toInt(50), 0, 100);
  out.fade = std::clamp(image.value(QStringLiteral("fade")).toInt(0), 0, 100);
  out.transparent = image.value(QStringLiteral("transparent")).toBool();
  // A PDF page's clip of its image (mitcad#5319).
  out.pageClip.setFillRule(Qt::OddEvenFill);
  for (const QJsonValue& ring : image.value(QStringLiteral("page_clip")).toArray()) {
    addPolyline(out.pageClip, ring.toArray(), true);
  }
  return out;
}

DraftingTile parseDraftingTile(const QJsonObject& tile) {
  DraftingTile parsed;
  parsed.token = tile.value(QStringLiteral("token")).toString();
  parsed.entities = tile.value(QStringLiteral("entities")).toInt();
  const QJsonArray groups = tile.value(QStringLiteral("groups")).toArray();
  parsed.pens.reserve(groups.size());
  for (const QJsonValue& g : groups) {
    const QJsonObject group = g.toObject();
    DraftingPen pen;
    pen.color = colorOf(group.value(QStringLiteral("color")));
    pen.weight = group.value(QStringLiteral("weight")).toDouble(0.0);
    pen.alpha = std::clamp(group.value(QStringLiteral("alpha")).toInt(255), 0, 255);
    for (const QJsonValue& line : group.value(QStringLiteral("lines")).toArray()) {
      addPolyline(pen.lines, line.toArray(), false);
      ++pen.lineCount;
    }
    pen.fills.setFillRule(Qt::OddEvenFill);
    for (const QJsonValue& fill : group.value(QStringLiteral("fills")).toArray()) {
      for (const QJsonValue& ring : fill.toArray()) {
        addPolyline(pen.fills, ring.toArray(), true);
      }
    }
    pen.bands.setFillRule(Qt::WindingFill);
    for (const QJsonValue& band : group.value(QStringLiteral("bands")).toArray()) {
      for (const QJsonValue& ring : band.toArray()) {
        addPolyline(pen.bands, ring.toArray(), true);
      }
    }
    for (const QJsonValue& wipeout : group.value(QStringLiteral("wipeouts")).toArray()) {
      addPolyline(pen.wipeouts, wipeout.toArray(), true);
    }
    for (const QJsonValue& item : group.value(QStringLiteral("gradients")).toArray()) {
      const QJsonObject fill = item.toObject();
      DraftingGradient gradient;
      gradient.area.setFillRule(Qt::OddEvenFill);
      for (const QJsonValue& ring : fill.value(QStringLiteral("rings")).toArray()) {
        addPolyline(gradient.area, ring.toArray(), true);
      }
      gradient.kind = fill.value(QStringLiteral("kind")).toString(QStringLiteral("linear"));
      gradient.angle = fill.value(QStringLiteral("angle")).toDouble(0.0);
      gradient.shift = fill.value(QStringLiteral("shift")).toDouble(0.0);
      for (const QJsonValue& color : fill.value(QStringLiteral("colors")).toArray()) {
        gradient.colors.append(colorOf(color));
      }
      pen.gradients.append(std::move(gradient));
    }
    const QJsonArray dots = group.value(QStringLiteral("dots")).toArray();
    for (int i = 0; i + 1 < dots.size(); i += 2) {
      pen.dots.append(QPointF(dots.at(i).toDouble(), dots.at(i + 1).toDouble()));
    }
    for (const QJsonValue& t : group.value(QStringLiteral("texts")).toArray()) {
      const QJsonObject run = t.toObject();
      const QJsonArray at = run.value(QStringLiteral("at")).toArray();
      DraftingText text;
      text.at = QPointF(at.at(0).toDouble(), at.at(1).toDouble());
      text.height = run.value(QStringLiteral("height")).toDouble();
      text.rotation = run.value(QStringLiteral("rotation")).toDouble();
      text.width = run.value(QStringLiteral("width")).toDouble();
      text.text = run.value(QStringLiteral("text")).toString();
      text.font = run.value(QStringLiteral("font")).toString();
      text.oblique = run.value(QStringLiteral("oblique")).toDouble();
      text.mirror = run.value(QStringLiteral("mirror")).toInt();
      text.bold = run.value(QStringLiteral("bold")).toBool();
      text.italic = run.value(QStringLiteral("italic")).toBool();
      for (const QJsonValue& c : run.value(QStringLiteral("clips")).toArray()) {
        const QJsonObject clip = c.toObject();
        QPainterPath path;
        path.setFillRule(Qt::OddEvenFill);
        addPolyline(path, clip.value(QStringLiteral("ring")).toArray(), true);
        if (path.isEmpty()) {
          continue;
        }
        if (clip.value(QStringLiteral("inverted")).toBool()) {
          // What lies outside: a box round the boundary and the text.
          const double reach = 4.0 * (std::abs(text.width) + std::abs(text.height)) + 1.0;
          const QRectF around = path.boundingRect().united(QRectF(text.at, QSizeF(0.0, 0.0)));
          path.addRect(around.adjusted(-reach, -reach, reach, reach));
        }
        text.clips.append(path);
      }
      pen.texts.append(text);
    }
    for (const QJsonValue& image : group.value(QStringLiteral("images")).toArray()) {
      pen.images.append(parseDraftingImage(image.toObject()));
    }
    parsed.pens.append(std::move(pen));
  }
  return parsed;
}

QJsonArray DraftingTiles::known(const DraftingViewKey& key) const {
  QJsonArray tokens;
  if (holds(key)) {
    for (const QString& token : m_order) {
      tokens.append(token);
    }
  }
  return tokens;
}

bool DraftingTiles::take(const DraftingViewKey& key, const QJsonObject& answer, int* fresh) {
  const QString style = answer.value(QStringLiteral("style")).toString();
  if (!holds(key) || style != m_style) {
    m_tiles.clear();
    m_order.clear();
  }
  m_key = key;
  m_hasKey = true;
  m_style = style;
  const QJsonArray tiles = answer.value(QStringLiteral("tiles")).toArray();
  for (const QJsonValue& t : tiles) {
    DraftingTile tile = parseDraftingTile(t.toObject());
    const QString token = tile.token;
    m_tiles.insert(token, std::move(tile));
  }
  if (fresh != nullptr) {
    *fresh = static_cast<int>(tiles.size());
  }
  QStringList order;
  bool whole = true;
  for (const QJsonValue& c : answer.value(QStringLiteral("chunks")).toArray()) {
    const QString token = c.toString();
    order.append(token);
    whole = whole && m_tiles.contains(token);
  }
  // The tiles of chunks no longer shown go.
  const QSet<QString> kept(order.cbegin(), order.cend());
  for (auto it = m_tiles.begin(); it != m_tiles.end();) {
    if (kept.contains(it.key())) {
      ++it;
    } else {
      it = m_tiles.erase(it);
    }
  }
  m_order = order;
  m_extents = rectOf(answer.value(QStringLiteral("extents")));
  m_units = answer.value(QStringLiteral("units")).toObject();
  m_viewport = answer.value(QStringLiteral("viewport")).toObject();
  m_ucs = parseDraftingUcs(answer.value(QStringLiteral("ucs")).toObject());
  // What it draws of the space's constraints (mitcad#4753), with every
  // answer.
  m_constraints = answer.value(QStringLiteral("constraints")).toObject();
  if (!whole) {
    // A tile the answer counts on is not here: asked again from scratch.
    m_hasKey = false;
  }
  return whole;
}

void DraftingTiles::paint(QPainter& painter, const QTransform& toDevice, double pixelsPerMillimetre, const QColor& ink,
                          const QColor& background, const QRectF& visible) const {
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  for (const QString& token : m_order) {
    const auto it = m_tiles.constFind(token);
    if (it == m_tiles.cend()) {
      continue;
    }
    for (const DraftingPen& pen : it->pens) {
      QColor color = pen.color.value_or(ink);
      color.setAlpha(pen.alpha);
      // Raster images under the pen's lines (mitcad#5219).
      if (!pen.images.isEmpty() && imagePainter()) {
        for (const DraftingImage& image : pen.images) {
          imagePainter()(painter, toDevice, image);
        }
      }
      if (!pen.wipeouts.isEmpty()) {
        painter.setPen(Qt::NoPen);
        painter.setBrush(background);
        painter.drawPath(toDevice.map(pen.wipeouts));
      }
      for (const DraftingGradient& gradient : pen.gradients) {
        const QPainterPath area = toDevice.map(gradient.area);
        painter.setPen(Qt::NoPen);
        painter.setBrush(gradientBrush(gradient, area.boundingRect(), toDevice, ink, pen.alpha));
        painter.drawPath(area);
      }
      if (!pen.fills.isEmpty()) {
        painter.setPen(Qt::NoPen);
        painter.setBrush(color);
        painter.drawPath(toDevice.map(pen.fills));
      }
      if (!pen.bands.isEmpty()) {
        painter.setPen(Qt::NoPen);
        painter.setBrush(color);
        painter.drawPath(toDevice.map(pen.bands));
      }
      if (!pen.lines.isEmpty()) {
        // A weight in millimetres on the paper; the thinnest line one
        // pixel. Cosmetic: the path is mapped, not the pen.
        const double width = std::max(1.0, pen.weight * pixelsPerMillimetre);
        QPen stroke(color, width, Qt::SolidLine, Qt::FlatCap, Qt::MiterJoin);
        stroke.setCosmetic(true);
        painter.setPen(stroke);
        painter.setBrush(Qt::NoBrush);
        painter.drawPath(toDevice.map(pen.lines));
      }
      if (!pen.dots.isEmpty()) {
        QPen dot(color, 2.0, Qt::SolidLine, Qt::SquareCap);
        dot.setCosmetic(true);
        painter.setPen(dot);
        for (const QPointF& at : pen.dots) {
          painter.drawPoint(toDevice.map(at));
        }
      }
      for (const DraftingText& text : pen.texts) {
        paintText(painter, toDevice, text, color, visible);
      }
    }
  }
  painter.restore();
}

void paintDraftingText(QPainter& painter, const QTransform& toDevice, const DraftingText& text, const QColor& color,
                       const QRectF& visible) {
  paintText(painter, toDevice, text, color, visible);
}

void DraftingTiles::clear() {
  m_hasKey = false;
  m_style.clear();
  m_tiles.clear();
  m_order.clear();
  m_extents.reset();
  m_units = QJsonObject();
  m_viewport = QJsonObject();
  m_ucs = DraftingUcs();
  m_constraints = QJsonObject();
}

int DraftingTiles::entityCount() const {
  int count = 0;
  for (const DraftingTile& tile : m_tiles) {
    count += tile.entities;
  }
  return count;
}

int DraftingTiles::lineCount() const {
  int count = 0;
  for (const DraftingTile& tile : m_tiles) {
    for (const DraftingPen& pen : tile.pens) {
      count += pen.lineCount;
    }
  }
  return count;
}

QPointF DraftingUcs::fromWorld(const QPointF& point) const {
  const QPointF d = point - origin;
  const double c = std::cos(angle);
  const double s = std::sin(angle);
  return {d.x() * c + d.y() * s, -d.x() * s + d.y() * c};
}

DraftingUcs parseDraftingUcs(const QJsonObject& ucs) {
  DraftingUcs out;
  if (ucs.isEmpty()) {
    return out;
  }
  const QJsonArray origin = ucs.value(QStringLiteral("origin")).toArray();
  if (origin.size() >= 2) {
    out.origin = QPointF(origin.at(0).toDouble(), origin.at(1).toDouble());
  }
  out.angle = ucs.value(QStringLiteral("angle")).toDouble();
  out.name = ucs.value(QStringLiteral("name")).toString();
  out.world = ucs.value(QStringLiteral("world")).toBool(true);
  const QJsonObject icon = ucs.value(QStringLiteral("icon")).toObject();
  out.iconShown = icon.value(QStringLiteral("shown")).toBool(true);
  out.iconAtOrigin = icon.value(QStringLiteral("at_origin")).toBool(true);
  return out;
}

namespace {

// The icon's axes in pixels, and how far it stays from the area's edges.
constexpr double kIconAxis = 40.0;
constexpr double kIconMargin = 12.0;
// The square of the world's coordinates and the origin's cross.
constexpr double kIconMark = 6.0;
// How far past an axis's end its letter sits.
constexpr double kIconLetter = 9.0;

// A unit vector along `d`; none for a zero one.
std::optional<QPointF> unit(const QPointF& d) {
  const double length = std::hypot(d.x(), d.y());
  if (!(length > 0.0) || !std::isfinite(length)) {
    return std::nullopt;
  }
  return d / length;
}

} // namespace

std::optional<DraftingUcsIcon> draftingUcsIcon(const DraftingUcs& ucs, const QTransform& toDevice,
                                               const QRectF& area) {
  if (!ucs.iconShown || area.isEmpty()) {
    return std::nullopt;
  }
  // The axes' directions on the device (its y may go down).
  const QPointF at = toDevice.map(ucs.origin);
  const QPointF x(std::cos(ucs.angle), std::sin(ucs.angle));
  const QPointF y(-x.y(), x.x());
  const std::optional<QPointF> xDir = unit(toDevice.map(ucs.origin + x) - at);
  const std::optional<QPointF> yDir = unit(toDevice.map(ucs.origin + y) - at);
  if (!xDir || !yDir) {
    return std::nullopt;
  }
  const QPointF xArm = *xDir * kIconAxis;
  const QPointF yArm = *yDir * kIconAxis;
  // The icon's box around its corner.
  const double left = std::min({0.0, xArm.x(), yArm.x()});
  const double right = std::max({0.0, xArm.x(), yArm.x()});
  const double top = std::min({0.0, xArm.y(), yArm.y()});
  const double bottom = std::max({0.0, xArm.y(), yArm.y()});
  const QRectF inside = area.adjusted(kIconMargin, kIconMargin, -kIconMargin, -kIconMargin);
  DraftingUcsIcon icon;
  icon.world = ucs.world;
  const QRectF box(at + QPointF(left, top), at + QPointF(right, bottom));
  if (ucs.iconAtOrigin && inside.contains(box)) {
    icon.corner = at;
    icon.atOrigin = true;
  } else {
    icon.corner = QPointF(inside.left() - left, inside.bottom() - bottom);
  }
  icon.xEnd = icon.corner + xArm;
  icon.yEnd = icon.corner + yArm;
  return icon;
}

void paintDraftingUcsIcon(QPainter& painter, const DraftingUcsIcon& icon, const QColor& color) {
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing, true);
  QPen pen(color, 1.5, Qt::SolidLine, Qt::FlatCap, Qt::MiterJoin);
  pen.setCosmetic(true);
  painter.setPen(pen);
  painter.setBrush(Qt::NoBrush);
  painter.drawLine(icon.corner, icon.xEnd);
  painter.drawLine(icon.corner, icon.yEnd);
  if (icon.world) {
    // The world's coordinates: a square where the axes meet.
    const QPointF along = (icon.xEnd - icon.corner) * (kIconMark / kIconAxis);
    const QPointF up = (icon.yEnd - icon.corner) * (kIconMark / kIconAxis);
    QPolygonF square;
    square << icon.corner << icon.corner + along << icon.corner + along + up << icon.corner + up;
    painter.drawPolygon(square);
  }
  if (icon.atOrigin) {
    // At the origin: a cross on it.
    const double half = kIconMark / 2.0;
    painter.drawLine(icon.corner - QPointF(half, half), icon.corner + QPointF(half, half));
    painter.drawLine(icon.corner - QPointF(half, -half), icon.corner + QPointF(half, -half));
  }
  // The axes' letters past their ends.
  const QFontMetricsF metrics(painter.font());
  const auto letter = [&](const QPointF& end, const QString& text) {
    const QPointF d = (end - icon.corner) * (kIconLetter / kIconAxis);
    const QPointF middle = end + d;
    const QSizeF size(metrics.horizontalAdvance(text), metrics.capHeight());
    painter.drawText(QPointF(middle.x() - size.width() / 2.0, middle.y() + size.height() / 2.0), text);
  };
  letter(icon.xEnd, QStringLiteral("X"));
  letter(icon.yEnd, QStringLiteral("Y"));
  painter.restore();
}

QString draftingUcsIconText(const DraftingUcs& ucs, const std::optional<DraftingUcsIcon>& icon) {
  const QString where = !icon               ? QStringLiteral("off")
                        : icon->atOrigin    ? QStringLiteral("at the origin")
                                            : QStringLiteral("in the corner");
  if (ucs.world) {
    return QStringLiteral("%1, world").arg(where);
  }
  return QStringLiteral("%1, UCS %2,%3 at %4 degrees")
      .arg(where)
      .arg(ucs.origin.x(), 0, 'g', 10)
      .arg(ucs.origin.y(), 0, 'g', 10)
      .arg(qRadiansToDegrees(ucs.angle), 0, 'g', 10);
}

QVector<QPointF> draftingGridPoints(const DraftingUcs& ucs, double step, const QRectF& window, int most) {
  QVector<QPointF> out;
  if (!(std::isfinite(step) && step > 0.0) || !window.isValid()) {
    return out;
  }
  // The window's corners in the UCS: the rows and columns crossing it.
  const QPointF corners[] = {ucs.fromWorld(window.topLeft()), ucs.fromWorld(window.topRight()),
                             ucs.fromWorld(window.bottomLeft()), ucs.fromWorld(window.bottomRight())};
  double left = corners[0].x();
  double right = left;
  double low = corners[0].y();
  double high = low;
  for (const QPointF& c : corners) {
    left = std::min(left, c.x());
    right = std::max(right, c.x());
    low = std::min(low, c.y());
    high = std::max(high, c.y());
  }
  const double first = std::ceil(left / step);
  const double last = std::floor(right / step);
  const double bottom = std::ceil(low / step);
  const double top = std::floor(high / step);
  if (!(last >= first && top >= bottom) || (last - first + 1.0) * (top - bottom + 1.0) > most) {
    return out;
  }
  const double c = std::cos(ucs.angle);
  const double s = std::sin(ucs.angle);
  for (double i = first; i <= last; i += 1.0) {
    for (double j = bottom; j <= top; j += 1.0) {
      const double u = i * step;
      const double v = j * step;
      const QPointF p(ucs.origin.x() + u * c - v * s, ucs.origin.y() + u * s + v * c);
      if (window.contains(p)) {
        out.append(p);
      }
    }
  }
  return out;
}

QString draftingGridText(const DraftingUcs& ucs, double step) {
  return QStringLiteral("every %1 at %2 degrees").arg(step, 0, 'g', 10).arg(qRadiansToDegrees(ucs.angle), 0, 'g', 10);
}

QString draftingLength(double value, const QJsonObject& units) {
  const int precision = std::clamp(units.value(QStringLiteral("length_precision")).toInt(4), 0, 8);
  const QString format = units.value(QStringLiteral("length_format")).toString(QStringLiteral("decimal"));
  if (format == QLatin1String("scientific")) {
    return QString::number(value, 'E', precision);
  }
  // Decimal; the other formats (feet and inches, fractions) are shown
  // decimal in the readout until the drawing's dimension formats come.
  return QString::number(value, 'f', precision);
}

} // namespace mitcad::drawings
