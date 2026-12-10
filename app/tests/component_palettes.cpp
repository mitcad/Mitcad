// SPDX-License-Identifier: MIT
// The component color palettes and a color per component (mitcad#3134,
// GitHub mitcad/Mitcad#1072 and #263; app/COMMANDS.md "Component color
// palettes"):
// - Default is the role table's Component0 to Component7 on both surfaces,
//   so that with it and no color chosen nothing changes;
// - each pre-made palette's eight colors, for light and for dark surfaces:
//   at least 3:1 against that theme's surfaces, off the status hues (the
//   error's red, the warning's yellow, the success's green) and olive, one
//   hue per slot on both, and told apart under the deficiency it is made for
//   (simulated as Machado, Oliveira and Fernandes 2009 do, at full severity;
//   Monochrome by lightness alone) and in normal vision;
// - Custom's colors on both surfaces, a missing one Default's;
// - the preference saved, read back as the next start reads it, the windows
//   told once per change of what the components show;
// - a component's chosen color (the `components` query's `color`) taken
//   before its automatic one, a variant's from its family;
// - the active component's tint keeps the names at 4.5:1 with every
//   palette's colors, at 25% with Default's;
// - None (mitcad#4122, GitHub mitcad/Mitcad#1387): "none" round-trips, no
//   colors in the chrome (componentColorsShown), Default's where a color is
//   still drawn, saved and told as the others; Default stays the default.
#include "UnitTests.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <vector>

#include <QColor>
#include <QCoreApplication>
#include <QObject>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>

#include "browser/BrowserRows.hpp"
#include "browser/ComponentColors.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "framework/Theme.hpp"
#include "view/ComponentColorsPreference.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& what = QString()) {
  if (!condition) {
    std::fprintf(stderr, "component_palettes.cpp:%d: check failed: %s %s\n", line, expression, qPrintable(what));
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)
#define CHECK_AT(expr, what) check((expr), #expr, __LINE__, what)

using namespace mitcad;

const ComponentPalette kPremade[] = {ComponentPalette::Deuteranopia, ComponentPalette::Protanopia,
                                     ComponentPalette::Tritanopia, ComponentPalette::Monochrome};

// The chrome's surfaces of a theme, as color_roles.cpp checks indicators on.
std::vector<QColor> surfaces(bool dark) {
  std::vector<QColor> all = {themeColor(ColorRole::Window, dark), themeColor(ColorRole::Surface, dark),
                             themeColor(ColorRole::Raised, dark)};
  if (!dark) {
    all.push_back(QColor(Qt::white));
  }
  return all;
}

double hueDistance(const QColor& a, const QColor& b) {
  const double d = std::abs(a.hsvHueF() - b.hsvHueF()) * 360.0;
  return std::min(d, 360.0 - d);
}

double linear(double c) { return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4); }

enum class Vision { Normal, Deutan, Protan, Tritan, Lightness };

// The color as seen with `vision`, in linear RGB.
std::array<double, 3> seen(const QColor& color, Vision vision) {
  const std::array<double, 3> c = {linear(color.redF()), linear(color.greenF()), linear(color.blueF())};
  using Matrix = std::array<std::array<double, 3>, 3>;
  // Machado, Oliveira and Fernandes 2009, severity 1.
  static const Matrix protan = {{{0.152286, 1.052583, -0.204868},
                                 {0.114503, 0.786281, 0.099216},
                                 {-0.003882, -0.048116, 1.051998}}};
  static const Matrix deutan = {{{0.367322, 0.860646, -0.227968},
                                 {0.280085, 0.672501, 0.047413},
                                 {-0.011820, 0.042940, 0.968881}}};
  static const Matrix tritan = {{{1.255528, -0.076749, -0.178779},
                                 {-0.078411, 0.930809, 0.147602},
                                 {0.004733, 0.691367, 0.303900}}};
  const Matrix* m = nullptr;
  switch (vision) {
  case Vision::Normal:
    return c;
  case Vision::Lightness: {
    const double y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    return {y, y, y};
  }
  case Vision::Deutan:
    m = &deutan;
    break;
  case Vision::Protan:
    m = &protan;
    break;
  case Vision::Tritan:
    m = &tritan;
    break;
  }
  std::array<double, 3> out{};
  for (std::size_t i = 0; i < 3; ++i) {
    const double v = (*m)[i][0] * c[0] + (*m)[i][1] * c[1] + (*m)[i][2] * c[2];
    out[i] = std::clamp(v, 0.0, 1.0);
  }
  return out;
}

