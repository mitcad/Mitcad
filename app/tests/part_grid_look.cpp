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
//      no narrower than their minimum (about 18 characters for the field);
//   mitcad#5613: a tile's name whole in two lines at the default tile size
//      (broken between words, a longer one elided at its second line's
//      end), and the placeholder of a design without a picture (the
//      component icon, muted, centred, at least 3:1 on both themes) told
//      apart from a loading tile;
//   mitcad#5651: a whole library's tile without a picture shows the library
//      icon in the same way, apart from the component icon.
//   9. the Groups list (GroupListTree, mitcad#5611), on MitCad's light and
//      dark palettes with a pure red highlight and on a style that frames
//      the current cell in pure red: a selected row (a top-level one and a
//      subgroup's) and a current row with nothing selected show no red
//      pixel; the selected row is the band, inset from the list's side and
//      with a rounded corner; the current row unselected has no frame or
//      fill across it. A plain tree shows the red in both, which proves
//      the check sees it.
// The run's palette is put back.
#include "UnitTests.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <initializer_list>
#include <memory>
#include <vector>

#include <QApplication>
#include <QBoxLayout>
#include <QCheckBox>
#include <QColor>
#include <QComboBox>
#include <QFont>
#include <QFontMetrics>
#include <QImage>
#include <QItemSelectionModel>
#include <QLabel>
#include <QLayout>
#include <QLineEdit>
#include <QPainter>
#include <QPalette>
#include <QProxyStyle>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOption>
#include <QTreeWidget>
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

// Item 9: the palette's highlight and the style's focus frame, pure red.
const QColor kRed(255, 0, 0);

// A style that frames the current cell square in pure red, as a platform
// style marks a current row (mitcad#5611).
class FocusFrameStyle : public QProxyStyle {
public:
  using QProxyStyle::QProxyStyle;

  void drawPrimitive(PrimitiveElement element, const QStyleOption* option, QPainter* painter,
                     const QWidget* widget) const override {
    if (element == PE_FrameFocusRect) {
      painter->save();
      painter->setPen(kRed);
      painter->setBrush(Qt::NoBrush);
      painter->drawRect(option->rect.adjusted(0, 0, -1, -1));
      painter->restore();
      return;
    }
    QProxyStyle::drawPrimitive(element, option, painter, widget);
  }
};

int redPixels(const QImage& image) {
  int count = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      if (distance(image.pixelColor(x, y), kRed) <= 24) {
        ++count;
      }
    }
  }
  return count;
}

