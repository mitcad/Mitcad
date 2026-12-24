// SPDX-License-Identifier: MIT
// The quiet texts on the see-through Floating cards can be read over every
// view background (mitcad#6416; docs/ui/window.md: text at least 4.5:1):
//   1. the quiet text's role (quietTextRole) in each layout, on the card's
//      material over every preset view background, and why it is not
//      TextSecondary there;
//   2. widgets the cards hold, as made: the message band's stub, a section
//      heading, a palette's folding heading, an empty parameter form and a
//      choice tile's second line, in either theme;
//   3. the sources of the cards' contents (most need the application's
//      windows, which this test does not have): every quiet color they name
//      has at least 4.5:1 on the see-through card;
//   4. the check of the sources finds a quiet color that has less.
#include "UnitTests.hpp"
#include "forms/ParameterForm.hpp"
#include "framework/ChoiceTileButton.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/MessageBand.hpp"
#include "framework/Theme.hpp"
#include "sketch/PaletteSections.hpp"

#include <cstdio>
#include <vector>

#include <QApplication>
#include <QColor>
#include <QFile>
#include <QIODevice>
#include <QImage>
#include <QJsonObject>
#include <QLabel>
#include <QPalette>
#include <QRegularExpression>
#include <QRegularExpressionMatch>
#include <QRegularExpressionMatchIterator>
#include <QString>
#include <QStringList>
#include <QToolButton>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const QString& what, int line) {
  if (!condition) {
    std::fprintf(stderr, "card_quiet_text.cpp:%d: check failed: %s\n", line, qPrintable(what));
    ++failures;
  }
}

using namespace mitcad;

constexpr double kTextContrast = 4.5;

QString themeName(bool dark) { return dark ? QStringLiteral("dark theme") : QStringLiteral("light theme"); }

// A translucent color over an opaque one, as the screen shows it.
QColor over(const QColor& top, const QColor& below) {
  const float a = top.alphaF();
  return QColor::fromRgbF(a * top.redF() + (1.0f - a) * below.redF(), a * top.greenF() + (1.0f - a) * below.greenF(),
                          a * top.blueF() + (1.0f - a) * below.blueF());
}

// The card's material over every preset view background (the presets' tops
// and bottoms, white) and over black (Custom).
std::vector<QColor> cards(bool dark) {
  const QColor material = cardFillColor(themePalette(dark));
  std::vector<QColor> all;
  for (const QColor& view : {QColor(0xff, 0xff, 0xff), QColor(0xfc, 0xfc, 0xff), QColor(0xf7, 0xf8, 0xfa),
                             QColor(0xdf, 0xe3, 0xea), QColor(0xde, 0xe3, 0xeb), QColor(0x3b, 0x42, 0x4d),
                             QColor(0x1c, 0x20, 0x27), QColor(0x00, 0x00, 0x00)}) {
    all.push_back(over(material, view));
  }
  return all;
}

// The least contrast of `ink` on the see-through card.
double leastOnCard(const QColor& ink, bool dark) {
  double least = 21.0;
  for (const QColor& card : cards(dark)) {
    least = qMin(least, contrastRatio(ink, card));
  }
  return least;
}

QString said(const QString& what, const QColor& ink, bool dark) {
  return QStringLiteral("%1 (%2, %3) has %4:1 on the see-through card")
      .arg(what, ink.name(), themeName(dark))
      .arg(leastOnCard(ink, dark), 0, 'f', 2);
}

