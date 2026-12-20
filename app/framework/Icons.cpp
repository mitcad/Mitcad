// SPDX-License-Identifier: MIT
#include "Icons.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <utility>

#include <QApplication>
#include <QByteArray>
#include <QFile>
#include <QHash>
#include <QImage>
#include <QIconEngine>
#include <QList>
#include <QPaintDevice>
#include <QPainter>
#include <QPixmap>
#include <QRegularExpression>
#include <QSize>
#include <QStyle>
#include <QStyleOption>
#include <QSvgRenderer>

#include "Theme.hpp"

namespace mitcad {
namespace {

// A colour of a theme with its opacity, kept apart from the colour so that
// it is written into the SVG as it is given.
struct Paint {
  QRgb rgb;
  double opacity;
};

// The opacity of a pencil's fill, light and dark: the sketch pencil's blue
// and the sketches' violet one (mitcad#2869).
constexpr double kPencilFillLight = 0.25;
constexpr double kPencilFillDark = 0.35;

// The colours of the icons' sources and their roles. The first colour of a
// role is the one to draw new icons with; the others are shades of it that
// some icons use.
struct SourceColour {
  // A status colour drawn as a role of the role table (mitcad#1041): shown
  // in `shown`'s light or dark value instead of itself; kNone (the window
  // text, never an icon's status) keeps the source's own colour.
  static constexpr ColorRole kNone = ColorRole::Text;
  QRgb rgb;
  IconRole role;
  ColorRole shown = kNone;
};

constexpr SourceColour kSourceColours[] = {
    {0x2b3a4a, IconRole::Outline},
    {0x3f4d66, IconRole::Outline},
    {0xc9a54a, IconRole::Outline}, // a folder's inner edge
    {0xc9ddf6, IconRole::TopFace},
    {0xe3e6ea, IconRole::TopFace},
    {0x9cc0ec, IconRole::SideFace},
    {0xc8ced5, IconRole::SideFace},
    {0xc8d2de, IconRole::SideFace},
    {0xf2d48a, IconRole::SideFace}, // folders and the clipboard
    {0x7aa6dc, IconRole::FarSide},
    {0xa9b1ba, IconRole::FarSide},
    {0x9aa6b6, IconRole::FarSide},
    {0xdbe7f7, IconRole::PaleSurface},
    {0xeef4fc, IconRole::PaleSurface},
    {0xeef3fa, IconRole::PaleSurface},
    {0xeef2f7, IconRole::PaleSurface},
    {0xeeeeee, IconRole::PaleSurface},
    {0xe8eef6, IconRole::PaleSurface},
    {0xffffff, IconRole::Hollow},
    {0xf4f6f9, IconRole::Hollow},
    {0xf3c48a, IconRole::ConstructionNear},
    {0xf6dcb6, IconRole::ConstructionFar},
    {0xd9801a, IconRole::ConstructionLine},
    // The action's mark (a plus, an arrow, a turning arrow): orange in the
    // sources (their colour from before the roles), drawn in the theme's action
    // blue (mitcad#230; ui-conventions.md §11, mitcad#5605).
    {0xe07b1a, IconRole::Action},
    {0x1f5fc0, IconRole::Sketch},
    {0xf2c14e, IconRole::Pencil},
    {0x9aa3ad, IconRole::Muted},
    {0xa040d0, IconRole::SketchAccent},
    // Status: errors and removal (the error's red), done and adding (the
    // success's green), a warning (the warning's yellow): the role table's,
    // mitcad#1041; a projection's blue
    // and the swatches of Appearance keep their own. No source keeps an
    // orange of its own: the only warm colours drawn are the construction
    // amber and the warning's yellow (mitcad#5605, icon_colours.cpp).
    {0xe03020, IconRole::Status, ColorRole::ErrorBorder},
    {0xe05a3a, IconRole::Status, ColorRole::ErrorBorder},
    {0xc02a1a, IconRole::Status, ColorRole::ErrorBorder},
    {0xc82828, IconRole::Status, ColorRole::ErrorBorder},
    {0xc0392b, IconRole::Status, ColorRole::ErrorBorder},
    {0x3aa35b, IconRole::Status, ColorRole::DropAllowed},
    {0x2e9e3e, IconRole::Status, ColorRole::DropAllowed},
    {0x3a9a48, IconRole::Status, ColorRole::DropAllowed},
    {0x2a5cc0, IconRole::Status},
    {0x8a3cc8, IconRole::Status},
    {0xf0b429, IconRole::Status, ColorRole::WarningBadge},
};

// The dark surface the status colours of the dark theme are checked against.
constexpr QRgb kDarkSurface = 0x2a2b2f;

double luminance(const QColor& color) {
  const auto channel = [](float value) {
    const double v = value;
    return v <= 0.04045 ? v / 12.92 : std::pow((v + 0.055) / 1.055, 2.4);
  };
  return 0.2126 * channel(color.redF()) + 0.7152 * channel(color.greenF()) + 0.0722 * channel(color.blueF());
}

double contrast(const QColor& a, const QColor& b) {
  const double la = luminance(a);
  const double lb = luminance(b);
  return (std::max(la, lb) + 0.05) / (std::min(la, lb) + 0.05);
}

// A status colour made lighter, hue and saturation kept, until it has 3:1
// contrast with the dark surface; a colour that has it stays.
QRgb readableOnDark(QRgb rgb) {
  QColor color = QColor::fromRgb(rgb);
  const QColor surface = QColor::fromRgb(kDarkSurface);
  float hue = 0.0f;
  float saturation = 0.0f;
  float lightness = 0.0f;
  color.getHslF(&hue, &saturation, &lightness);
  while (contrast(color, surface) < 3.0 && lightness < 1.0f) {
    lightness = std::min(1.0f, lightness + 0.01f);
    color.setHslF(hue < 0.0f ? 0.0f : hue, saturation, lightness);
  }
  return color.rgb() & 0xffffff;
}

// The role a status source is drawn in; kNone when it keeps its own colour.
ColorRole statusRole(QRgb source) {
  for (const SourceColour& colour : kSourceColours) {
    if (colour.rgb == source) {
      return colour.shown;
    }
  }
  return SourceColour::kNone;
}

QRgb roleRgb(ColorRole role, bool dark) { return themeColor(role, dark).rgb() & 0xffffff; }

Paint rolePaint(IconRole role, bool dark, bool stroke, QRgb source) {
  const QRgb outline = dark ? 0xc9d8ee : 0x34507a;
  const QRgb blue = roleRgb(ColorRole::Action, dark); // the icons' action blue (mitcad#230)
  const QRgb amber = dark ? 0xd6b46a : 0xb07800;
  switch (role) {
  case IconRole::Outline:
    return {outline, 1.0};
  case IconRole::TopFace:
    // The faces keep the light theme's order of contrast with the outline
    // (mitcad#5604): the top face, white on light, is the face farthest
    // from the outline on dark too, a faint tint of the backdrop (the hollow
    // fill's, as the two are one white on light), so that
    // the light outline and the marks drawn over it (the action's blue, a
    // graph, a bubble's dots) stand out from it at 16 px. Flat shapes seen
    // from the front (a screen, a window, a speech bubble) use this fill;
    // at 0.46 they read as grey blocks without their marks.
    return dark ? Paint{0xf0f6ff, 0.10} : Paint{0xffffff, 1.0};
  case IconRole::SideFace:
    return dark ? Paint{0xbcd0ee, 0.24} : Paint{0x34507a, 0.16};
  case IconRole::FarSide:
    return dark ? Paint{0x6c8abc, 0.62} : Paint{0x34507a, 0.38};
  case IconRole::PaleSurface:
    return dark ? Paint{0xbcd0ee, 0.14} : Paint{0x34507a, 0.06};
  case IconRole::Hollow:
    return dark ? Paint{0xf0f6ff, 0.10} : Paint{0xffffff, 1.0};
  case IconRole::ConstructionNear:
    return {amber, stroke ? 1.0 : (dark ? 0.20 : 0.22)};
  case IconRole::ConstructionFar:
    return {amber, stroke ? 1.0 : (dark ? 0.10 : 0.12)};
  case IconRole::ConstructionLine:
    return {amber, 1.0};
  case IconRole::Action:
  case IconRole::Sketch:
    return {blue, 1.0};
  case IconRole::Pencil:
    return {blue, stroke ? 1.0 : (dark ? kPencilFillDark : kPencilFillLight)};
  case IconRole::Muted:
    return {outline, 0.5};
  case IconRole::SketchAccent: {
    // The sketches' own hue (mitcad#2785): a violet apart from the solids'
    // and the action's blue, the construction amber, the status hues and the
    // search's teal, at least 3:1 on the theme's surfaces (the dark theme's
    // a clear one of the light theme's hue). It is the sketch pencil's
    // colour on the sketch commands and the sketch features alike
    // (mitcad#2869): Create Sketch's button and a sketch's row in the
    // timeline, the History list and the Browser; its stroke solid, its
    // fill at the pencil's faint opacity, over the pale plane.
    const QRgb violet = dark ? 0xdc80ff : 0x922fc0;
    return {violet, stroke ? 1.0 : (dark ? kPencilFillDark : kPencilFillLight)};
  }
  case IconRole::Status:
    break;
  }
  const ColorRole shown = statusRole(source);
  if (shown != SourceColour::kNone) {
    return {roleRgb(shown, dark), 1.0};
  }
  return {dark ? readableOnDark(source) : source, 1.0};
}

// A disabled icon: every role in the outline colour at its own opacity; the
// white of the light theme's faces stays white (it carries no hue).
Paint disabledPaint(IconRole role, bool dark, bool stroke, QRgb source) {
  Paint paint = rolePaint(role, dark, stroke, source);
  if (paint.rgb != 0xffffff) {
    paint.rgb = rolePaint(IconRole::Outline, dark, stroke, source).rgb;
  }
  return paint;
}

// An icon of one SVG drawing, rendered when it is asked for, at the size and
// device pixel ratio it is asked for.
class SvgIconEngine : public QIconEngine {
public:
  SvgIconEngine(QByteArray svg, IconBackdrop backdrop, double outlineWeight)
      : m_svg(std::move(svg)), m_backdrop(backdrop), m_outlineWeight(outlineWeight) {}

