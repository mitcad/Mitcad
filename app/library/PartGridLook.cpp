// SPDX-License-Identifier: MIT
#include "PartGridLook.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdlib>
#include <vector>

#include <QBoxLayout>
#include <QFont>
#include <QFontInfo>
#include <QFontMetrics>
#include <QHBoxLayout>
#include <QIcon>
#include <QImage>
#include <QItemSelectionModel>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QModelIndex>
#include <QPainter>
#include <QPen>
#include <QRectF>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTextLayout>
#include <QTextOption>
#include <QVBoxLayout>
#include <QWidget>

#include "../framework/Icons.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/Theme.hpp"
#include "../framework/WindowStyle.hpp"

namespace mitcad {

void paintTileSelection(QPainter* painter, const QRect& tile, bool active) {
  if (painter == nullptr || tile.width() <= 2 * panel::kRowInset || tile.height() <= 2) {
    return;
  }
  paintRowBand(painter,
               QRectF(tile.left() + panel::kRowInset, tile.top() + 1, tile.width() - 2 * panel::kRowInset,
                      tile.height() - 2),
               active);
}

QColor tileNameColour(const QPalette& palette) { return palette.color(QPalette::Text); }

QColor tileSizesColour(const QPalette& palette) { return palette.color(QPalette::PlaceholderText); }

QColor tileBadgeFill(const QPalette& palette) { return accentColor(palette); }

QColor tileBadgeText(const QPalette& palette) { return accentTextColor(palette); }

QBoxLayout* makeSearchRows(QLabel* label, QLineEdit* search, QWidget* filters) {
  auto* rows = new QVBoxLayout;
  rows->setContentsMargins(0, 0, 0, 0);
  auto* top = new QHBoxLayout;
  if (label != nullptr) {
    top->addWidget(label);
  }
  if (search != nullptr) {
    search->setMinimumWidth(searchFieldMinimumWidth(search));
    top->addWidget(search, 1);
  }
  rows->addLayout(top);
  if (filters != nullptr) {
    auto* row = new QHBoxLayout(filters);
    row->setContentsMargins(0, 0, 0, 0);
    row->addStretch(1); // the filters before it, on the left
    rows->addWidget(filters);
  }
  return rows;
}

void addSearchFilter(QWidget* filters, QWidget* filter) {
  auto* row = filters != nullptr ? qobject_cast<QBoxLayout*>(filters->layout()) : nullptr;
  if (row == nullptr || filter == nullptr) {
    return;
  }
  row->insertWidget(std::max(0, row->count() - 1), filter);
}

void addSearchFilterRow(QBoxLayout* rows, QWidget* filter) {
  if (rows != nullptr && filter != nullptr) {
    rows->addWidget(filter, 0, Qt::AlignLeft);
  }
}

int searchFieldMinimumWidth(const QLineEdit* search) {
  if (search == nullptr) {
    return 0;
  }
  const QFontMetrics metrics = search->fontMetrics();
  // The characters, the clear button's room (about the field's height) and
  // the frame's and the text's margins.
  return metrics.horizontalAdvance(QStringLiteral("x")) * 18 + search->sizeHint().height() + 12;
}

void keepMinimumWidth(QWidget* widget, int wanted) {
  if (widget == nullptr) {
    return;
  }
  if (QLayout* layout = widget->layout()) {
    layout->activate();
  }
  widget->setMinimumWidth(std::max(wanted, widget->minimumSizeHint().width()));
}

GroupListTree::GroupListTree(QWidget* parent) : QTreeWidget(parent) {
  panel::setCompactIndentation(this, panel::Indent::Tree); // groups and subgroups
  setItemDelegate(new TableCellDelegate<QStyledItemDelegate>(this));
  // Only these roles are the list's own (a palette made afresh resolves
  // none), so that the rest follows the theme (as stylePanelTree's): the
  // view paints the branch arrows' column in front of a row with its own
  // palette, where a style fills a selected row with Highlight.
  QPalette own;
  own.setColor(QPalette::Highlight, Qt::transparent);
  own.setColor(QPalette::Accent, Qt::transparent);
  setPalette(own);
  // The band reaches over the branch arrows' column, which the view does
  // not repaint with a row whose selection changes.
  if (QItemSelectionModel* selection = selectionModel()) {
    QWidget* area = viewport();
    connect(selection, &QItemSelectionModel::selectionChanged, area, [area] { area->update(); });
  }
}

void GroupListTree::drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const {
  QTreeWidget::drawRow(painter, paintTableRowBand(painter, this, option, index), index);
}

QSize tileBox(int size, const QFontMetrics& metrics) {
  return QSize(tileTextWidth(size, metrics) + 6, size + 3 * metrics.height() + 18);
}

QRect tileImageRect(const QRect& tile, int size) {
  return QRect(tile.left() + (tile.width() - size) / 2, tile.top() + 6, size, size);
}

QRect tileStarRect(const QRect& tile, int size) {
  const int side = std::clamp(size / 5, 14, 22);
  const QRect image = tileImageRect(tile, size);
  return QRect(image.right() - side + 1, image.top(), side, side);
}

namespace {

// The badge's text: small beside the tile's name, never under 9 px.
QFont levelBadgeFont(const QFont& font) {
  QFont small = font;
  small.setPixelSize(std::max(9, qRound(QFontInfo(font).pixelSize() * 0.7)));
  small.setWeight(QFont::DemiBold);
  return small;
}

} // namespace

QSize levelBadgeSize(const QString& word, const QFont& font) {
  const QFontMetrics metrics(levelBadgeFont(font));
  return QSize(metrics.horizontalAdvance(word) + 8, metrics.height() + 2);
}

QRect tileLevelRect(const QRect& tile, int size, const QString& word, const QFont& font) {
  return QRect(QPoint(tile.left() + 4, tileImageRect(tile, size).top()), levelBadgeSize(word, font));
}

void paintLevelBadge(QPainter* painter, const QRect& badge, const QString& word, const QFont& font,
                     const QPalette& palette) {
  if (painter == nullptr || word.isEmpty()) {
    return;
  }
  // A view whose base is see-through (a panel's) takes the window's color.
  QColor fill = palette.color(QPalette::Base);
  if (fill.alpha() < 255) {
    fill = palette.color(QPalette::Window);
  }
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(QPen(themeColor(ColorRole::PopupBorder, palette), 1.0));
  painter->setBrush(fill);
  painter->drawRoundedRect(QRectF(badge).adjusted(0.5, 0.5, -0.5, -0.5), 4.0, 4.0);
  painter->setFont(levelBadgeFont(font));
  painter->setPen(tileNameColour(palette));
  painter->drawText(badge, Qt::AlignCenter, word);
  painter->restore();
}

QImage pictureWithLevel(const QImage& picture, int width, const QString& word, const QFont& font,
                        const QPalette& palette, qreal ratio) {
  const QSize badge = levelBadgeSize(word, font);
  QSize shown = badge;
  if (!picture.isNull()) {
    shown = QSize(width, std::max(1, qRound(static_cast<double>(picture.height()) * width / picture.width())));
  }
  const QSize size = shown.expandedTo(badge);
  QImage out(qRound(size.width() * ratio), qRound(size.height() * ratio), QImage::Format_ARGB32_Premultiplied);
  out.setDevicePixelRatio(ratio);
  out.fill(Qt::transparent);
  QPainter painter(&out);
  if (!picture.isNull()) {
    painter.setRenderHint(QPainter::SmoothPixmapTransform);
    painter.drawImage(QRectF(QPointF(0.0, 0.0), QSizeF(shown)), picture);
  }
  paintLevelBadge(&painter, QRect(QPoint(0, 0), badge), word, font, palette);
  painter.end();
  return out;
}

int tileTextWidth(int size, const QFontMetrics& metrics) {
  // The string's advance, not one rounded character's times 17.
  return std::max(size + 18, metrics.horizontalAdvance(QString(17, QLatin1Char('x'))));
}

QStringList tileNameLines(const QString& name, const QFont& font, int width) {
  const QString text = name.simplified();
  if (text.isEmpty()) {
    return {};
  }
  const QFontMetrics metrics(font);
  if (width <= 0 || metrics.horizontalAdvance(text) <= width) {
    return {text};
  }
  // The first line's words as the text layout breaks them (at a word
  // boundary, inside a word only when the word alone is wider).
  QTextLayout layout(text, font);
  QTextOption option;
  option.setWrapMode(QTextOption::WrapAtWordBoundaryOrAnywhere);
  layout.setTextOption(option);
  layout.beginLayout();
  QTextLine first = layout.createLine();
  if (!first.isValid()) {
    layout.endLayout();
    return {metrics.elidedText(text, Qt::ElideRight, width)};
  }
  first.setLineWidth(width);
  layout.endLayout();
  const int length = std::max(1, first.textLength());
  const QString top = text.left(length).trimmed();
  const QString rest = text.mid(length).trimmed();
  if (rest.isEmpty()) {
    return {metrics.elidedText(top, Qt::ElideRight, width)};
  }
  // The layout's fractional widths and the metrics' whole pixels may differ
  // by a pixel: the first line kept in the width either way.
  return {metrics.elidedText(top, Qt::ElideRight, width), metrics.elidedText(rest, Qt::ElideRight, width)};
}

void paintNoPicture(QPainter* painter, const QRect& image) {
  if (painter == nullptr || image.width() <= 8 || image.height() <= 8) {
    return;
  }
  const int side = std::max(16, std::min(image.width(), image.height()) / 2);
  const QRect icon(image.left() + (image.width() - side) / 2, image.top() + (image.height() - side) / 2, side, side);
  painter->save();
  // Muted: the icon's own colours of the theme, less strong than a
  // picture's, the outline still at least 3:1 on the tile.
  painter->setOpacity(painter->opacity() * 0.7);
  themeIcon(QStringLiteral("component")).paint(painter, icon, Qt::AlignCenter);
  painter->restore();
}

void paintLoadingPicture(QPainter* painter, const QRect& image) {
  if (painter == nullptr || image.width() <= 8 || image.height() <= 8) {
    return;
  }
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(Qt::NoPen);
  painter->setBrush(QColor(128, 128, 128, 40));
  painter->drawRoundedRect(QRectF(image).adjusted(4.0, 4.0, -4.0, -4.0), 6.0, 6.0);
  painter->restore();
}

namespace {

// How far a pixel of the plain background may lie from its colour in each
// channel: a stored picture is lossless, its averaging down rounds by a step.
constexpr int kBackgroundTolerance = 3;
// The fewest pixels of the background enclosed by the design (a baseplate's
// openings) shown see-through; fewer are a highlight of the design's own.
constexpr int kLeastOpening = 8;
// A design's colour nearer the background than this (the squared sum of the
// channels' steps, about 24 in each) cannot tell how much of an edge pixel
// is the design: the pixel is kept whole.
constexpr double kLeastContrast = 3.0 * 24.0 * 24.0;

int channelGap(QRgb a, QRgb b) {
  return std::max({std::abs(qRed(a) - qRed(b)), std::abs(qGreen(a) - qGreen(b)), std::abs(qBlue(a) - qBlue(b))});
}

// A light, nearly grey background: the library's tile colour or white.
bool plainLightBackground(QRgb key) {
  const int low = std::min({qRed(key), qGreen(key), qBlue(key)});
  const int high = std::max({qRed(key), qGreen(key), qBlue(key)});
  return qAlpha(key) == 255 && low >= 200 && high - low <= 16;
}

int clampChannel(double value) { return std::clamp(static_cast<int>(std::lround(value)), 0, 255); }

// The colour and coverage of an edge pixel `pixel` between the design
// (`design`, the mean of its neighbours inside the design; `hasDesign` false
// when it has none) and the background `key`.
QRgb unmixedEdge(QRgb pixel, QRgb key, QRgb design, bool hasDesign) {
  const double toPixel[3] = {static_cast<double>(qRed(pixel) - qRed(key)),
                             static_cast<double>(qGreen(pixel) - qGreen(key)),
                             static_cast<double>(qBlue(pixel) - qBlue(key))};
  const double keyChannels[3] = {static_cast<double>(qRed(key)), static_cast<double>(qGreen(key)),
                                 static_cast<double>(qBlue(key))};
  double cover = 0.0;
  if (hasDesign) {
    const double toDesign[3] = {static_cast<double>(qRed(design) - qRed(key)),
                                static_cast<double>(qGreen(design) - qGreen(key)),
                                static_cast<double>(qBlue(design) - qBlue(key))};
    const double length = toDesign[0] * toDesign[0] + toDesign[1] * toDesign[1] + toDesign[2] * toDesign[2];
    if (length < kLeastContrast) {
      return pixel;
    }
    cover = (toPixel[0] * toDesign[0] + toPixel[1] * toDesign[1] + toPixel[2] * toDesign[2]) / length;
  } else {
    // A thin line (an outline between two parts of the background): the
    // least coverage that its colour can be made of.
    for (int c = 0; c < 3; ++c) {
      if (toPixel[c] < 0.0 && keyChannels[c] > 0.0) {
        cover = std::max(cover, -toPixel[c] / keyChannels[c]);
      } else if (toPixel[c] > 0.0 && keyChannels[c] < 255.0) {
        cover = std::max(cover, toPixel[c] / (255.0 - keyChannels[c]));
      }
    }
  }
  cover = std::clamp(cover, 0.0, 1.0);
  if (cover < 1.0 / 255.0) {
    return qRgba(qRed(key), qGreen(key), qBlue(key), 0);
  }
  return qRgba(clampChannel(keyChannels[0] + toPixel[0] / cover), clampChannel(keyChannels[1] + toPixel[1] / cover),
               clampChannel(keyChannels[2] + toPixel[2] / cover), clampChannel(cover * 255.0));
}

} // namespace

QImage pictureOnTile(const QImage& stored) {
  if (stored.isNull() || stored.width() < 3 || stored.height() < 3) {
    return stored;
  }
  const QImage source = stored.convertToFormat(QImage::Format_ARGB32);
  const int width = source.width();
  const int height = source.height();
  const auto at = [width](int x, int y) {
    return static_cast<std::size_t>(y) * static_cast<std::size_t>(width) + static_cast<std::size_t>(x);
  };
  std::vector<QRgb> pixels(static_cast<std::size_t>(width) * static_cast<std::size_t>(height));
  for (int y = 0; y < height; ++y) {
    const auto* line = reinterpret_cast<const QRgb*>(source.constScanLine(y));
    for (int x = 0; x < width; ++x) {
      if (qAlpha(line[x]) < 255) {
        return stored; // see-through already: drawn as it is
      }
      pixels[at(x, y)] = line[x];
    }
  }
  const QRgb key = pixels[0];
  if (!plainLightBackground(key)) {
    return stored;
  }
  // The background is plain when at least half of the picture's border is it.
  int border = 0;
  int plain = 0;
  const auto countBorder = [&](int x, int y) {
    ++border;
    if (channelGap(pixels[at(x, y)], key) <= kBackgroundTolerance) {
      ++plain;
    }
  };
  for (int x = 0; x < width; ++x) {
    countBorder(x, 0);
    countBorder(x, height - 1);
  }
  for (int y = 1; y < height - 1; ++y) {
    countBorder(0, y);
    countBorder(width - 1, y);
  }
  if (plain * 2 < border) {
    return stored;
  }
  // The background's regions (4-connected): see-through when they reach the
  // border or are an opening of at least kLeastOpening pixels.
  enum : unsigned char { kDesign = 0, kNearKey = 1, kSeeThrough = 2, kKept = 3 };
  std::vector<unsigned char> state(pixels.size(), kDesign);
  for (std::size_t i = 0; i < pixels.size(); ++i) {
    if (channelGap(pixels[i], key) <= kBackgroundTolerance) {
      state[i] = kNearKey;
    }
  }
  std::vector<std::size_t> region;
  std::vector<std::size_t> pending;
  for (std::size_t start = 0; start < pixels.size(); ++start) {
    if (state[start] != kNearKey) {
      continue;
    }
    region.clear();
    pending.assign(1, start);
    state[start] = kKept;
    bool reachesBorder = false;
    while (!pending.empty()) {
      const std::size_t here = pending.back();
      pending.pop_back();
      region.push_back(here);
      const int x = static_cast<int>(here % static_cast<std::size_t>(width));
      const int y = static_cast<int>(here / static_cast<std::size_t>(width));
      if (x == 0 || y == 0 || x == width - 1 || y == height - 1) {
        reachesBorder = true;
      }
      const int steps[4][2] = {{1, 0}, {-1, 0}, {0, 1}, {0, -1}};
      for (const auto& step : steps) {
        const int nx = x + step[0];
        const int ny = y + step[1];
        if (nx >= 0 && ny >= 0 && nx < width && ny < height && state[at(nx, ny)] == kNearKey) {
          state[at(nx, ny)] = kKept;
          pending.push_back(at(nx, ny));
        }
      }
    }
    if (reachesBorder || static_cast<int>(region.size()) >= kLeastOpening) {
      for (const std::size_t i : region) {
        state[i] = kSeeThrough;
      }
    }
  }
  // The design's edge: its pixels beside the see-through background, part
  // design and part background where the picture was smoothed.
  std::vector<unsigned char> edge(pixels.size(), 0);
  bool anyDesign = false;
  for (int y = 0; y < height; ++y) {
    for (int x = 0; x < width; ++x) {
      if (state[at(x, y)] == kSeeThrough) {
        continue;
      }
      anyDesign = true;
      for (int dy = -1; dy <= 1 && edge[at(x, y)] == 0; ++dy) {
        for (int dx = -1; dx <= 1; ++dx) {
          const int nx = x + dx;
          const int ny = y + dy;
          if (nx >= 0 && ny >= 0 && nx < width && ny < height && state[at(nx, ny)] == kSeeThrough) {
            edge[at(x, y)] = 1;
            break;
          }
        }
      }
    }
  }
  if (!anyDesign) {
    return stored; // nothing but the background
  }
  QImage result(width, height, QImage::Format_ARGB32);
  for (int y = 0; y < height; ++y) {
    auto* line = reinterpret_cast<QRgb*>(result.scanLine(y));
    for (int x = 0; x < width; ++x) {
      const std::size_t i = at(x, y);
      if (state[i] == kSeeThrough) {
        line[x] = qRgba(qRed(key), qGreen(key), qBlue(key), 0);
        continue;
      }
      if (edge[i] == 0) {
        line[x] = pixels[i];
        continue;
      }
      // The design beside it: its neighbours inside the design.
      int count = 0;
      int sum[3] = {0, 0, 0};
      for (int dy = -1; dy <= 1; ++dy) {
        for (int dx = -1; dx <= 1; ++dx) {
          const int nx = x + dx;
          const int ny = y + dy;
          if ((dx == 0 && dy == 0) || nx < 0 || ny < 0 || nx >= width || ny >= height) {
            continue;
          }
          const std::size_t n = at(nx, ny);
          if (state[n] != kSeeThrough && edge[n] == 0) {
            sum[0] += qRed(pixels[n]);
            sum[1] += qGreen(pixels[n]);
            sum[2] += qBlue(pixels[n]);
            ++count;
          }
        }
      }
      const QRgb design =
          count > 0 ? qRgb((sum[0] + count / 2) / count, (sum[1] + count / 2) / count, (sum[2] + count / 2) / count)
                    : pixels[i];
      line[x] = unmixedEdge(pixels[i], key, design, count > 0);
    }
  }
  return result.convertToFormat(QImage::Format_ARGB32_Premultiplied);
}

} // namespace mitcad