// Item 1. The layout is Floating when it starts and when it ends.
void roleTests() {
  for (const bool dark : {false, true}) {
    const QColor quiet = themeColor(quietTextRole(), dark);
    check(leastOnCard(quiet, dark) >= kTextContrast, said(QStringLiteral("the quiet text"), quiet, dark), __LINE__);
  }
  // Under 4.5:1 on the dark theme's card, about 4.3:1 over a white view.
  check(leastOnCard(themeColor(ColorRole::TextSecondary, true), true) < kTextContrast,
        QStringLiteral("the secondary text is too faint on the dark theme's see-through card"), __LINE__);

  setChromeStyle(ChromeStyle::Docked);
  check(quietTextRole() == ColorRole::TextSecondary,
        QStringLiteral("the quiet text on the Docked layout's solid panels is the secondary text"), __LINE__);
  for (const bool dark : {false, true}) {
    for (const ColorRole surface : {ColorRole::Window, ColorRole::Surface, ColorRole::Raised}) {
      check(contrastRatio(themeColor(quietTextRole(), dark), themeColor(surface, dark)) >= kTextContrast,
            QStringLiteral("the Docked quiet text on %1, %2").arg(colorRoleName(surface), themeName(dark)), __LINE__);
    }
  }
  setChromeStyle(ChromeStyle::Floating);
}

// The text color of `widget`'s style sheet.
QColor inkOf(const QWidget* widget) {
  static const QRegularExpression color(QStringLiteral("(?:^|[\\s;{])color:\\s*(#[0-9a-fA-F]{6})"));
  const QRegularExpressionMatch match = widget != nullptr ? color.match(widget->styleSheet()) : QRegularExpressionMatch();
  return match.hasMatch() ? QColor(match.captured(1)) : QColor();
}

// Item 2.
void widgetTests(bool dark) {
  QApplication::setPalette(themePalette(dark));
  MessageCenter center;
  MessageBand band(center);
  center.post(QStringLiteral("The export left out a hidden body."), NoticeLevel::Warning);
  center.close();
  check(band.isStub(), QStringLiteral("a closed warning leaves its stub"), __LINE__);

  QToolButton heading;
  setSectionHeadingStyle(&heading);

  QWidget section;
  auto* body = new QWidget(&section);
  QToolButton* folding =
      sketch::makeFoldingHeading(QStringLiteral("Settings"), QStringLiteral("cardQuietTextTest"), body);
  folding->setParent(&section);

  const ParameterForm form([](const QJsonObject&) {});

  ChoiceTileButton tile([] {});
  tile.setTile(QImage(), QStringLiteral("Steel"), QStringLiteral("7.85 kg/dm3"));

  const struct {
    QString what;
    const QWidget* widget;
  } texts[] = {{QStringLiteral("the message stub"), band.findChild<QToolButton*>(QStringLiteral("messageStub"))},
               {QStringLiteral("a section heading"), &heading},
               {QStringLiteral("a palette's folding heading"), folding},
               {QStringLiteral("the empty parameter form"),
                form.findChild<QLabel*>(QStringLiteral("parameterFormEmpty"))},
               {QStringLiteral("a choice tile's second line"), tile.detailLabel()}};
  for (const auto& [what, widget] : texts) {
    const QColor ink = inkOf(widget);
    check(ink.isValid(), QStringLiteral("%1 has a color, %2").arg(what, themeName(dark)), __LINE__);
    if (ink.isValid()) {
      check(ink.rgb() == themeColor(quietTextRole(), dark).rgb(),
            QStringLiteral("%1 is in the quiet text's color, not %2, %3").arg(what, ink.name(), themeName(dark)),
            __LINE__);
      check(leastOnCard(ink, dark) >= kTextContrast, said(what, ink, dark), __LINE__);
    }
  }
}