// CIELAB (D65) of linear RGB.
std::array<double, 3> lab(const std::array<double, 3>& c) {
  const double x = (0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2]) / 0.95047;
  const double y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
  const double z = (0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2]) / 1.08883;
  const auto f = [](double t) { return t > 216.0 / 24389.0 ? std::cbrt(t) : (24389.0 / 27.0 * t + 16.0) / 116.0; };
  return {116.0 * f(y) - 16.0, 500.0 * (f(x) - f(y)), 200.0 * (f(y) - f(z))};
}

// The smallest CIELAB difference of two of the palette's colors seen with
// `vision`.
double leastDifference(ComponentPalette palette, bool dark, Vision vision) {
  double least = 1e9;
  for (int a = 0; a < kComponentPaletteSize; ++a) {
    for (int b = a + 1; b < kComponentPaletteSize; ++b) {
      const auto la = lab(seen(componentPaletteColor(palette, a, dark), vision));
      const auto lb = lab(seen(componentPaletteColor(palette, b, dark), vision));
      least = std::min(least, std::hypot(la[0] - lb[0], la[1] - lb[1], la[2] - lb[2]));
    }
  }
  return least;
}

Vision visionOf(ComponentPalette palette) {
  switch (palette) {
  case ComponentPalette::Deuteranopia:
    return Vision::Deutan;
  case ComponentPalette::Protanopia:
    return Vision::Protan;
  case ComponentPalette::Tritanopia:
    return Vision::Tritan;
  case ComponentPalette::Monochrome:
    return Vision::Lightness;
  case ComponentPalette::Default:
  case ComponentPalette::Custom:
  case ComponentPalette::None:
    break;
  }
  return Vision::Normal;
}

void defaultTests() {
  setComponentPalette(ComponentPalette::Default, {});
  const ColorRole roles[] = {ColorRole::Component0, ColorRole::Component1, ColorRole::Component2,
                             ColorRole::Component3, ColorRole::Component4, ColorRole::Component5,
                             ColorRole::Component6, ColorRole::Component7};
  for (int i = 0; i < kComponentPaletteSize; ++i) {
    for (const bool dark : {false, true}) {
      CHECK(componentPaletteColor(ComponentPalette::Default, i, dark) == themeColor(roles[i], false));
      CHECK(componentPaletteColor(i, dark) == themeColor(roles[i], false));
      CHECK(componentColor(i, dark) == themeColor(roles[i], false));
    }
  }
  // Cycling as before.
  CHECK(componentPaletteColor(9) == themeColor(ColorRole::Component1, false));
  CHECK(componentPaletteColor(-1) == themeColor(ColorRole::Component7, false));
  // The ids round trip; an unknown one is Default.
  CHECK(allComponentPalettes().size() == 7);
  for (const ComponentPalette palette : allComponentPalettes()) {
    CHECK(componentPaletteFromId(componentPaletteId(palette)) == palette);
  }
  CHECK(componentPaletteFromId(QStringLiteral("rainbow")) == ComponentPalette::Default);
  CHECK(componentPaletteId(ComponentPalette::Deuteranopia) == QStringLiteral("deuteranopia"));
}