  QIconEngine* clone() const override { return new SvgIconEngine(m_svg, m_backdrop, m_outlineWeight); }

  QString key() const override { return QStringLiteral("mitcad-svg"); }

  // Any size; the sizes are listed so that the icon is not taken for empty.
  QList<QSize> availableSizes(QIcon::Mode, QIcon::State) override {
    return {QSize(16, 16), QSize(24, 24), QSize(32, 32), QSize(48, 48), QSize(64, 64)};
  }

  QSize actualSize(const QSize& size, QIcon::Mode, QIcon::State) override { return size; }

  QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override {
    return scaledPixmap(size, mode, state, 1.0);
  }

  QPixmap scaledPixmap(const QSize& size, QIcon::Mode mode, QIcon::State state, qreal scale) override {
    Q_UNUSED(state);
    const QSize device(qRound(size.width() * scale), qRound(size.height() * scale));
    if (device.isEmpty()) {
      return QPixmap();
    }
    const bool dark = m_backdrop == IconBackdrop::Dark || (m_backdrop == IconBackdrop::Palette && isDarkPalette());
    const bool disabled = mode == QIcon::Disabled;
    const QString key = QStringLiteral("%1x%2:%3:%4:%5")
                            .arg(device.width())
                            .arg(device.height())
                            .arg(scale)
                            .arg(dark ? 1 : 0)
                            .arg(int(mode));
    const auto cached = m_cache.constFind(key);
    if (cached != m_cache.cend()) {
      return cached.value();
    }
    QByteArray& themed = m_themed[(dark ? 2 : 0) + (disabled ? 1 : 0)];
    if (themed.isEmpty()) {
      themed = themedIconSvg(m_svg, dark, disabled, m_outlineWeight);
    }
    QSvgRenderer renderer(themed);
    renderer.setAspectRatioMode(Qt::KeepAspectRatio);
    QPixmap pixmap(device);
    pixmap.fill(Qt::transparent);
    {
      QPainter painter(&pixmap);
      painter.setRenderHint(QPainter::Antialiasing);
      renderer.render(&painter);
    }
    if (disabled) {
      // The whole drawing at one opacity, so that overlapping parts do not
      // show through each other.
      QPixmap faded(device);
      faded.fill(Qt::transparent);
      QPainter painter(&faded);
      painter.setOpacity(kDisabledIconOpacity);
      painter.drawPixmap(0, 0, pixmap);
      painter.end();
      pixmap = faded;
    }
    pixmap.setDevicePixelRatio(scale);
    if (mode == QIcon::Selected) {
      // The style's look of a selected icon.
      QStyleOption option;
      pixmap = QApplication::style()->generatedIconPixmap(mode, pixmap, &option);
      pixmap.setDevicePixelRatio(scale);
    }
    if (m_cache.size() > 64) {
      m_cache.clear();
    }
    m_cache.insert(key, pixmap);
    return pixmap;
  }

