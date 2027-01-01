// SPDX-License-Identifier: MIT
// The part grid's look (mitcad#2727, library/PartGridLook.hpp):
//   4. a selected tile: the band over the tile's background is inset from
//      the tile's sides, is none of the palette's highlight (pure red
//      here), and the tile's name is at least 4.5:1 on it, on MitCad's
//      light and dark palettes and on palettes like the macOS system's
//      (white highlighted text, a light grey highlight of an inactive
//      list); the count badge's text is at least 4.5:1 on its fill;
//   8. the search row and the filters (PartFilters, mitcad#7929) at their
//      smallest width (keepMinimumWidth of a host asked for less than its
//      rows need): the field no narrower than its minimum (about 18
//      characters), Filters, every chip, what is hidden with Show All and
//      the tiles' size whole in their row, and the panel's fields and check
//      boxes in the panel; the chips and their number as filters are set, ×
//      and Show All, and the row as high without a filter as with one;
//   mitcad#5613: a tile's name whole in two lines at the default tile size
//      (broken between words, a longer one elided at its second line's
//      end), and the placeholder of a design without a picture (the
//      component icon, muted, centred, at least 3:1 on both themes) told
//      apart from a loading tile;
//   mitcad#5851: a stored picture on the library's light tile colour (or
//      white) shows no light square on the dark theme's tile: its plain
//      background and an opening in the design see-through, the design's
//      smoothed edge unmixed (storedPictureTests).
//   mitcad#6093: the badge of a library for subscribers, whole in its tile
//      and clear of the star at every tile size and text size, its text at
//      least 4.5:1 on both themes, and in the details' picture's corner.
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

#include <QAbstractButton>
#include <QApplication>
#include <QBoxLayout>
#include <QCheckBox>
#include <QColor>
#include <QComboBox>
#include <QFont>
#include <QFontMetrics>
#include <QFrame>
#include <QImage>
#include <QItemSelectionModel>
#include <QLayout>
#include <QLineEdit>
#include <QList>
#include <QPainter>
#include <QPalette>
#include <QPoint>
#include <QProxyStyle>
#include <QPushButton>
#include <QRect>
#include <QSlider>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOption>
#include <QTreeWidget>
#include <QWidget>

#include "framework/Theme.hpp"
#include "framework/WindowStyle.hpp"
#include "library/PartFilters.hpp"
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

// The search row and the filters as a window has them (mitcad#7929).
struct FiltersHost {
  QWidget window;
  QLineEdit* search = new QLineEdit;
  mitcad::PartFilters* filters = new mitcad::PartFilters;
  QComboBox* units = new QComboBox;
  QComboBox* supplier = new QComboBox;
  QComboBox* license = new QComboBox;
  QCheckBox* pipes = new QCheckBox(QStringLiteral("Only components for &pipes"));
  QCheckBox* subscriber = new QCheckBox(QStringLiteral("Show Pro and &Enterprise libraries"));
  QSlider* size = new QSlider(Qt::Horizontal);
  QList<QList<QWidget*>> changes;

  FiltersHost() {
    search->setClearButtonEnabled(true);
    auto* layout = new QVBoxLayout(&window);
    layout->addLayout(mitcad::makeSearchRow(search, filters->button()));
    layout->addWidget(filters);
    layout->addStretch(1);
    units->setObjectName(QStringLiteral("units"));
    units->addItem(QStringLiteral("All"), QStringLiteral("both"));
    units->addItem(QStringLiteral("Metric only"), QStringLiteral("metric"));
    supplier->setObjectName(QStringLiteral("supplier"));
    supplier->addItem(QStringLiteral("All"), QString());
    supplier->addItem(QStringLiteral("Fasteners, Bolts & Fittings of the Whole North Ltd"), QStringLiteral("long"));
    license->setObjectName(QStringLiteral("license"));
    license->addItem(QStringLiteral("All"), QString());
    license->addItem(QStringLiteral("No license"), QStringLiteral(":none"));
    pipes->setObjectName(QStringLiteral("pipes"));
    filters->addChoice(QStringLiteral("U&nits:"), units, QStringLiteral("both"));
    filters->addChoice(QStringLiteral("Supplie&r:"), supplier, QString());
    filters->addChoice(QStringLiteral("&License:"), license, QString(), false);
    filters->addOption(subscriber);
    filters->addSwitch(pipes);
    size->setFixedWidth(120);
    filters->setTrailing(size);
    QObject::connect(filters, &mitcad::PartFilters::changed, &window,
                     [this](const QList<QWidget*>& fields) { changes.append(fields); });
  }