void groupListTests(bool dark) {
  QPalette palette = mitcad::themePalette(dark);
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    palette.setColor(group, QPalette::Highlight, kRed);
  }
  QApplication::setPalette(palette);
  const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
  // Over the run's own style (Qt's portable one on the offscreen platform).
  FocusFrameStyle style(QStyleFactory::create(QApplication::style()->name()));
  for (const bool banded : {true, false}) {
    for (const bool selected : {true, false}) {
      for (const bool subgroup : {false, true}) {
        const std::unique_ptr<QTreeWidget> list(banded ? new mitcad::GroupListTree : new QTreeWidget);
        list->setStyle(&style);
        list->setHeaderHidden(true);
        list->setColumnCount(1);
        list->setRootIsDecorated(true);
        list->resize(240, 120);
        auto* all = new QTreeWidgetItem(list.get(), {QStringLiteral("All components (4)")});
        auto* shop = new QTreeWidgetItem(list.get(), {QStringLiteral("Workshop (4)")});
        auto* bins = new QTreeWidgetItem(shop, {QStringLiteral("Storage (4)")});
        shop->setExpanded(true);
        QTreeWidgetItem* chosen = subgroup ? bins : all;
        list->show();
        list->activateWindow();
        QApplication::processEvents();
        list->setFocus(Qt::OtherFocusReason);
        QApplication::processEvents();
        if (selected) {
          list->setCurrentItem(chosen);
        } else {
          list->setCurrentItem(chosen, 0, QItemSelectionModel::NoUpdate);
          list->clearSelection();
        }
        const QString name =
            QStringLiteral("%1 %2 Groups list, %3 %4")
                .arg(theme, banded ? QStringLiteral("banded") : QStringLiteral("plain"),
                     subgroup ? QStringLiteral("a subgroup's row") : QStringLiteral("a top-level row"),
                     selected ? QStringLiteral("selected") : QStringLiteral("current, nothing selected"));
        CHECK(list->hasFocus(), name + QStringLiteral(": no focus, so no current-row mark to check"));
        // The whole list (its pending resize lays out the viewport), then the
        // viewport's part of it.
        const QImage whole = list->grab().toImage();
        const QImage image = whole.isNull() ? QImage() : whole.copy(list->viewport()->geometry());
        CHECK(!image.isNull(), name);
        if (image.isNull()) {
          continue;
        }
        if (!banded) {
          // The style's square highlight or focus frame: what the check finds.
          CHECK(redPixels(image) > 0, name + QStringLiteral(": no red to find"));
          continue;
        }
        CHECK(redPixels(image) == 0, name + QStringLiteral(": %1 pixel(s) of the style's highlight or focus frame")
                                                .arg(redPixels(image)));
        const QRect rect = list->visualItemRect(chosen);
        const int mid = rect.center().y();
        const QColor base = palette.color(QPalette::Base);
        const QColor edge = image.pixelColor(0, mid);
        const QColor inside = image.pixelColor(image.width() - 6, mid);
        CHECK(distance(edge, base) <= 2, name + QStringLiteral(": the row reaches the list's side (%1)").arg(edge.name()));
        if (!selected) {
          // No square band or frame of the style's across the current row.
          CHECK(distance(inside, base) <= 2, name + QStringLiteral(": %1 across the current row").arg(inside.name()));
          continue;
        }
        CHECK(distance(inside, base) > 8, name + QStringLiteral(": no band (%1 on %2)").arg(inside.name(), base.name()));
        CHECK(inside.blue() > inside.red(), name + QStringLiteral(": the band %1 is not the accent's").arg(inside.name()));
        // Rounded: the band's top corner is nearer the list's base than the
        // band.
        const QColor corner = image.pixelColor(mitcad::panel::kRowInset, rect.top() + 1);
        CHECK(distance(corner, base) < distance(corner, inside),
              name + QStringLiteral(": the corner %1 is square (the band %2)").arg(corner.name(), inside.name()));
      }
    }
  }
}

