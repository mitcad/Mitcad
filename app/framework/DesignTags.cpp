// SPDX-License-Identifier: MIT
#include "framework/DesignTags.hpp"

#include "framework/Theme.hpp"

#include <QCoreApplication>
#include <QCryptographicHash>
#include <QFileInfo>
#include <QPainter>
#include <QPalette>
#include <QPen>
#include <QPixmap>
#include <QPointF>
#include <QRectF>
#include <QSettings>

#include <algorithm>
#include <array>

namespace mitcad {
namespace {

constexpr const char* kColorGroup = "designTabColors";

int tagSlot(int index) { return ((index % kDesignTagCount) + kDesignTagCount) % kDesignTagCount; }

ColorRole tagRole(int index) {
  static const std::array<ColorRole, kDesignTagCount> roles = {
      ColorRole::DesignTag0, ColorRole::DesignTag1, ColorRole::DesignTag2, ColorRole::DesignTag3,
      ColorRole::DesignTag4, ColorRole::DesignTag5, ColorRole::DesignTag6, ColorRole::DesignTag7};
  return roles[static_cast<std::size_t>(tagSlot(index))];
}

QString colorKey(const QString& path) {
  return QStringLiteral("%1/%2").arg(QLatin1String(kColorGroup), designSettingsKey(path));
}

} // namespace

QColor designTagColor(int index, bool dark) { return themeColor(tagRole(index), dark); }

QColor designTagColor(int index, const QPalette& palette) { return themeColor(tagRole(index), palette); }

QString designTagName(int index) {
  static const std::array<const char*, kDesignTagCount> names = {
      QT_TRANSLATE_NOOP("DesignTags", "Teal"),    QT_TRANSLATE_NOOP("DesignTags", "Orange"),
      QT_TRANSLATE_NOOP("DesignTags", "Violet"),  QT_TRANSLATE_NOOP("DesignTags", "Sea Green"),
      QT_TRANSLATE_NOOP("DesignTags", "Magenta"), QT_TRANSLATE_NOOP("DesignTags", "Indigo"),
      QT_TRANSLATE_NOOP("DesignTags", "Brown"),   QT_TRANSLATE_NOOP("DesignTags", "Orchid")};
  return QCoreApplication::translate("DesignTags", names[static_cast<std::size_t>(tagSlot(index))]);
}

QString designTagLogName(int index) {
  static const std::array<const char*, kDesignTagCount> names = {"teal",    "orange", "violet", "sea green",
                                                                 "magenta", "indigo", "brown",  "orchid"};
  return QString::fromLatin1(names[static_cast<std::size_t>(tagSlot(index))]);
}

int nextDesignTag(const QList<int>& taken) {
  std::array<int, kDesignTagCount> counts{};
  for (const int tag : taken) {
    if (tag >= 0) {
      ++counts[static_cast<std::size_t>(tagSlot(tag))];
    }
  }
  int best = 0;
  for (int index = 1; index < kDesignTagCount; ++index) {
    if (counts[static_cast<std::size_t>(index)] < counts[static_cast<std::size_t>(best)]) {
      best = index;
    }
  }
  return best;
}

QColor designDotColor(int tag, const QColor& override, const QPalette& palette) {
  if (override.isValid()) {
    // A tag chosen by its name (kept as its light value) in the theme's
    // value, as the design's own tag would be.
    for (int index = 0; index < kDesignTagCount; ++index) {
      if (override == designTagColor(index, false)) {
        return designTagColor(index, palette);
      }
    }
    return override;
  }
  return tag >= 0 ? designTagColor(tag, palette) : QColor();
}

QString designDotDescription(int tag, const QColor& override) {
  if (override.isValid()) {
    // One of the tags chosen by its name is logged by that name.
    for (int index = 0; index < kDesignTagCount; ++index) {
      if (override == designTagColor(index, false)) {
        return designTagLogName(index);
      }
    }
    return QStringLiteral("custom %1").arg(override.name());
  }
  return tag >= 0 ? designTagLogName(tag) : QStringLiteral("none");
}

void paintDesignDot(QPainter& painter, const QPointF& center, qreal diameter, const QColor& color,
                    const QColor& ring) {
  if (!color.isValid() || diameter <= 0.0) {
    return;
  }
  painter.save();
  painter.setRenderHint(QPainter::Antialiasing);
  const qreal radius = diameter / 2.0;
  if (ring.isValid()) {
    // A ring that keeps the dot apart from the accent block under it.
    painter.setPen(Qt::NoPen);
    painter.setBrush(ring);
    painter.drawEllipse(center, radius + 1.5, radius + 1.5);
  }
  painter.setPen(Qt::NoPen);
  painter.setBrush(color);
  painter.drawEllipse(center, radius, radius);
  painter.restore();
}

QPixmap designDotPixmap(const QColor& color, int side, qreal devicePixelRatio) {
  const qreal ratio = std::max<qreal>(1.0, devicePixelRatio);
  QPixmap pixmap(static_cast<int>(side * ratio), static_cast<int>(side * ratio));
  pixmap.setDevicePixelRatio(ratio);
  pixmap.fill(Qt::transparent);
  QPainter painter(&pixmap);
  paintDesignDot(painter, QPointF(side / 2.0, side / 2.0), side * 0.6, color);
  return pixmap;
}

QString designSettingsKey(const QString& path) {
  if (path.isEmpty()) {
    return {};
  }
  const QFileInfo info(path);
  QString canonical = info.canonicalFilePath();
  if (canonical.isEmpty()) {
    canonical = info.absoluteFilePath();
  }
#ifdef Q_OS_WIN
  canonical = canonical.toCaseFolded();
#endif
  // A digest, not the path: a settings key holds no slashes of its own.
  return QString::fromLatin1(QCryptographicHash::hash(canonical.toUtf8(), QCryptographicHash::Sha1).toHex().left(20));
}

QColor savedDesignTabColor(const QSettings& settings, const QString& path) {
  if (path.isEmpty()) {
    return {};
  }
  const QColor color(settings.value(colorKey(path)).toString());
  return color.isValid() ? color : QColor();
}

void saveDesignTabColor(QSettings& settings, const QString& path, const QColor& color) {
  if (path.isEmpty()) {
    return;
  }
  if (color.isValid()) {
    settings.setValue(colorKey(path), color.name());
  } else {
    settings.remove(colorKey(path));
  }
}

QString designCueTitle(const QString& title, const QString& design) {
  return design.isEmpty() ? title : title + QStringLiteral(" — ") + design;
}

} // namespace mitcad