  QWidget* part(const char* name) { return window.findChild<QWidget*>(QLatin1String(name)); }
  bool shows(const char* name) {
    const QWidget* widget = part(name);
    return widget != nullptr && widget->isVisibleTo(&window);
  }
  void press(const char* name) {
    if (auto* button = qobject_cast<QAbstractButton*>(part(name))) {
      button->click();
    }
  }
  void lay(int width) {
    window.resize(width, 400);
    window.grab(); // a pending resize goes to the layout when it is grabbed
    window.layout()->activate();
  }
};

void filtersTests() {
  FiltersHost host;
  mitcad::PartFilters* filters = host.filters;
  host.lay(900);
  const int height = filters->height();
  CHECK(filters->countInUse() == 0 && !host.shows("unitsChip") && !host.shows("partPickerShowAll"),
        QStringLiteral("a chip without a filter"));

  // Each filter in use is a chip with its value, counted on the button.
  host.units->setCurrentIndex(1);
  host.license->setCurrentIndex(1);
  host.subscriber->setChecked(true);
  filters->setHiddenCount(6);
  host.lay(900);
  CHECK(filters->valuesInUse() == (QStringList{QStringLiteral("Metric only"), QStringLiteral("No license")}),
        filters->valuesInUse().join(QStringLiteral(", ")));
  CHECK(host.shows("unitsChip") && host.shows("licenseChip") && !host.shows("supplierChip") && !host.shows("pipesChip"),
        QStringLiteral("the chips"));
  CHECK(filters->button()->accessibleName().contains(QLatin1Char('2')), filters->button()->accessibleName());
  CHECK(host.shows("partPickerHidden") && host.shows("partPickerShowAll"), QStringLiteral("what is hidden"));
  // 4 px between the parts of the row (mitcad#7983).
  const auto gap = [&host](const char* left, const char* right) {
    return host.part(right)->x() - host.part(left)->geometry().right() - 1;
  };
  CHECK(gap("unitsChip", "licenseChip") == 4 && gap("licenseChip", "partPickerHidden") == 4 &&
            gap("partPickerHidden", "partPickerShowAll") == 4,
        QStringLiteral("the chips %1 px apart").arg(gap("unitsChip", "licenseChip")));
  CHECK(filters->height() == height,
        QStringLiteral("the row %1 px high without a filter, %2 with").arg(height).arg(filters->height()));

  // A chip's × takes that filter alone off, and says which.
  host.changes.clear();
  host.press("licenseChipRemove");
  CHECK(host.license->currentIndex() == 0 && host.units->currentIndex() == 1 && !host.shows("licenseChip"),
        QStringLiteral("the × of the license"));
  CHECK(host.changes.size() == 1 && host.changes.constFirst() == QList<QWidget*>{host.license},
        QStringLiteral("what the × changed"));

  // Show All, in the panel and in the row one action (mitcad#7983): every
  // filter to All at once; the check box that adds stays.
  const auto* inPanel = qobject_cast<QAbstractButton*>(host.part("partPickerFilterShowAll"));
  const auto* inRow = qobject_cast<QAbstractButton*>(host.part("partPickerShowAll"));
  CHECK(inPanel != nullptr && inRow != nullptr && inPanel->text() == inRow->text() &&
            inPanel->toolTip() == inRow->toolTip(),
        QStringLiteral("two names for Show All"));
  host.pipes->setChecked(true);
  CHECK(filters->countInUse() == 2 && host.shows("pipesChip"), QStringLiteral("the pipes' chip"));
  host.changes.clear();
  host.press("partPickerFilterShowAll");
  CHECK(filters->countInUse() == 0 && !host.pipes->isChecked() && host.units->currentIndex() == 0,
        QStringLiteral("a filter left after Show All"));
  CHECK(host.subscriber->isChecked(), QStringLiteral("Show All took libraries away"));
  CHECK(host.changes.size() == 1, QStringLiteral("Show All told %1 times").arg(host.changes.size()));
  host.units->setCurrentIndex(1);
  host.pipes->setChecked(true);
  host.press("partPickerShowAll");
  CHECK(filters->countInUse() == 0, QStringLiteral("a filter left after the row's Show All"));

  // An empty list has the button itself, with the same key: one at a time.
  filters->setListShowsAll(true);
  filters->setHiddenCount(4);
  CHECK(host.shows("partPickerHidden") && !host.shows("partPickerShowAll"), QStringLiteral("two Show All"));
  filters->setListShowsAll(false);
  CHECK(host.shows("partPickerShowAll"), QStringLiteral("Show All after the empty list"));

  CHECK(mitcad::correctedSearchText(QStringLiteral("screw")).contains(QStringLiteral("“screw”")),
        QStringLiteral("the corrected word's quotes"));

  // A filter the window does not have now is not in use.
  host.supplier->setCurrentIndex(1);
  filters->setOffered(host.supplier, false);
  CHECK(filters->countInUse() == 0 && !host.shows("supplierChip"), QStringLiteral("a filter not offered"));
}