  void paint(QPainter* painter, const QRect& rect, QIcon::Mode mode, QIcon::State state) override {
    const qreal ratio = painter->device() != nullptr ? painter->device()->devicePixelRatioF() : 1.0;
    painter->drawPixmap(rect, scaledPixmap(rect.size(), mode, state, ratio));
  }

private:
  QByteArray m_svg;
  // m_svg in the colours of the light and the dark theme, normal and
  // disabled, made when first needed.
  std::array<QByteArray, 4> m_themed;
  IconBackdrop m_backdrop;
  double m_outlineWeight;
  QHash<QString, QPixmap> m_cache;
};

// An icon of a mask (maskIcon, mitcad#2758: a font's sample): the mask's
// coverage in the ink of maskIconInk, asked when the icon is drawn, so that
// it follows the theme; the pixmaps are kept by their size and ink.
class MaskIconEngine : public QIconEngine {
public:
  explicit MaskIconEngine(QImage mask) : m_mask(std::move(mask)) {
    // Scaled by pixels: the mask's own device pixel ratio is the asker's.
    m_mask.setDevicePixelRatio(1.0);
  }

  QIconEngine* clone() const override { return new MaskIconEngine(m_mask); }

  QString key() const override { return QStringLiteral("mitcad-mask"); }

  // Any size; listed so that the icon is not taken for empty.
  QList<QSize> availableSizes(QIcon::Mode, QIcon::State) override {
    return {QSize(16, 16), QSize(24, 24), QSize(32, 32), QSize(48, 48), QSize(64, 64)};
  }

