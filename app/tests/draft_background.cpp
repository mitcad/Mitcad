// SPDX-License-Identifier: MIT
// The backgrounds of 2D drafting (mitcad#5227): the ink of index color 7 and
// of the entities without a color, and the marks' colors, chosen from a
// light and a dark background color (not from the theme); the Model tab's
// and the workspace's backgrounds following the theme by default and the
// paper white; the choice saved, read back and told to the open drawings
// once per change; its keys carried by Export Settings with the other
// preferences; the Model tab's drawing area and the sheet taking a
// background, and the sheet's following a change of the theme (mitcad#6869).
// The repaint without a new tile request is in drafting_tiles.
// Plain Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "drawings/DraftBackground.hpp"
#include "drawings/DraftingCanvas.hpp"
#include "drawings/DrawingSheetView.hpp"
#include "framework/SettingsTransfer.hpp"
#include "framework/Theme.hpp"

#include <QCoreApplication>
#include <QImage>
#include <QObject>
#include <QPalette>
#include <QPixmap>
#include <QSettings>
#include <QTemporaryDir>

#include <cstdio>
#include <optional>

namespace {

using mitcad::ColorRole;
using mitcad::themeColor;
using mitcad::drawings::draftBackgroundIsDark;
using mitcad::drawings::DraftBackgrounds;
using mitcad::drawings::DraftBackgroundsNotifier;
using mitcad::drawings::draftInk;
using mitcad::drawings::draftMarkColors;
using mitcad::drawings::DraftMarkColors;

// A palette whose window is `window`, as a light or a dark theme's.
QPalette paletteOf(const QColor& window) {
  QPalette palette;
  palette.setColor(QPalette::Window, window);
  return palette;
}

} // namespace

int draftBackgroundTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "draft_background: %s\n", message);
      ++failures;
    }
  };

  // The ink from the color drawn: black on a light one, white on a dark one.
  {
    const QColor light(Qt::white);
    const QColor lightGrey(0xd0, 0xd0, 0xd0);
    const QColor dark(0x20, 0x20, 0x20);
    const QColor darkBlue(0x10, 0x20, 0x50);
    check(!draftBackgroundIsDark(light) && !draftBackgroundIsDark(lightGrey), "white and a light grey are light");
    check(draftBackgroundIsDark(dark) && draftBackgroundIsDark(darkBlue), "a dark grey and a dark blue are dark");
    check(draftInk(light) == QColor(Qt::black) && draftInk(lightGrey) == QColor(Qt::black),
          "black ink on a light background");
    check(draftInk(dark) == QColor(Qt::white) && draftInk(darkBlue) == QColor(Qt::white),
          "white ink on a dark background");
  }

  // The marks: the light or the dark variant of their roles by the color
  // drawn, whatever the theme.
  {
    const DraftMarkColors onLight = draftMarkColors(QColor(Qt::white));
    const DraftMarkColors onDark = draftMarkColors(QColor(0x20, 0x20, 0x20));
    check(onLight.select == themeColor(ColorRole::Select, false) &&
              onLight.hover == themeColor(ColorRole::Hover, false) &&
              onLight.snap == themeColor(ColorRole::Handle, false) &&
              onLight.text == themeColor(ColorRole::Text, false),
          "the light variants on a light background");
    check(onDark.select == themeColor(ColorRole::Select, true) && onDark.hover == themeColor(ColorRole::Hover, true) &&
              onDark.snap == themeColor(ColorRole::Handle, true) && onDark.text == themeColor(ColorRole::Text, true),
          "the dark variants on a dark background");
    check(onDark.text != onLight.text, "the grid's and the UCS icon's color differ on light and dark backgrounds");
    check(mitcad::drawings::DraftingCanvas::constraintLook(true).fixed !=
              mitcad::drawings::DraftingCanvas::constraintLook(false).fixed,
          "the constraints' marks take the dark look on a dark background");
  }

  // The defaults: the theme's backgrounds, white paper.
  {
    const QPalette light = paletteOf(QColor(0xf0, 0xf0, 0xf0));
    const QPalette dark = paletteOf(QColor(0x20, 0x20, 0x20));
    const DraftBackgrounds none;
    using mitcad::drawings::DrawingSheetView;
    check(mitcad::drawings::draftModelBackground(none, light) == DrawingSheetView::backgroundColor(light) &&
              mitcad::drawings::draftModelBackground(none, dark) == DrawingSheetView::backgroundColor(dark),
          "the model space background follows the theme by default");
    check(mitcad::drawings::draftWorkspaceBackground(none, dark) == DrawingSheetView::backgroundColor(dark),
          "the workspace round a sheet follows the theme by default");
    check(mitcad::drawings::draftPaperColor(none) == QColor(Qt::white), "the paper is white by default");
    DraftBackgrounds chosen;
    chosen.model = QColor(0x20, 0x20, 0x20);
    chosen.paper = QColor(0xff, 0xf0, 0xc0);
    chosen.workspace = QColor(0x40, 0x40, 0x40);
    check(mitcad::drawings::draftModelBackground(chosen, light) == QColor(0x20, 0x20, 0x20) &&
              mitcad::drawings::draftPaperColor(chosen) == QColor(0xff, 0xf0, 0xc0) &&
              mitcad::drawings::draftWorkspaceBackground(chosen, light) == QColor(0x40, 0x40, 0x40),
          "a chosen color is drawn whatever the theme");
    check(none.describe() == QStringLiteral("model theme, paper white, workspace theme") &&
              chosen.describe() == QStringLiteral("model #202020, paper #fff0c0, workspace #404040"),
          "the choice described for the log");
  }

  // Saved, read back and told to the open drawings once per change.
  {
    QTemporaryDir directory;
    check(directory.isValid(), "a folder for the settings");
    const QString organization = QCoreApplication::organizationName();
    const QString application = QCoreApplication::applicationName();
    const QSettings::Format format = QSettings::defaultFormat();
    QCoreApplication::setOrganizationName(QStringLiteral("MitcadDraftBackgroundTest"));
    QCoreApplication::setApplicationName(QStringLiteral("MitcadDraftBackgroundTest"));
    QSettings::setDefaultFormat(QSettings::IniFormat);
    QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
    {
      QSettings settings;
      settings.clear();
      settings.sync();
    }
    int told = 0;
    const QMetaObject::Connection connection = QObject::connect(
        &DraftBackgroundsNotifier::instance(), &DraftBackgroundsNotifier::changed, [&told] { ++told; });
    check(mitcad::drawings::savedDraftBackgrounds() == DraftBackgrounds(), "nothing chosen at first");
    DraftBackgrounds chosen;
    chosen.model = QColor(0x20, 0x20, 0x20);
    chosen.paper = QColor(0xff, 0xf0, 0xc0);
    check(mitcad::drawings::saveDraftBackgrounds(chosen) && told == 1, "a changed choice is saved and told");
    check(mitcad::drawings::savedDraftBackgrounds() == chosen, "the choice read back");
    {
      QSettings settings;
      check(settings.value(QStringLiteral("drafting/background/model")).toString() == QStringLiteral("#202020") &&
                !settings.contains(QStringLiteral("drafting/background/workspace")),
            "a color kept as #rrggbb, a default as no key");
    }
    check(!mitcad::drawings::saveDraftBackgrounds(chosen) && told == 1, "the same choice again changes nothing");
    check(mitcad::drawings::saveDraftBackgrounds(DraftBackgrounds()) && told == 2 &&
              mitcad::drawings::savedDraftBackgrounds() == DraftBackgrounds(),
          "Follow the theme and white paper again");
    {
      QSettings settings;
      settings.setValue(QStringLiteral("drafting/background/paper"), QStringLiteral("no color"));
      check(!DraftBackgrounds::load(settings).paper, "a saved value that is no color is the default");
    }
    QObject::disconnect(connection);
    {
      QSettings settings;
      settings.clear();
      settings.sync();
    }
    QCoreApplication::setOrganizationName(organization);
    QCoreApplication::setApplicationName(application);
    QSettings::setDefaultFormat(format);
  }

  // Carried by Export Settings and Import Settings with the preferences.
  for (const char* key : {"drafting/background/model", "drafting/background/paper", "drafting/background/workspace"}) {
    check(mitcad::settingsGroupOf(QString::fromLatin1(key)) == QStringLiteral("preferences"),
          "a drafting background is one of the preferences carried");
  }

  // The Model tab's drawing area and the sheet take a background.
  {
    mitcad::drawings::DraftingCanvas canvas;
    canvas.setPalette(paletteOf(QColor(0xf0, 0xf0, 0xf0)));
    check(!canvas.darkBackground() &&
              canvas.backgroundShown() == mitcad::drawings::DrawingSheetView::backgroundColor(canvas.palette()),
          "the drawing area follows the light theme by default");
    canvas.setBackground(QColor(0x20, 0x20, 0x20));
    check(canvas.darkBackground() && canvas.backgroundShown() == QColor(0x20, 0x20, 0x20),
          "a dark background chosen on the light theme is drawn dark");
    canvas.setBackground(std::nullopt);
    check(!canvas.darkBackground(), "back to the theme's");
    mitcad::drawings::DrawingSheetView sheet;
    check(sheet.paperColor() == QColor(Qt::white), "the sheet's paper is white by default");
    sheet.setDraftBackgrounds(QColor(0x30, 0x30, 0x30), QColor(0x50, 0x60, 0x70));
    check(sheet.paperColor() == QColor(0x30, 0x30, 0x30) && sheet.surroundingsColor() == QColor(0x50, 0x60, 0x70),
          "the sheet takes a paper and its surroundings");
    sheet.setDraftBackgrounds(QColor(Qt::white), std::nullopt);
    check(sheet.surroundingsColor() == mitcad::drawings::DrawingSheetView::backgroundColor(sheet.palette()),
          "its surroundings follow the theme again");
  }

  // The sheet's kept picture after a change of the theme (mitcad#6869): the
  // color round the paper follows it at once, one chosen stays.
  {
    using mitcad::drawings::DrawingSheetView;
    const QPalette light = paletteOf(QColor(0xf0, 0xf0, 0xf0));
    const QPalette dark = paletteOf(QColor(0x20, 0x20, 0x20));
    DrawingSheetView sheet;
    sheet.resize(600, 400);
    sheet.setPalette(light);
    sheet.fit();
    const auto corner = [&sheet] { return sheet.grab().toImage().pixelColor(1, 1); };
    check(corner() == DrawingSheetView::backgroundColor(light), "light round the paper in the light theme");
    sheet.setPalette(dark);
    check(corner() == DrawingSheetView::backgroundColor(dark), "dark round it once the theme is dark");
    sheet.setPalette(light);
    check(corner() == DrawingSheetView::backgroundColor(light), "light again with the light theme");
    const QColor chosen(0x50, 0x60, 0x70);
    sheet.setDraftBackgrounds(QColor(Qt::white), chosen);
    check(corner() == chosen, "a chosen color round the paper");
    sheet.setPalette(dark);
    check(corner() == chosen, "a chosen color stays when the theme changes");
  }
  return failures;
}
MITCAD_UNIT_TEST(draftBackgroundTests);