void premadeTests() {
  const QColor red = themeColor(ColorRole::ErrorBadge, false);
  const QColor yellow = themeColor(ColorRole::WarningBadge, false);
  const QColor green = themeColor(ColorRole::SuccessBadge, false);
  for (const ComponentPalette palette : kPremade) {
    const QString name = componentPaletteId(palette);
    for (const bool dark : {false, true}) {
      const QString tone = name + (dark ? QStringLiteral(" dark") : QStringLiteral(" light"));
      std::vector<QRgb> seenBefore;
      for (int i = 0; i < kComponentPaletteSize; ++i) {
        const QColor color = componentPaletteColor(palette, i, dark);
        const QString what = tone + QStringLiteral(" ") + color.name();
        CHECK_AT(color.isValid() && color.alpha() == 255, what);
        // Eight different colors.
        CHECK_AT(std::find(seenBefore.begin(), seenBefore.end(), color.rgb()) == seenBefore.end(), what);
        seenBefore.push_back(color.rgb());
        // At least 3:1 against the theme's surfaces (ui-conventions §4.5).
        for (const QColor& surface : surfaces(dark)) {
          CHECK_AT(contrastRatio(color, surface) >= 3.0, what);
        }
        // Off the status hues and olive (§4.1, mitcad#852 C4), or grey
        // enough not to read as them.
        if (color.hsvSaturationF() >= 0.35) {
          CHECK_AT(hueDistance(color, red) >= 12.0, what);
          CHECK_AT(hueDistance(color, yellow) >= 12.0, what);
          CHECK_AT(hueDistance(color, green) >= 12.0, what);
          const double hue = color.hsvHueF() * 360.0;
          CHECK_AT(hue < 40.0 || hue > 85.0, what);
        }
        // One hue per slot in both themes: a component keeps its color.
        const QColor other = componentPaletteColor(palette, i, !dark);
        if (color.hsvSaturationF() >= 0.2 && other.hsvSaturationF() >= 0.2) {
          CHECK_AT(hueDistance(color, other) <= 15.0, what);
        }
      }
      // Told apart under the deficiency the palette is made for, and in
      // normal vision.
      const Vision vision = visionOf(palette);
      const double least = leastDifference(palette, dark, vision);
      CHECK_AT(least >= (vision == Vision::Lightness ? 5.0 : 15.0), tone + QString::number(least));
      CHECK_AT(leastDifference(palette, dark, Vision::Normal) >= 12.0, tone);
    }
  }
}

void customTests() {
  std::vector<QColor> mine = ComponentColorsChoice::defaultCustomComponentColors();
  mine[0] = QColor(QStringLiteral("#123456"));
  mine[3] = QColor(0x80, 0x40, 0x20, 0x40); // made opaque
  setComponentPalette(ComponentPalette::Custom, mine);
  CHECK(componentPalette() == ComponentPalette::Custom);
  for (const bool dark : {false, true}) {
    CHECK(componentPaletteColor(0, dark) == QColor(QStringLiteral("#123456")));
    CHECK(componentPaletteColor(3, dark) == QColor(0x80, 0x40, 0x20));
    CHECK(componentPaletteColor(1, dark) == themeColor(ColorRole::Component1, false));
  }
  // Fewer than eight, or invalid ones: Default's for those.
  setComponentPalette(ComponentPalette::Custom, {QColor(QStringLiteral("#abcdef")), QColor()});
  CHECK(componentPaletteColor(0) == QColor(QStringLiteral("#abcdef")));
  CHECK(componentPaletteColor(1) == themeColor(ColorRole::Component1, false));
  CHECK(componentPaletteColor(7) == themeColor(ColorRole::Component7, false));
  CHECK(customComponentColors().size() == static_cast<std::size_t>(kComponentPaletteSize));
  setComponentPalette(ComponentPalette::Default, {});
}

const QString kPaletteKey = QStringLiteral("appearance/componentPalette");
const QString kCustomKey = QStringLiteral("appearance/componentCustomColors");