// mitcad#5613: a library's names sharing a leading word show whole at the
// default tile size, in two lines broken between words; a longer name is
// elided only at the end of its second line. With the application's font
// and larger text sizes (Preferences' text size): the tile widens with the
// text.
void tileNameTests(const QFont& font) {
  const QFontMetrics metrics(font);
  const int width = mitcad::tileTextWidth(mitcad::kDefaultTileSize, metrics);
  CHECK(mitcad::tileBox(mitcad::kDefaultTileSize, metrics).height() >=
            mitcad::kDefaultTileSize + 3 * metrics.height(),
        QStringLiteral("the tile has no room for two name lines and the sizes"));
  const auto fits = [&](const QStringList& lines, const QString& name) {
    for (const QString& line : lines) {
      CHECK(metrics.horizontalAdvance(line) <= width,
            name + QStringLiteral(": the line \"%1\" is %2 px of %3")
                       .arg(line)
                       .arg(metrics.horizontalAdvance(line))
                       .arg(width));
    }
  };
  for (const QString& name : {QStringLiteral("Gridfinity Bin"), QStringLiteral("Gridfinity Baseplate"),
                              QStringLiteral("Gridfinity Drawer Baseplate"), QStringLiteral("Gridfinity Carry Case")}) {
    const QStringList lines = mitcad::tileNameLines(name, font, width);
    const QString at = QStringLiteral(" (%1 px text, %2 px wide)").arg(metrics.height()).arg(width);
    CHECK(!lines.isEmpty() && lines.size() <= 2, name + at + QStringLiteral(": %1 lines").arg(lines.size()));
    CHECK(lines.join(QLatin1Char(' ')) == name,
          name + at + QStringLiteral(": shown as \"%1\"").arg(lines.join(QStringLiteral(" / "))));
    fits(lines, name);
  }
  // A short name: one line.
  CHECK(mitcad::tileNameLines(QStringLiteral("Bin"), font, width) == QStringList{QStringLiteral("Bin")},
        QStringLiteral("a short name not on one line"));
  CHECK(mitcad::tileNameLines(QString(), font, width).isEmpty(), QStringLiteral("an empty name has lines"));
  // Longer than two lines: the first line whole words, the second elided at
  // its end.
  const QString longName =
      QStringLiteral("Gridfinity Drawer Baseplate with magnet holes, screw holes and a lip for stacking");
  const QStringList lines = mitcad::tileNameLines(longName, font, width);
  CHECK(lines.size() == 2, QStringLiteral("a long name in %1 lines").arg(lines.size()));
  if (lines.size() == 2) {
    CHECK(longName.startsWith(lines.at(0) + QLatin1Char(' ')),
          QStringLiteral("the first line \"%1\" not broken between words").arg(lines.at(0)));
    // Qt elides with U+2026 when the font's first face has it, else with
    // three dots (the Windows unit tests' font).
    CHECK(lines.at(1).endsWith(QChar(0x2026)) || lines.at(1).endsWith(QStringLiteral("...")),
          QStringLiteral("the second line \"%1\" not elided").arg(lines.at(1)));
  }
  fits(lines, longName);
  // One word wider than a line: broken where it has to be, still in the
  // width.
  const QString word = QStringLiteral("Gridfinityhalfgridbaseplatewithmagnets");
  const QStringList broken = mitcad::tileNameLines(word, font, width);
  CHECK(broken.size() == 2, QStringLiteral("a long word in %1 lines").arg(broken.size()));
  fits(broken, word);
}

// The strongest contrast of `image`'s pixels in `area` against `background`.
double strongestContrast(const QImage& image, const QRect& area, const QColor& background) {
  double strongest = 1.0;
  for (int y = area.top(); y <= area.bottom(); ++y) {
    for (int x = area.left(); x <= area.right(); ++x) {
      strongest = std::max(strongest, mitcad::contrastRatio(image.pixelColor(x, y), background));
    }
  }
  return strongest;
}

// mitcad#5613: a design without a picture shows the component icon, muted
// but at least 3:1 on the tile, centred, on both themes, and differs from a
// tile whose picture is still being read (the plain faint square).
// mitcad#5651: a whole library to get shows the library icon the same way
// (muted, centred, at least 3:1, apart from a loading tile), and it is not
// the component icon; a component of a library not fetched yet keeps the
// component icon.
void placeholderLook(const QString& icon);

void placeholderTests() {
  CHECK(mitcad::noPictureIcon(false, true) == QStringLiteral("component"), QStringLiteral("a design's icon"));
  CHECK(mitcad::noPictureIcon(true, true) == QStringLiteral("component"),
        QStringLiteral("a component of a library to get"));
  CHECK(mitcad::noPictureIcon(true, false) == QStringLiteral("library"), QStringLiteral("a whole library to get"));
  const QPalette kept = QApplication::palette();
  for (const bool dark : {false, true}) {
    const QPalette palette = mitcad::themePalette(dark);
    QApplication::setPalette(palette);
    const int size = mitcad::kDefaultTileSize;
    const QRect area(0, 0, size, size);
    const QColor background = palette.color(QPalette::Base);
    // The default (no name) is the component icon.
    QImage plain(area.size(), QImage::Format_ARGB32_Premultiplied);
    plain.fill(background);
    QImage named(area.size(), QImage::Format_ARGB32_Premultiplied);
    named.fill(background);
    QImage library(area.size(), QImage::Format_ARGB32_Premultiplied);
    library.fill(background);
    QPainter drawn(&plain);
    mitcad::paintNoPicture(&drawn, area);
    drawn.end();
    drawn.begin(&named);
    mitcad::paintNoPicture(&drawn, area, QStringLiteral("component"));
    drawn.end();
    drawn.begin(&library);
    mitcad::paintNoPicture(&drawn, area, QStringLiteral("library"));
    drawn.end();
    const QString themeName = dark ? QStringLiteral("dark") : QStringLiteral("light");
    CHECK(plain == named, themeName + QStringLiteral(": the default placeholder is not the component icon"));
    int apart = 0;
    for (int y = 0; y < size; ++y) {
      for (int x = 0; x < size; ++x) {
        if (distance(named.pixelColor(x, y), library.pixelColor(x, y)) > 24) {
          ++apart;
        }
      }
    }
    CHECK(apart > size, themeName + QStringLiteral(": the library placeholder looks as the component one (%1 px differ)")
                            .arg(apart));
  }
  QApplication::setPalette(kept);
  placeholderLook(QStringLiteral("component"));
  placeholderLook(QStringLiteral("library"));
}

