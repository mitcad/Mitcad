// SPDX-License-Identifier: MIT
// The Start page's design cards in the Cards view (mitcad#2862, GitHub
// mitcad/Mitcad#909, files/StartCardLayout.hpp): at the narrowest card and
// wider ones, with the English warning and longer translated ones (one with
// no spaces at all), a short and a long Remove label and a larger font, the
// whole missing-file warning fits its own rectangle and is clear of the
// location; Remove covers neither the location nor the warning nor the
// picture; the location keeps a row of its own; the name has the row across
// the top, clear of the star's hit area; and every part stays inside the
// card, whose height is the same for a missing and a present file. The
// title drops the suffix the type pill shows, and only that.
#include "UnitTests.hpp"
#include "files/StartCardLayout.hpp"

#include <cstdio>
#include <initializer_list>

#include <QApplication>
#include <QFont>
#include <QFontMetrics>
#include <QRect>
#include <QSize>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "start_card_layout.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QFont scaled(const QFont& base, double scale, bool bold) {
  QFont font = base;
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * scale);
  } else if (font.pixelSize() > 0) {
    font.setPixelSize(static_cast<int>(font.pixelSize() * scale + 0.5));
  }
  font.setBold(bold);
  return font;
}

bool inside(const QRect& part, int width, int height) { return QRect(0, 0, width, height).contains(part); }

void titleTests() {
  CHECK(start::cardTitle(QStringLiteral("gear.mitcad"), QStringLiteral("MITCAD")) == QStringLiteral("gear"));
  CHECK(start::cardTitle(QStringLiteral("Bracket.STEP"), QStringLiteral("STEP")) == QStringLiteral("Bracket"));
  // Several dots: only the last suffix goes.
  CHECK(start::cardTitle(QStringLiteral("gear.v2.final.mitcad"), QStringLiteral("MITCAD")) ==
        QStringLiteral("gear.v2.final"));
  // No suffix (the pill says FILE): the name stays.
  CHECK(start::cardTitle(QStringLiteral("notes"), QStringLiteral("FILE")) == QStringLiteral("notes"));
  CHECK(start::cardTitle(QStringLiteral("notes."), QStringLiteral("FILE")) == QStringLiteral("notes."));
  // Only a suffix: nothing would be left, the name stays.
  CHECK(start::cardTitle(QStringLiteral(".mitcad"), QStringLiteral("MITCAD")) == QStringLiteral(".mitcad"));
  // A suffix the pill does not show stays.
  CHECK(start::cardTitle(QStringLiteral("plate.v2"), QStringLiteral("MITCAD")) == QStringLiteral("plate.v2"));
  CHECK(start::cardTitle(QString(), QStringLiteral("FILE")).isEmpty());
}