void searchRowTests() {
  FiltersHost host;
  host.units->setCurrentIndex(1);
  host.supplier->setCurrentIndex(1);
  host.license->setCurrentIndex(1);
  host.pipes->setChecked(true);
  host.filters->setHiddenCount(1234);
  // Asked for less than the rows need, as Browse Components' grid was.
  mitcad::keepMinimumWidth(&host.window, 40);
  CHECK(host.window.minimumWidth() >= host.window.minimumSizeHint().width(),
        QStringLiteral("the minimum below the rows' need"));
  host.lay(host.window.minimumWidth());
  const int wanted = mitcad::searchFieldMinimumWidth(host.search);
  CHECK(wanted >= host.search->fontMetrics().horizontalAdvance(QStringLiteral("x")) * 18, QStringLiteral("18 characters"));
  CHECK(host.search->width() >= wanted,
        QStringLiteral("the search field %1 px of %2").arg(host.search->width()).arg(wanted));
  const QPushButton* button = host.filters->button();
  CHECK(button->width() >= button->sizeHint().width() && button->x() >= host.search->geometry().right(),
        QStringLiteral("Filters %1 px of %2").arg(button->width()).arg(button->sizeHint().width()));
  // Wrapped, none of the row's parts is cut or over another.
  QList<QRect> placed;
  for (const char* name : {"unitsChip", "supplierChip", "licenseChip", "pipesChip", "partPickerHidden", "partPickerShowAll"}) {
    const QWidget* widget = host.part(name);
    if (widget == nullptr) {
      CHECK(widget != nullptr, QLatin1String(name));
      continue;
    }
    const QRect at(widget->mapTo(host.filters, QPoint(0, 0)), widget->size());
    CHECK(widget->isVisibleTo(&host.window) && host.filters->rect().contains(at) &&
              at.width() >= widget->sizeHint().width(),
          QStringLiteral("%1 is cut").arg(QLatin1String(name)));
    CHECK(std::none_of(placed.cbegin(), placed.cend(), [&at](const QRect& other) { return other.intersects(at); }),
          QStringLiteral("%1 is over another").arg(QLatin1String(name)));
    placed << at;
  }
  const QRect size(host.size->mapTo(host.filters, QPoint(0, 0)), host.size->size());
  CHECK(host.filters->rect().contains(size) && size.right() >= host.filters->width() - 2, QStringLiteral("the tiles' size"));
  // The panel's own rows.
  QFrame* panel = host.filters->panel();
  panel->layout()->activate();
  panel->adjustSize();
  for (const QWidget* field : std::initializer_list<const QWidget*>{host.units, host.supplier, host.license, host.pipes,
                                                                    host.subscriber}) {
    CHECK(panel->rect().contains(field->geometry()) && field->width() >= field->minimumSizeHint().width(),
          QStringLiteral("%1 is cut in the panel").arg(field->objectName()));
  }
}