void preferenceTests() {
  // The settings as they were, put back at the end.
  const QVariant paletteBefore = QSettings().value(kPaletteKey);
  const QVariant customBefore = QSettings().value(kCustomKey);
  QSettings().remove(kPaletteKey);
  QSettings().remove(kCustomKey);
  setComponentPalette(ComponentPalette::Default, {});
  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&ComponentColorsNotifier::instance(), &ComponentColorsNotifier::changed, [&told] { ++told; });

  // Nothing saved: Default with Default's colors for Custom.
  CHECK(savedComponentColors() == ComponentColorsChoice());
  CHECK(savedComponentColors().describe() == QStringLiteral("default"));

  // A pre-made palette: saved, in effect, the windows told once.
  ComponentColorsChoice choice;
  choice.palette = ComponentPalette::Protanopia;
  CHECK(saveComponentColors(choice));
  CHECK(QSettings().value(kPaletteKey).toString() == QStringLiteral("protanopia"));
  CHECK(componentPalette() == ComponentPalette::Protanopia);
  CHECK(told == 1);
  CHECK(!saveComponentColors(choice)); // no change
  CHECK(told == 1);

  // Custom with a colour of the user's.
  choice.palette = ComponentPalette::Custom;
  choice.custom[2] = QColor(QStringLiteral("#204060"));
  CHECK(saveComponentColors(choice));
  CHECK(told == 2);
  CHECK(componentPaletteColor(2, true) == QColor(QStringLiteral("#204060")));
  CHECK(savedComponentColors() == choice);
  CHECK(savedComponentColors().describe().startsWith(QStringLiteral("custom #e0892a, #3aa35b, #204060")));

  // The next start: the saved choice in effect again, Custom's colours kept.
  setComponentPalette(ComponentPalette::Default, {});
  applySavedComponentColors();
  CHECK(componentPalette() == ComponentPalette::Custom);
  CHECK(componentPaletteColor(2) == QColor(QStringLiteral("#204060")));
  CHECK(told == 2); // the start tells no window

  // Default chosen again (Restore Defaults): Custom's colours stay saved for
  // the next time Custom is chosen.
  ComponentColorsChoice back = savedComponentColors();
  back.palette = ComponentPalette::Default;
  CHECK(saveComponentColors(back));
  CHECK(told == 3);
  CHECK(componentPaletteColor(2) == themeColor(ColorRole::Component2, false));
  CHECK(savedComponentColors().custom[2] == QColor(QStringLiteral("#204060")));
  // Custom's colours changed while Default is chosen: saved, the components
  // show nothing new, so no window is told.
  back.custom[2] = QColor(QStringLiteral("#604020"));
  CHECK(saveComponentColors(back));
  CHECK(told == 3);

  // An unknown palette and a colour that is not one read as the defaults.
  QSettings().setValue(kPaletteKey, QStringLiteral("rainbow"));
  QSettings().setValue(kCustomKey, QStringLiteral("not a color,#010203"));
  const ComponentColorsChoice odd = savedComponentColors();
  CHECK(odd.palette == ComponentPalette::Default);
  CHECK(odd.custom[0] == themeColor(ColorRole::Component0, false));
  CHECK(odd.custom[1] == QColor(QStringLiteral("#010203")));

  QObject::disconnect(counting);
  if (paletteBefore.isValid()) {
    QSettings().setValue(kPaletteKey, paletteBefore);
  } else {
    QSettings().remove(kPaletteKey);
  }
  if (customBefore.isValid()) {
    QSettings().setValue(kCustomKey, customBefore);
  } else {
    QSettings().remove(kCustomKey);
  }
  setComponentPalette(ComponentPalette::Default, {});
}

DocumentSnapshot::Component component(const QString& uid, int color = -1, const QString& variantsOf = QString()) {
  DocumentSnapshot::Component made;
  made.uid = uid;
  made.name = uid;
  made.color = color;
  made.variantsOf = variantsOf;
  return made;
}