void layoutTests(const QFont& base, const QString& warning, const QSize& removeHint) {
  const start::CardMetrics metrics{QFontMetrics(scaled(base, 1.08, true)), QFontMetrics(scaled(base, 0.92, false)),
                                   warning, removeHint};
  const int height = start::cardHeight(metrics);
  CHECK(height > 0);
  for (const int width : {start::kCardMinWidth, 380, 640}) {
    for (const bool missing : {false, true}) {
      const start::CardLayout card = start::cardLayout(width, height, metrics, missing);
      // The header row: the name from the card's left side, beside the
      // star's hit area and above everything else.
      CHECK(inside(card.starHit, width, height));
      CHECK(card.starHit.contains(card.star));
      CHECK(card.star.width() == start::kCardStarSize && card.star.height() == start::kCardStarSize);
      CHECK(!card.name.intersects(card.starHit));
      CHECK(card.name.left() <= card.picture.left() + 4);
      CHECK(card.name.width() >= width - 70);
      CHECK(card.name.height() >= metrics.name.height());
      CHECK(card.name.bottom() < card.picture.top());
      CHECK(card.name.bottom() < card.type.top());
      CHECK(card.starHit.bottom() < card.type.top());
      // The picture and the details beside it, inside the card.
      CHECK(inside(card.picture, width, height));
      CHECK(card.picture.width() >= start::kCardPictureWidth);
      CHECK(card.type.left() > card.picture.right());
      CHECK(card.type.height() >= metrics.small.height());
      CHECK(inside(card.type, width, height));
      CHECK(inside(card.location, width, height));
      CHECK(inside(card.folderIcon, width, height));
      CHECK(card.location.left() > card.folderIcon.right());
      CHECK(card.location.height() >= metrics.small.height());
      CHECK(card.location.width() >= 80);
      CHECK(card.location.top() > card.type.bottom());
      CHECK(card.detailsBottom < height);
      if (missing) {
        // The whole warning: every line fits its rectangle.
        const QRect needed = metrics.small.boundingRect(QRect(0, 0, card.warning.width(), 1 << 20),
                                                        card.warningFlags, warning);
        CHECK(needed.width() <= card.warning.width());
        CHECK(needed.height() <= card.warning.height());
        CHECK(inside(card.warning, width, height));
        CHECK(inside(card.warningIcon, width, height));
        CHECK(card.warning.top() > card.type.bottom());
        CHECK(!card.warning.intersects(card.location));
        CHECK(!card.warning.intersects(card.folderIcon));
        CHECK(!card.warningIcon.intersects(card.folderIcon));
        // Remove: its full size, inside the card, over nothing else.
        CHECK(card.remove.size() == removeHint);
        CHECK(inside(card.remove, width, height));
        CHECK(!card.remove.intersects(card.location));
        CHECK(!card.remove.intersects(card.folderIcon));
        CHECK(!card.remove.intersects(card.warning));
        CHECK(!card.remove.intersects(card.type));
        CHECK(!card.remove.intersects(card.picture));
        CHECK(!card.remove.intersects(card.name));
        CHECK(!card.remove.intersects(card.starHit));
        // Room for the warning icon above it.
        CHECK(card.picture.height() >= 40);
        CHECK(card.opened.isNull());
      } else {
        CHECK(card.picture.height() >= start::kCardPictureHeight);
        CHECK(inside(card.opened, width, height));
        CHECK(inside(card.openedIcon, width, height));
        CHECK(card.opened.top() > card.location.bottom());
        CHECK(card.remove.isNull());
        CHECK(card.warning.isNull());
      }
    }
  }
}

} // namespace

int startCardLayoutTests() {
  titleTests();
  const QFont base = QApplication::font();
  QFont larger = base;
  if (larger.pointSizeF() > 0) {
    larger.setPointSizeF(larger.pointSizeF() * 1.5);
  } else if (larger.pixelSize() > 0) {
    larger.setPixelSize(larger.pixelSize() * 3 / 2);
  }
  const QString english = QStringLiteral("Missing: the file is not there");
  const QString longer = QStringLiteral("Fehlt: Die Datei ist an ihrem bisherigen Speicherort nicht mehr vorhanden");
  // No space to wrap at: wrapped at any character.
  const QString unbroken = QStringLiteral("Missingthefileisnotthereanymoreatitsearlierplace");
  for (const QFont& font : {base, larger}) {
    for (const QString& warning : {english, longer, unbroken}) {
      layoutTests(font, warning, QSize(76, 26));
      layoutTests(font, warning, QSize(150, 30));
    }
  }
  // A longer warning needs a taller card, never a cut one.
  const start::CardMetrics shortText{QFontMetrics(base), QFontMetrics(base), english, QSize(76, 26)};
  const start::CardMetrics longText{QFontMetrics(base), QFontMetrics(base), longer + QLatin1Char(' ') + longer,
                                    QSize(76, 26)};
  CHECK(start::cardHeight(longText) > start::cardHeight(shortText));
  return failures;
}
MITCAD_UNIT_TEST(startCardLayoutTests);