// mitcad#6093: Pro and Enterprise in the tile's upper left corner.
void levelBadgeTests() {
  const QPalette kept = QApplication::palette();
  for (const int pixels : {11, 13, 16, 22, 30}) {
    QFont font = QApplication::font();
    font.setPixelSize(pixels);
    const QFontMetrics metrics(font);
    for (int size = 48; size <= 192; size += 8) {
      const QRect tile(QPoint(20, 10), mitcad::tileBox(size, metrics));
      const QRect star = mitcad::tileStarRect(tile, size);
      for (const QString& word : {QStringLiteral("Pro"), QStringLiteral("Enterprise")}) {
        const QRect badge = mitcad::tileLevelRect(tile, size, word, font);
        const QString what = QStringLiteral("%1 at %2 px tiles, %3 px text").arg(word).arg(size).arg(pixels);
        CHECK(badge.right() < star.left(), what + QStringLiteral(": on the star"));
        CHECK(tile.contains(badge), what + QStringLiteral(": not whole in the tile"));
        CHECK(badge.bottom() <= mitcad::tileImageRect(tile, size).bottom(), what + QStringLiteral(": under the picture"));
      }
    }
  }
  for (const bool dark : {false, true}) {
    const QPalette palette = mitcad::themePalette(dark);
    QApplication::setPalette(palette);
    const QString name = dark ? QStringLiteral("dark") : QStringLiteral("light");
    const QFont font = QApplication::font();
    QImage picture(256, 192, QImage::Format_ARGB32);
    picture.fill(QColor(200, 30, 200));
    const QImage marked = mitcad::pictureWithLevel(picture, 180, QStringLiteral("Pro"), font, palette, 2.0);
    CHECK(marked.size() == QSize(360, 270), name + QStringLiteral(": the picture's size"));
    CHECK(distance(marked.pixelColor(340, 250), QColor(200, 30, 200)) <= 2, name + QStringLiteral(": the picture is not under it"));
    // Beside the word, inside the outline: the badge's own fill.
    const QSize badge = mitcad::levelBadgeSize(QStringLiteral("Pro"), font);
    const QColor fill = marked.pixelColor(5, badge.height());
    CHECK(distance(fill, QColor(200, 30, 200)) > 40, name + QStringLiteral(": no badge in the corner"));
    CHECK(mitcad::contrastRatio(mitcad::tileNameColour(palette), fill) >= 4.5, name + QStringLiteral(": the word"));
    // Without a picture yet: the badge alone.
    CHECK(mitcad::pictureWithLevel(QImage(), 180, QStringLiteral("Pro"), font, palette, 1.0).size() == badge,
          name + QStringLiteral(": the badge alone"));
  }
  QApplication::setPalette(kept);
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
// tile whose picture is still being read (the plain faint square). A
// component of a library not fetched yet has no picture either and shows the
// same icon; the picker has no tiles of whole libraries (mitcad#5879).
void placeholderTests() {
  const QPalette kept = QApplication::palette();
  for (const bool dark : {false, true}) {
    const QPalette palette = mitcad::themePalette(dark);
    QApplication::setPalette(palette);
    const QString theme = dark ? QStringLiteral("dark") : QStringLiteral("light");
    const int size = mitcad::kDefaultTileSize;
    const QRect area(0, 0, size, size);
    const QColor background = palette.color(QPalette::Base);
    QImage none(area.size(), QImage::Format_ARGB32_Premultiplied);
    none.fill(background);
    QPainter painter(&none);
    mitcad::paintNoPicture(&painter, area);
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

// mitcad#5851: a stored picture laid over the library's light tile colour
// (a dark grey design with a smoothed edge, an opening enclosed by it and a
// one-pixel highlight of the background's colour) drawn on the dark theme's
// tile shows no light square: its background and the opening are
// see-through, the design keeps its colour, the smoothed edge is unmixed
// (about half covered, the design's colour) and no pixel of the tile is
// lighter than the design or the tile, the highlight aside, which stays.
// A white background goes the same way; a picture see-through already, one
// on a dark background and one whose border is a strong colour are drawn as
// they are.
void storedPictureTests() {
  const QColor key(246, 247, 249);
  const QColor design(96, 100, 108);
  const auto picture = [&](const QColor& background) {
    QImage stored(64, 64, QImage::Format_RGB32);
    stored.fill(background);
    for (int y = 16; y < 48; ++y) {
      for (int x = 16; x < 48; ++x) {
        stored.setPixelColor(x, y, design);
      }
      // The smoothed edge on the left: half design, half background.
      stored.setPixelColor(15, y, QColor((design.red() + background.red() + 1) / 2,
                                         (design.green() + background.green() + 1) / 2,
                                         (design.blue() + background.blue() + 1) / 2));
    }
    // An opening of 8 x 8 pixels, the background seen through the design.
    for (int y = 28; y < 36; ++y) {
      for (int x = 28; x < 36; ++x) {
        stored.setPixelColor(x, y, background);
      }
    }
    stored.setPixelColor(20, 20, background); // a highlight
    return stored;
  };
  for (const QColor& background : {key, QColor(255, 255, 255)}) {
    const QString name = QStringLiteral("on %1").arg(background.name());
    const QImage shown = mitcad::pictureOnTile(picture(background));
    CHECK(shown.hasAlphaChannel(), name + QStringLiteral(": nothing made see-through"));
    CHECK(shown.pixelColor(0, 0).alpha() == 0, name + QStringLiteral(": the corner is not see-through"));
    CHECK(shown.pixelColor(31, 31).alpha() == 0, name + QStringLiteral(": the opening is not see-through"));
    CHECK(shown.pixelColor(20, 20).alpha() == 255, name + QStringLiteral(": the highlight is see-through"));
    const QColor inside = shown.pixelColor(30, 40);
    CHECK(inside.alpha() == 255 && distance(inside, design) <= 1,
          name + QStringLiteral(": the design's colour %1 (alpha %2)").arg(inside.name()).arg(inside.alpha()));
    const QColor edge = shown.pixelColor(15, 40);
    CHECK(edge.alpha() >= 100 && edge.alpha() <= 155,
          name + QStringLiteral(": the edge's coverage %1 of 255").arg(edge.alpha()));
    CHECK(distance(QColor(edge.red(), edge.green(), edge.blue()), design) <= 16,
          name + QStringLiteral(": the edge's colour %1").arg(edge.name()));
    // Drawn on the dark theme's tile.
    const QColor tile = mitcad::themePalette(true).color(QPalette::Base);
    QImage drawn(shown.size(), QImage::Format_ARGB32_Premultiplied);
    drawn.fill(tile);
    QPainter painter(&drawn);
    painter.drawImage(0, 0, shown);
    painter.end();
    CHECK(distance(drawn.pixelColor(2, 2), tile) <= 1,
          name + QStringLiteral(": the corner on the dark tile is %1").arg(drawn.pixelColor(2, 2).name()));
    const int brightest = std::max({design.red(), design.green(), design.blue(), tile.red(), tile.green(), tile.blue()});
    int light = 0;
    for (int y = 0; y < drawn.height(); ++y) {
      for (int x = 0; x < drawn.width(); ++x) {
        const QColor c = drawn.pixelColor(x, y);
        if ((x != 20 || y != 20) && std::max({c.red(), c.green(), c.blue()}) > brightest + 8) {
          ++light;
        }
      }
    }
    CHECK(light == 0, name + QStringLiteral(": %1 light pixels on the dark tile").arg(light));
  }
  // Drawn as they are.
  QImage clear = picture(key).convertToFormat(QImage::Format_ARGB32);
  clear.setPixelColor(0, 0, QColor(0, 0, 0, 0));
  CHECK(mitcad::pictureOnTile(clear) == clear, QStringLiteral("a see-through picture changed"));
  const QImage dark = picture(QColor(40, 40, 44));
  CHECK(mitcad::pictureOnTile(dark) == dark, QStringLiteral("a picture on a dark background changed"));
  const QImage strong = picture(QColor(230, 180, 90));
  CHECK(mitcad::pictureOnTile(strong) == strong, QStringLiteral("a picture on a strong colour changed"));
  CHECK(mitcad::pictureOnTile(QImage()).isNull(), QStringLiteral("no picture"));
}

} // namespace

int partGridLookTests() {
  storedPictureTests();
  tileTests();
  searchRowTests();
  filtersTests();
  levelBadgeTests();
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