void chosenColorTests() {
  setComponentPalette(ComponentPalette::Default, {});
  // The root, a component on its automatic colour, one given colour 7 (of
  // the menu's 1 to 8: slot 6) and its variant.
  const QVector<DocumentSnapshot::Component> components = {
      component(QStringLiteral("C0")), component(QStringLiteral("C1")), component(QStringLiteral("C2"), 6),
      component(QStringLiteral("C3"), -1, QStringLiteral("C2")), component(QStringLiteral("C4"))};
  CHECK(componentColorIndex(components, QStringLiteral("C0")) == -1);
  CHECK(componentColorIndex(components, QStringLiteral("C1")) == 0);
  CHECK(componentColorIndex(components, QStringLiteral("C2")) == 6);
  CHECK(componentColorIndex(components, QStringLiteral("C3")) == 6);
  CHECK(componentColorIndex(components, QStringLiteral("C4")) == 3); // automatic: its place
  CHECK(componentChosenColor(components, QStringLiteral("C1")) == -1);
  CHECK(componentChosenColor(components, QStringLiteral("C3")) == 6);
  CHECK(componentColorOwner(components, QStringLiteral("C3")) == QStringLiteral("C2"));
  CHECK(componentColorOwner(components, QStringLiteral("C1")) == QStringLiteral("C1"));
  // Every place takes the same colour: the Browser's row colour too.
  CHECK(componentRowColor(components, QStringLiteral("C3")) == themeColor(ColorRole::Component6, false));
  CHECK(componentRowColor(components, QStringLiteral("C0")) == rootComponentColor());
  // A pre-made palette's colour for the surface it is drawn on.
  setComponentPalette(ComponentPalette::Tritanopia, {});
  CHECK(componentRowColor(components, QStringLiteral("C2"), true) ==
        componentPaletteColor(ComponentPalette::Tritanopia, 6, true));
  CHECK(componentRowColor(components, QStringLiteral("C2"), false) ==
        componentPaletteColor(ComponentPalette::Tritanopia, 6, false));
  setComponentPalette(ComponentPalette::Default, {});
}

// None (mitcad#4122): not a palette of colours of its own.
void noneTests() {
  // Its id round-trips; it is listed last, after Custom; Default stays the
  // default of a choice and of an unknown or missing id.
  CHECK(componentPaletteId(ComponentPalette::None) == QStringLiteral("none"));
  CHECK(componentPaletteFromId(QStringLiteral("none")) == ComponentPalette::None);
  CHECK(allComponentPalettes().back() == ComponentPalette::None);
  CHECK(ComponentColorsChoice().palette == ComponentPalette::Default);
  CHECK(componentPaletteFromId(QString()) == ComponentPalette::Default);

  // Every other palette shows its colours in the chrome.
  for (const ComponentPalette palette : allComponentPalettes()) {
    setComponentPalette(palette, {});
    CHECK_AT(componentColorsShown() == (palette != ComponentPalette::None), componentPaletteId(palette));
  }

  // With None: no colours in the chrome; where a colour is still drawn
  // (View › Component Colors, the section caps, the active row's tint),
  // Default's on both surfaces, whatever Custom keeps.
  std::vector<QColor> mine = ComponentColorsChoice::defaultCustomComponentColors();
  mine[0] = QColor(QStringLiteral("#123456"));
  setComponentPalette(ComponentPalette::None, mine);
  CHECK(!componentColorsShown());
  for (int i = 0; i < kComponentPaletteSize; ++i) {
    for (const bool dark : {false, true}) {
      CHECK(componentPaletteColor(ComponentPalette::None, i, dark) ==
            componentPaletteColor(ComponentPalette::Default, i, dark));
      CHECK(componentPaletteColor(i, dark) == componentPaletteColor(ComponentPalette::Default, i, dark));
    }
  }
  // Custom's colours are kept for when Custom is chosen again.
  CHECK(customComponentColors()[0] == QColor(QStringLiteral("#123456")));
  // A component's stored colour stays its colour index; its row's colour
  // (the active tint's) is Default's.
  const QVector<DocumentSnapshot::Component> components = {component(QStringLiteral("C0")),
                                                           component(QStringLiteral("C1"), 5)};
  CHECK(componentColorIndex(components, QStringLiteral("C1")) == 5);
  CHECK(componentRowColor(components, QStringLiteral("C1"), true) == themeColor(ColorRole::Component5, false));
  setComponentPalette(ComponentPalette::Default, {});
  CHECK(componentColorsShown());

  // Saved as "none", in effect, the windows told; Default again (Restore
  // Defaults) tells them once more and shows the colours.
  const QVariant paletteBefore = QSettings().value(kPaletteKey);
  const QVariant customBefore = QSettings().value(kCustomKey);
  QSettings().remove(kPaletteKey);
  QSettings().remove(kCustomKey);
  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&ComponentColorsNotifier::instance(), &ComponentColorsNotifier::changed, [&told] { ++told; });
  ComponentColorsChoice choice;
  choice.palette = ComponentPalette::None;
  CHECK(saveComponentColors(choice));
  CHECK(QSettings().value(kPaletteKey).toString() == QStringLiteral("none"));
  CHECK(savedComponentColors().palette == ComponentPalette::None);
  CHECK(savedComponentColors().describe() == QStringLiteral("none"));
  CHECK(componentPalette() == ComponentPalette::None);
  CHECK(!componentColorsShown());
  CHECK(told == 1);
  CHECK(!saveComponentColors(choice)); // no change
  CHECK(told == 1);
  // The next start: None in effect again, no window told.
  setComponentPalette(ComponentPalette::Default, {});
  applySavedComponentColors();
  CHECK(!componentColorsShown());
  CHECK(told == 1);
  choice.palette = ComponentPalette::Default;
  CHECK(saveComponentColors(choice));
  CHECK(told == 2);
  CHECK(componentColorsShown());
  CHECK(QSettings().value(kPaletteKey).toString() == QStringLiteral("default"));

  QObject::disconnect(counting);
  if (paletteBefore.isValid()) {
    QSettings().setValue(kPaletteKey, paletteBefore);
  } else {
    QSettings().remove(kPaletteKey);
  }
  if (customBefore.isValid()) {
    QSettings().setValue(kCustomKey, customBefore);
  } else {
    QSettings().remove(kCustomKey);
  }
  setComponentPalette(ComponentPalette::Default, {});
}