// A line for each quiet color `source` names that has under 4.5:1 on the
// see-through card. `named`, where given, counts the quiet colors found.
QStringList faintTexts(const QString& source, int* named = nullptr) {
  static const QRegularExpression comment(QStringLiteral("//[^\\n]*"));
  static const QRegularExpression quiet(
      QStringLiteral("\\b(quietTextRole)\\(\\)|\\bColorRole::(TextSecondary|TextHidden|TextHiddenDocked|TitleText)\\b"
                     "|\\bQPalette::(PlaceholderText)\\b"));
  QString code = source;
  code.remove(comment);
  QStringList faint;
  for (QRegularExpressionMatchIterator it = quiet.globalMatch(code); it.hasNext();) {
    const QRegularExpressionMatch match = it.next();
    if (named != nullptr) {
      ++*named;
    }
    for (const bool dark : {false, true}) {
      QColor ink;
      if (!match.captured(1).isEmpty()) {
        ink = themeColor(quietTextRole(), dark);
      } else if (!match.captured(3).isEmpty()) {
        ink = themePalette(dark).color(QPalette::Active, QPalette::PlaceholderText);
      } else {
        for (const ColorRole role : allColorRoles()) {
          if (colorRoleName(role) == match.captured(2)) {
            ink = themeColor(role, dark);
          }
        }
      }
      if (!ink.isValid() || leastOnCard(ink, dark) < kTextContrast) {
        faint << said(match.captured(0), ink, dark);
      }
    }
  }
  return faint;
}

// Item 3: the files whose texts a Floating card can hold.
void sourceTests() {
  for (const char* path :
       {"framework/CommandPanel.cpp", "cloud/CloudLinkPanel.cpp", "browser/FavoriteParametersCard.cpp",
        "tutorials/MainWindowTutorials.cpp", "framework/MessageBand.cpp", "render/RenderWorkspace.cpp",
        "render/RenderEnvironmentPanel.cpp", "forms/ParameterForm.cpp", "commands/BuildCommands.cpp",
        "projects/ProjectsPanel.cpp", "sketch/PaletteSections.cpp", "sketch/SketchPalette.cpp",
        "sketch/Sketch3dPalette.cpp"}) {
    const QString name = QString::fromLatin1(path);
    QFile file(QString::fromUtf8(MITCAD_CARD_TEXT_SOURCES) + QLatin1Char('/') + name);
    const bool opened = file.open(QIODevice::ReadOnly | QIODevice::Text);
    check(opened, QStringLiteral("%1 is read").arg(name), __LINE__);
    if (!opened) {
      continue;
    }
    QString source = QString::fromUtf8(file.readAll());
    if (name == QLatin1String("framework/MessageBand.cpp")) {
      // The message history is a solid popup, no card: quiet_label_contrast
      // measures its text (mitcad#6415).
      const QLatin1String solid("setRoleStyleSheet(none, ColorRole::TextSecondary);");
      check(source.contains(solid), QStringLiteral("%1 still has %2").arg(name, solid), __LINE__);
      source.remove(solid);
    }
    int named = 0;
    const QStringList faint = faintTexts(source, &named);
    check(named > 0, QStringLiteral("%1 names a quiet text's color").arg(name), __LINE__);
    for (const QString& line : faint) {
      check(false, QStringLiteral("%1: %2").arg(name, line), __LINE__);
    }
  }
}

// Item 4.
void sampleTests() {
  check(faintTexts(QStringLiteral("setRoleStyleSheet(hint, quietTextRole());")).isEmpty(),
        QStringLiteral("the quiet text's role is right"), __LINE__);
  check(!faintTexts(QStringLiteral("setRoleStyleSheet(hint, ColorRole::TextSecondary);")).isEmpty(),
        QStringLiteral("the secondary text on a card is found"), __LINE__);
  check(!faintTexts(QStringLiteral("painter.setPen(palette().color(QPalette::PlaceholderText));")).isEmpty(),
        QStringLiteral("the placeholder's color on a card is found"), __LINE__);
  check(faintTexts(QStringLiteral("// not ColorRole::TextSecondary\n")).isEmpty(),
        QStringLiteral("a comment is no text of the card"), __LINE__);
}

} // namespace

int cardQuietTextTests() {
  failures = 0;
  const ChromeStyle style = chromeStyle();
  const QPalette palette = QApplication::palette();
  setChromeStyle(ChromeStyle::Floating);
  roleTests();
  widgetTests(false);
  widgetTests(true);
  sourceTests();
  sampleTests();
  QApplication::setPalette(palette);
  setChromeStyle(style);
  return failures;
}
MITCAD_UNIT_TEST(cardQuietTextTests);