  QSize actualSize(const QSize& size, QIcon::Mode, QIcon::State) override { return size; }

  QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override {
    return scaledPixmap(size, mode, state, 1.0);
  }

  QPixmap scaledPixmap(const QSize& size, QIcon::Mode mode, QIcon::State state, qreal scale) override {
    Q_UNUSED(state);
    const QSize device(qRound(size.width() * scale), qRound(size.height() * scale));
    if (device.isEmpty() || m_mask.isNull()) {
      return QPixmap();
    }
    const QColor ink = maskIconInk(mode);
    const QString key = QStringLiteral("%1x%2:%3:%4")
                            .arg(device.width())
                            .arg(device.height())
                            .arg(scale)
                            .arg(ink.rgba(), 8, 16, QLatin1Char('0'));
    const auto cached = m_cache.constFind(key);
    if (cached != m_cache.cend()) {
      return cached.value();
    }
    QImage image(device, QImage::Format_ARGB32_Premultiplied);
    image.fill(Qt::transparent);
    {
      const QImage fitted = m_mask.scaled(device, Qt::KeepAspectRatio, Qt::SmoothTransformation);
      QPainter painter(&image);
      painter.drawImage(QPoint((device.width() - fitted.width()) / 2, (device.height() - fitted.height()) / 2),
                        fitted);
      // The ink where the mask covers, as much as it covers.
      painter.setCompositionMode(QPainter::CompositionMode_SourceIn);
      painter.fillRect(image.rect(), ink);
    }
    QPixmap pixmap = QPixmap::fromImage(image);
    pixmap.setDevicePixelRatio(scale);
    if (m_cache.size() > 32) {
      m_cache.clear();
    }
    m_cache.insert(key, pixmap);
    return pixmap;
  }