// The placeholder with `icon` on both themes: muted, centred, at least 3:1,
// told apart from the loading square.
void placeholderLook(const QString& icon) {
  const QPalette kept = QApplication::palette();
  for (const bool dark : {false, true}) {
    const QPalette palette = mitcad::themePalette(dark);
    QApplication::setPalette(palette);
    const QString theme = (dark ? QStringLiteral("dark, ") : QStringLiteral("light, ")) + icon;
    const int size = mitcad::kDefaultTileSize;
    const QRect area(0, 0, size, size);
    const QColor background = palette.color(QPalette::Base);
    QImage none(area.size(), QImage::Format_ARGB32_Premultiplied);
    none.fill(background);
    QPainter painter(&none);
    mitcad::paintNoPicture(&painter, area, icon);
    painter.end();
    QImage loading(area.size(), QImage::Format_ARGB32_Premultiplied);
    loading.fill(background);
    painter.begin(&loading);
    mitcad::paintLoadingPicture(&painter, area);
    painter.end();
    const double strongest = strongestContrast(none, area, background);
    CHECK(strongest >= 3.0, theme + QStringLiteral(": the no-picture icon at %1:1").arg(strongest, 0, 'f', 2));
    // Muted: not the full strength of the text on the tile.
    const double text = mitcad::contrastRatio(palette.color(QPalette::Text), background);
    CHECK(strongest < text, theme + QStringLiteral(": the icon %1:1 as strong as the text %2:1")
                                        .arg(strongest, 0, 'f', 2)
                                        .arg(text, 0, 'f', 2));
    // Centred: the icon's marks within the middle half, the corners empty.
    const QRect middle(size / 4 - 1, size / 4 - 1, size / 2 + 2, size / 2 + 2);
    CHECK(strongestContrast(none, middle, background) == strongest, theme + QStringLiteral(": the icon not centred"));
    CHECK(distance(none.pixelColor(2, 2), background) <= 2, theme + QStringLiteral(": the corner is drawn"));
    // Told apart from the loading square: its marks are where the loading
    // square is plain.
    int differing = 0;
    for (int y = middle.top(); y <= middle.bottom(); ++y) {
      for (int x = middle.left(); x <= middle.right(); ++x) {
        if (distance(none.pixelColor(x, y), loading.pixelColor(x, y)) > 24) {
          ++differing;
        }
      }
    }
    CHECK(differing > size, theme + QStringLiteral(": the no-picture tile looks as a loading one (%1 px differ)")
                                        .arg(differing));
    // The loading square has no icon: one even fill in its middle.
    CHECK(distance(loading.pixelColor(size / 2, size / 2), loading.pixelColor(size / 3, size / 3)) <= 2,
          theme + QStringLiteral(": the loading square is not plain"));
  }
  QApplication::setPalette(kept);
}

} // namespace

int partGridLookTests() {
  tileTests();
  searchRowTests();
  tileNameTests(QApplication::font());
  for (const int pixels : {12, 16, 22}) {
    QFont larger = QApplication::font();
    larger.setPixelSize(pixels);
    tileNameTests(larger);
  }
  placeholderTests();
  {
    const QPalette kept = QApplication::palette();
    groupListTests(false);
    groupListTests(true);
    QApplication::setPalette(kept);
  }
  return failures;
}
MITCAD_UNIT_TEST(partGridLookTests);
