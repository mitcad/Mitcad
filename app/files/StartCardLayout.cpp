// SPDX-License-Identifier: MIT
#include "StartCardLayout.hpp"

#include <algorithm>
#include <initializer_list>

#include <QPoint>

namespace mitcad::start {
namespace {

constexpr int kPad = 10;   // the picture and the header from the card's edges
constexpr int kInset = 12; // the texts and the star from the card's sides
constexpr int kGap = 8;    // between the rows
constexpr int kStarHitMargin = 6;
constexpr int kPictureGap = 14;   // between the picture and the details
constexpr int kRemoveGap = 6;     // between a missing file's icon and Remove
constexpr int kTallEnough = 1 << 20; // a height that never limits the layout

} // namespace

CardLayout cardLayout(int width, int height, const CardMetrics& metrics, bool missing) {
  CardLayout layout;
  // The header row: the name across the card, the star at its right end.
  const int header = std::max(metrics.name.height(), kCardStarSize) + 4;
  layout.star = QRect(width - kInset - kCardStarSize, kPad + (header - kCardStarSize) / 2, kCardStarSize, kCardStarSize);
  layout.starHit = layout.star.adjusted(-kStarHitMargin, -kStarHitMargin, kStarHitMargin, kStarHitMargin);
  layout.name = QRect(kInset, kPad, std::max(10, layout.starHit.left() - 4 - kInset), header);

  // The picture column, Remove below a missing file's icon.
  const int bodyTop = kPad + header + kGap;
  const int bodyBottom = height - kPad; // the first row below the body
  const int pictureWidth = std::max(kCardPictureWidth, metrics.removeHint.width());
  if (missing) {
    layout.remove = QRect(QPoint(kPad, bodyBottom - metrics.removeHint.height()), metrics.removeHint);
    layout.picture = QRect(kPad, bodyTop, pictureWidth, std::max(0, layout.remove.top() - kRemoveGap - bodyTop));
  } else {
    layout.picture = QRect(kPad, bodyTop, pictureWidth, std::max(0, bodyBottom - bodyTop));
  }

  // The details right of the picture, one row below the other.
  const int left = kPad + pictureWidth + kPictureGap;
  const int right = width - kInset;
  const int textLeft = left + kCardGlyph + 8;
  const int textRoom = std::max(10, right - textLeft);
  // A row of an icon and a line of text: as high as the larger of them.
  const int row = std::max(kCardGlyph + 4, metrics.small.height());
  const int glyphDown = (row - kCardGlyph) / 2;
  int top = bodyTop;
  const int pillHeight = metrics.small.height() + 4;
  layout.type = QRect(left, top, std::max(10, right - left), pillHeight);
  top += pillHeight + kGap;
  if (missing) {
    // Wrapped at the words, at any character when one word is wider than
    // the room: every line of it shows.
    QRect wrapped = metrics.small.boundingRect(QRect(0, 0, textRoom, kTallEnough), Qt::TextWordWrap, metrics.warning);
    if (wrapped.width() > textRoom) {
      layout.warningFlags = Qt::TextWrapAnywhere;
      wrapped = metrics.small.boundingRect(QRect(0, 0, textRoom, kTallEnough), Qt::TextWrapAnywhere, metrics.warning);
    }
    // The first line beside the icon, as the rows below have theirs.
    const int textTop = top + (row - metrics.small.height()) / 2;
    layout.warningIcon = QRect(left, top + glyphDown, kCardGlyph, kCardGlyph);
    layout.warning = QRect(textLeft, textTop, textRoom, std::max(wrapped.height(), metrics.small.height()));
    top = std::max(top + row - 1, layout.warning.bottom()) + 1 + kGap;
  }
  layout.folderIcon = QRect(left, top + glyphDown, kCardGlyph, kCardGlyph);
  layout.location = QRect(textLeft, top, textRoom, row);
  layout.detailsBottom = layout.location.bottom();
  if (!missing) {
    top += row + kGap;
    layout.openedIcon = QRect(left, top + glyphDown, kCardGlyph, kCardGlyph);
    layout.opened = QRect(textLeft, top, textRoom, row);
    layout.detailsBottom = layout.opened.bottom();
  }
  return layout;
}

int cardHeight(const CardMetrics& metrics) {
  int needed = 0;
  for (const bool missing : {false, true}) {
    const CardLayout layout = cardLayout(kCardMinWidth, kTallEnough, metrics, missing);
    needed = std::max(needed, layout.detailsBottom + 1 + kPad);
    // The picture's least height; a missing file's icon (half of it) and
    // Remove below it.
    const int picture =
        missing ? kCardPictureHeight / 2 + kRemoveGap + metrics.removeHint.height() : kCardPictureHeight;
    needed = std::max(needed, layout.picture.top() + picture + kPad);
  }
  return needed;
}

QString cardTitle(const QString& name, const QString& type) {
  const qsizetype dot = name.lastIndexOf(QLatin1Char('.'));
  if (dot <= 0 || dot == name.size() - 1) {
    return name;
  }
  if (name.mid(dot + 1).toUpper() != type) {
    return name;
  }
  return name.left(dot);
}

} // namespace mitcad::start
