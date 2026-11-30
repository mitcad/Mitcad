// SPDX-License-Identifier: MIT
// The part grid's look (mitcad#2727, library/PartGridLook.hpp):
//   4. a selected tile: the band over the tile's background is inset from
//      the tile's sides, is none of the palette's highlight (pure red
//      here), and the tile's name is at least 4.5:1 on it, on MitCad's
//      light and dark palettes and on palettes like the macOS system's
//      (white highlighted text, a light grey highlight of an inactive
//      list); the count badge's text is at least 4.5:1 on its fill;
//   8. the search rows at their smallest width (keepMinimumWidth of a host
//      asked for less than its rows need): "Show items without a license"
//      as wide as its text needs, the license list and the search field
//      no narrower than their minimum (about 18 characters for the field).
// The run's palette is put back.
#include "UnitTests.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <vector>

#include <QApplication>
#include <QBoxLayout>
#include <QCheckBox>
#include <QColor>
#include <QComboBox>
#include <QImage>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QPainter>
#include <QPalette>
#include <QRect>
#include <QString>
#include <QWidget>

#include "framework/Theme.hpp"
#include "framework/WindowStyle.hpp"
#include "library/PartGridLook.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& detail) {
  if (!condition) {
    std::fprintf(stderr, "part_grid_look.cpp:%d: check failed: %s (%s)\n", line, expression, qPrintable(detail));
    ++failures;
  }
}

#define CHECK(expr, detail) check((expr), #expr, __LINE__, (detail))

int distance(const QColor& a, const QColor& b) {
  return std::max({std::abs(a.red() - b.red()), std::abs(a.green() - b.green()), std::abs(a.blue() - b.blue())});
}

struct NamedPalette {
  QString name;
  QPalette palette;
};

// A palette like the macOS system's, with its white highlighted text on a
// light grey highlight (an inactive list's); the highlight pure red where
// `red`, so that a band in it shows.
QPalette systemLike(bool dark, bool red) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Window, dark ? QColor(0x1e, 0x1e, 0x1e) : QColor(0xec, 0xec, 0xec));
    palette.setColor(group, QPalette::Base, dark ? QColor(0x17, 0x17, 0x17) : QColor(0xff, 0xff, 0xff));
    palette.setColor(group, QPalette::Text, dark ? QColor(0xff, 0xff, 0xff) : QColor(0x00, 0x00, 0x00));
    palette.setColor(group, QPalette::Highlight, red ? QColor(255, 0, 0) : QColor(0xd4, 0xd4, 0xd4));
    palette.setColor(group, QPalette::HighlightedText, QColor(Qt::white));
  }
  return palette;
}

void tileTests() {
  const QPalette kept = QApplication::palette();
  const std::vector<NamedPalette> palettes = {
      {QStringLiteral("MitCad's light palette"), mitcad::themePalette(false)},
      {QStringLiteral("MitCad's dark palette"), mitcad::themePalette(true)},
      {QStringLiteral("a light system palette"), systemLike(false, false)},
      {QStringLiteral("a dark system palette"), systemLike(true, false)},
      {QStringLiteral("a light palette with a red highlight"), systemLike(false, true)},
      {QStringLiteral("a dark palette with a red highlight"), systemLike(true, true)}};
  for (const NamedPalette& named : palettes) {
    // The band's accent follows the application palette's theme.
    QApplication::setPalette(named.palette);
    const QRect tile(0, 0, 120, 150);
    QImage image(tile.size(), QImage::Format_ARGB32_Premultiplied);
    const QColor background = named.palette.color(QPalette::Base);
    image.fill(background);
    QPainter painter(&image);
    mitcad::paintTileSelection(&painter, tile);
    painter.end();
    const QColor band = image.pixelColor(tile.center());
    const QColor edge = image.pixelColor(0, tile.center().y());
    CHECK(distance(edge, background) <= 2, named.name + QStringLiteral(": the band reaches the tile's side"));
    CHECK(distance(band, background) > 8, named.name + QStringLiteral(": no band"));
    CHECK(distance(band, QColor(255, 0, 0)) > 60, named.name + QStringLiteral(": the band is the highlight"));
    const QColor name = mitcad::tileNameColour(named.palette);
    CHECK(mitcad::contrastRatio(name, band) >= 4.5,
          named.name + QStringLiteral(": the name %1 on the band %2, %3:1")
                           .arg(name.name(), band.name())
                           .arg(mitcad::contrastRatio(name, band), 0, 'f', 2));
    const QColor fill = mitcad::tileBadgeFill(named.palette);
    const QColor text = mitcad::tileBadgeText(named.palette);
    CHECK(mitcad::contrastRatio(text, fill) >= 4.5,
          named.name + QStringLiteral(": the badge's %1 on %2").arg(text.name(), fill.name()));
  }
  QApplication::setPalette(kept);
}

void searchRowTests() {
  QWidget host;
  auto* label = new QLabel(QStringLiteral("&Search:"));
  auto* search = new QLineEdit;
  search->setClearButtonEnabled(true);
  search->setPlaceholderText(QStringLiteral("Search: name, standard, size, tag (e.g. 4762, washer, M5)"));
  auto* filters = new QWidget;
  QBoxLayout* rows = mitcad::makeSearchRows(label, search, filters);
  auto* license = new QComboBox;
  license->addItems({QStringLiteral("Accepted licenses"), QStringLiteral("Any license")});
  auto* unlicensed = new QCheckBox(QStringLiteral("Show items &without a license"));
  mitcad::addSearchFilter(filters, license);
  mitcad::addSearchFilter(filters, unlicensed);
  auto* layout = new QVBoxLayout(&host);
  layout->addLayout(rows);
  // Asked for less than the rows need, as Browse Components' grid was.
  mitcad::keepMinimumWidth(&host, 40);
  CHECK(host.minimumWidth() >= host.minimumSizeHint().width(), QStringLiteral("the minimum below the rows' need"));
  host.resize(host.minimumWidth(), host.minimumSizeHint().height());
  // A pending resize goes to the layout when the host is grabbed.
  host.grab();
  layout->activate();
  CHECK(unlicensed->width() >= unlicensed->sizeHint().width(),
        QStringLiteral("the check box %1 px of %2").arg(unlicensed->width()).arg(unlicensed->sizeHint().width()));
  CHECK(license->width() >= license->minimumSizeHint().width(),
        QStringLiteral("the license list %1 px of %2").arg(license->width()).arg(license->minimumSizeHint().width()));
  const int wanted = mitcad::searchFieldMinimumWidth(search);
  CHECK(wanted >= search->fontMetrics().horizontalAdvance(QStringLiteral("x")) * 18, QStringLiteral("18 characters"));
  CHECK(search->width() >= wanted, QStringLiteral("the search field %1 px of %2").arg(search->width()).arg(wanted));
  // The filters under the search, left-aligned in their row.
  CHECK(filters->geometry().top() >= search->geometry().bottom(), QStringLiteral("the filters beside the search"));
  CHECK(license->geometry().left() <= unlicensed->geometry().left(), QStringLiteral("the filters' order"));
}

} // namespace

int partGridLookTests() {
  tileTests();
  searchRowTests();
  return failures;
}
MITCAD_UNIT_TEST(partGridLookTests);