void tintTests() {
  // Default's colours at the tint's one intensity, as before.
  for (int i = 0; i < kComponentPaletteSize; ++i) {
    for (const bool dark : {false, true}) {
      CHECK(browserRows::activeComponentTintAlpha(componentPaletteColor(ComponentPalette::Default, i, dark), dark) ==
            browserRows::kActiveComponentTintAlpha);
    }
  }
  // Every pre-made palette's: a visible tint that keeps the names at 4.5:1.
  for (const ComponentPalette palette : kPremade) {
    for (const bool dark : {false, true}) {
      const QColor surface = themeColor(ColorRole::Surface, dark);
      const QColor text = themeColor(ColorRole::Text, dark);
      const QColor hidden = themeColor(ColorRole::TextHidden, dark);
      for (int i = 0; i < kComponentPaletteSize; ++i) {
        const QColor color = componentPaletteColor(palette, i, dark);
        const double alpha = browserRows::activeComponentTintAlpha(color, dark);
        CHECK_AT(alpha >= 0.15 && alpha <= browserRows::kActiveComponentTintAlpha, color.name());
        const QColor shown = browserRows::activeComponentTintOn(color, surface, alpha);
        CHECK_AT(contrastRatio(text, shown) >= 4.5 && contrastRatio(hidden, shown) >= 4.5, color.name());
        CHECK(qAbs(browserRows::activeComponentTint(color, dark).alphaF() - alpha) < 0.01);
      }
    }
  }
}

} // namespace

int componentPaletteTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have: app.unit names no organization, and
  // QSettings' Windows registry then keeps nothing (0.81.0-rc1 on Windows).
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadComponentPaletteTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadComponentPaletteTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  defaultTests();
  premadeTests();
  customTests();
  preferenceTests();
  chosenColorTests();
  noneTests();
  tintTests();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(componentPaletteTests);