  void paint(QPainter* painter, const QRect& rect, QIcon::Mode mode, QIcon::State state) override {
    const qreal ratio = painter->device() != nullptr ? painter->device()->devicePixelRatioF() : 1.0;
    painter->drawPixmap(rect, scaledPixmap(rect.size(), mode, state, ratio));
  }

private:
  QImage m_mask;
  QHash<QString, QPixmap> m_cache;
};

// True for a stroke of the Outline role: a source colour of the role.
bool outlineStroke(const QString& stroke) {
  if (!stroke.startsWith(QLatin1Char('#')) || stroke.size() != 7) {
    return false;
  }
  const QColor colour(stroke);
  return colour.isValid() && iconRole(colour) == IconRole::Outline;
}

// A width as the sources write it: 0.65, 1.3.
QString widthText(double width) { return QString::number(width, 'g', 4); }

// The source with the Outline role's strokes at `weight` times their width
// (mitcad#2092). Each element's stroke and width are its own or its
// parent's; an Outline stroke is drawn at its width times `weight`, any
// other at its width. An element whose drawn width would differ from the one
// it inherits gets a stroke-width of its own: an action stroke that took the
// root's 1.3 keeps 1.3 when the root's outline becomes 0.65.
QByteArray weightOutline(const QByteArray& source, double weight) {
  static const QRegularExpression tag(
      QStringLiteral("<!--[\\s\\S]*?-->|<[?!][^>]*>|<(/?)([A-Za-z][\\w:.-]*)((?:[^>\"']|\"[^\"]*\"|'[^']*')*)>"));
  static const QRegularExpression strokeAttribute(QStringLiteral("(?:^|\\s)stroke=\"([^\"]*)\""));
  static const QRegularExpression widthAttribute(QStringLiteral("(?:^|\\s)stroke-width=\"([^\"]*)\""));
  struct Inherited {
    QString stroke;   // the source's colour, or none
    double width;     // the source's width
    double drawn;     // the width the element's children inherit as written
  };
  QList<Inherited> stack{{QStringLiteral("none"), 1.0, 1.0}};
  const QString text = QString::fromUtf8(source);
  QString result;
  result.reserve(text.size() + text.size() / 8);
  qsizetype from = 0;
  QRegularExpressionMatchIterator matches = tag.globalMatch(text);
  while (matches.hasNext()) {
    const QRegularExpressionMatch match = matches.next();
    if (match.captured(2).isEmpty()) {
      continue; // a comment, a declaration or an instruction
    }
    if (!match.captured(1).isEmpty()) {
      if (stack.size() > 1) {
        stack.removeLast();
      }
      continue;
    }
    QString attributes = match.captured(3);
    const bool empty = attributes.endsWith(QLatin1Char('/'));
    if (empty) {
      attributes.chop(1);
    }
    const Inherited parent = stack.constLast();
    const QRegularExpressionMatch ownStroke = strokeAttribute.match(attributes);
    const QRegularExpressionMatch ownWidth = widthAttribute.match(attributes);
    const QString stroke = ownStroke.hasMatch() ? ownStroke.captured(1).trimmed() : parent.stroke;
    bool numeric = false;
    const double width = ownWidth.hasMatch() ? ownWidth.captured(1).toDouble(&numeric) : parent.width;
    if (ownWidth.hasMatch() && !numeric) {
      // A width the code cannot scale: left as drawn.
      stack.append({stroke, parent.width, parent.drawn});
      if (empty) {
        stack.removeLast();
      }
      continue;
    }
    const double wanted = outlineStroke(stroke) ? width * weight : width;
    double drawn = parent.drawn;
    if (ownWidth.hasMatch()) {
      attributes.replace(ownWidth.capturedStart(1), ownWidth.capturedLength(1), widthText(wanted));
      drawn = wanted;
    } else if (stroke != QLatin1String("none") && !stroke.isEmpty() && !qFuzzyCompare(wanted, parent.drawn)) {
      attributes += QStringLiteral(" stroke-width=\"%1\"").arg(widthText(wanted));
      drawn = wanted;
    }
    result += text.mid(from, match.capturedStart() - from);
    result += QLatin1Char('<') + match.captured(2) + attributes + (empty ? QStringLiteral("/>") : QStringLiteral(">"));
    from = match.capturedEnd();
    if (!empty) {
      stack.append({stroke, width, drawn});
    }
  }
  result += text.mid(from);
  return result.toUtf8();
}

// The name and backdrop of each icon themeIcon made, by its cache key, so
// that the same drawing can be made with another outline weight.
struct IconOrigin {
  QString name;
  IconBackdrop backdrop;
};

QHash<qint64, IconOrigin>& iconOrigins() {
  static QHash<qint64, IconOrigin> origins;
  return origins;
}

} // namespace

std::optional<ColorRole> iconStatusRole(const QColor& source) {
  const ColorRole shown = statusRole(source.rgb() & 0xffffff);
  return shown != SourceColour::kNone ? std::optional<ColorRole>(shown) : std::nullopt;
}

std::optional<IconRole> iconRole(const QColor& source) {
  const QRgb rgb = source.rgb() & 0xffffff;
  for (const SourceColour& colour : kSourceColours) {
    if (colour.rgb == rgb) {
      return colour.role;
    }
  }
  return std::nullopt;
}

QColor iconRoleColour(IconRole role, bool dark, bool stroke, const QColor& source) {
  const Paint paint = rolePaint(role, dark, stroke, source.rgb() & 0xffffff);
  QColor colour = QColor::fromRgb(paint.rgb);
  colour.setAlphaF(static_cast<float>(paint.opacity));
  return colour;
}

QByteArray themedIconSvg(const QByteArray& source, bool dark, bool disabled, double outlineWeight) {
  static const QRegularExpression attribute(QStringLiteral("\\b(fill|stroke|stop-color)=\"(#[0-9a-fA-F]{6})\""));
  const QString text = QString::fromUtf8(outlineWeight == 1.0 ? source : weightOutline(source, outlineWeight));
  QString result;
  result.reserve(text.size() + text.size() / 4);
  qsizetype from = 0;
  QRegularExpressionMatchIterator matches = attribute.globalMatch(text);
  while (matches.hasNext()) {
    const QRegularExpressionMatch match = matches.next();
    result += text.mid(from, match.capturedStart() - from);
    from = match.capturedEnd();
    const QString name = match.captured(1);
    const QColor colour(match.captured(2));
    const std::optional<IconRole> role = iconRole(colour);
    if (!role) {
      result += match.captured(0);
      continue;
    }
    const bool stroke = name == QLatin1String("stroke");
    const QRgb rgb = colour.rgb() & 0xffffff;
    const Paint paint = disabled ? disabledPaint(*role, dark, stroke, rgb) : rolePaint(*role, dark, stroke, rgb);
    result += QStringLiteral("%1=\"%2\"").arg(name, QColor::fromRgb(paint.rgb).name(QColor::HexRgb));
    if (paint.opacity < 1.0) {
      const QString opacity =
          name == QLatin1String("stop-color") ? QStringLiteral("stop-opacity") : name + QStringLiteral("-opacity");
      result += QStringLiteral(" %1=\"%2\"").arg(opacity, QString::number(paint.opacity, 'g', 3));
    }
  }
  result += text.mid(from);
  return result.toUtf8();
}

QIcon themeIcon(const QString& name, IconBackdrop backdrop, double outlineWeight) {
  static QHash<QString, QIcon> cache;
  const QString key = QStringLiteral("%1:%2:%3").arg(int(backdrop)).arg(outlineWeight).arg(name);
  const auto cached = cache.constFind(key);
  if (cached != cache.cend()) {
    return cached.value();
  }
  QIcon icon;
  QFile file(QStringLiteral(":/icons/%1.svg").arg(name));
  if (!name.isEmpty() && file.open(QIODevice::ReadOnly)) {
    icon = QIcon(new SvgIconEngine(file.readAll(), backdrop, outlineWeight));
    iconOrigins().insert(icon.cacheKey(), {name, backdrop});
  }
  cache.insert(key, icon);
  return icon;
}

QIcon withOutlineWeight(const QIcon& icon, double outlineWeight) {
  const auto origin = iconOrigins().constFind(icon.cacheKey());
  if (icon.isNull() || origin == iconOrigins().cend()) {
    return icon;
  }
  return themeIcon(origin->name, origin->backdrop, outlineWeight);
}

QColor maskIconInk(QIcon::Mode mode, const QPalette& palette) {
  switch (mode) {
  case QIcon::Disabled:
    return palette.color(QPalette::Disabled, QPalette::Text);
  case QIcon::Selected:
    return themeColor(ColorRole::AccentText, palette);
  case QIcon::Normal:
  case QIcon::Active:
    break;
  }
  return palette.color(QPalette::Active, QPalette::Text);
}

QIcon maskIcon(const QImage& mask) {
  return mask.isNull() ? QIcon() : QIcon(new MaskIconEngine(mask));
}

QIcon swatchIcon(const QColor& color) {
  QPixmap pixmap(12, 12);
  pixmap.fill(Qt::transparent);
  QPainter painter(&pixmap);
  painter.setPen(color.darker(140));
  painter.setBrush(color);
  painter.drawRect(0, 0, 11, 11);
  painter.end();
  return QIcon(pixmap);
}

} // namespace mitcad
