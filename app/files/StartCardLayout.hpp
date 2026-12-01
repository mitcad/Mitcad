// SPDX-License-Identifier: MIT
#pragma once

// A design's card in the Start page's Cards view (mitcad#2862, GitHub
// mitcad/Mitcad#909; the page is files/StartPage, app/COMMANDS.md "The Start
// tab"): where each of its parts goes, so that none covers another.
//
//   +--------------------------------------------------+
//   | name, across the card's width            (star)  |   the header row
//   | +-----------+  [TYPE]                            |
//   | |  preview  |  ! warning, wrapped (missing only)  |
//   | |           |  folder  location, elided           |
//   | +-----------+  clock   when (present only)        |
//   | [Remove]   (a missing file's, below its picture)  |
//   +--------------------------------------------------+
//
// The name has the row across the top up to the star's hit area, which is
// its own. A missing file's warning is wrapped, never elided, in its own
// rectangle; the location elides within its own row; Remove sits below the
// picture (a missing file has no preview, only the warning icon), never over
// the location. Every card of the view has the same height: what a missing
// file's card needs at the narrowest card (kCardMinWidth) with the fonts
// and the translated texts in use, so a wider card always has room.
// Plain Qt Gui, for app.unit.

#include <QFontMetrics>
#include <QRect>
#include <QSize>
#include <QString>

namespace mitcad::start {

// The narrowest card of the Cards view (its minimumSizeHint's width).
constexpr int kCardMinWidth = 300;
// The picture's least width and height (3:2, as the previews a save writes).
constexpr int kCardPictureWidth = 132;
constexpr int kCardPictureHeight = 88;
// The pin star's size.
constexpr int kCardStarSize = 18;
// The small icons before the warning, the location and the time.
constexpr int kCardGlyph = 16;

// What a card's layout depends on besides its size.
struct CardMetrics {
  QFontMetrics name;  // the name's font (bold, a little larger)
  QFontMetrics small; // the type's, the warning's, the location's, the time's
  QString warning;    // the missing file's warning, as translated
  QSize removeHint;   // the Remove button's size hint
};

struct CardLayout {
  QRect name;        // the header row's name, left of the star's hit area
  QRect star;        // the star as painted
  QRect starHit;     // the star's hit area (presses there pin, never open)
  QRect picture;     // the preview, or the type's or the warning's icon
  QRect type;        // the type pill's row (the pill as wide as its text)
  QRect warningIcon; // a missing file's: the warning icon …
  QRect warning;     // … and its text, every wrapped line of it
  int warningFlags = Qt::TextWordWrap; // how it is wrapped (drawText's flags)
  QRect folderIcon;  // the location's icon and text (elided in the middle)
  QRect location;
  QRect openedIcon; // a present file's: when it was opened or changed
  QRect opened;
  QRect remove;          // a missing file's Remove
  int detailsBottom = 0; // the last pixel row of the details
};

// The rectangles of a card `width` x `height` (missing: the file is gone).
CardLayout cardLayout(int width, int height, const CardMetrics& metrics, bool missing);

// The height of every card of the Cards view (see above).
int cardHeight(const CardMetrics& metrics);

// The title a card shows: the file's name without its last suffix when the
// type pill (`type`, the suffix in capitals) already names it, so
// "gear.v2.mitcad" with MITCAD shows "gear.v2"; a name without a suffix, a
// suffix the pill does not show, or a name that is only a suffix
// (".mitcad") stays whole. The tooltip keeps the full path.
QString cardTitle(const QString& name, const QString& type);

} // namespace mitcad::start
