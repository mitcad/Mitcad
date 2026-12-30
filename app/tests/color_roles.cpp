// SPDX-License-Identifier: MIT
// The color roles (mitcad#1041, docs/ui-conventions.md "Colors"): the role
// table is complete and in the enum's order; every text role reads at
// least 4.5:1 and every indicator 3:1 on the light and the dark chrome's
// surfaces, every fill under its text and every badge under its mark; a
// hidden Browser row's name on every row card (TextHidden) and in the Docked
// layout further from a shown name (TextHiddenDocked, mitcad#4676; a selected
// one keeps TextHidden on the selection's band, mitcad#4723); the
// status hues stay reserved: the domain palettes keep away from the error's
// red and the warning's yellow; the AppKit chrome's shared table of the
// command inputs reads the roles (the components': component_palettes.cpp).
#include "UnitTests.hpp"
#include <algorithm>
#include <array>
#include <cmath>
#include <cstdio>
#include <iterator>
#include <set>
#include <vector>

#include <QColor>
#include <QPalette>
#include <QSet>
#include <QString>

#include "framework/BoostButton.hpp"
#include "framework/Command.hpp"
#include "framework/DiscordButton.hpp"
#include "framework/InputPicks.hpp"
#include "framework/NoticeLevel.hpp"
#include "framework/PointingMarker.hpp"
#include "framework/Theme.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& what = QString()) {
  if (!condition) {
    std::fprintf(stderr, "color_roles.cpp:%d: check failed: %s %s\n", line, expression, qPrintable(what));
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)
#define CHECK_ROLE(expr, role) check((expr), #expr, __LINE__, colorRoleName(role))

using namespace mitcad;

// The surfaces the chrome draws text and indicators on, light and dark:
// the window, the panels and the raised controls (WindowColors), white,
// and on a dark theme the Floating card (#464748, mitcad#961) for the
// status texts.
std::vector<QColor> surfaces(bool dark) {
  std::vector<QColor> all = {themeColor(ColorRole::Window, dark), themeColor(ColorRole::Surface, dark),
                             themeColor(ColorRole::Raised, dark)};
  if (!dark) {
    all.push_back(QColor(Qt::white));
  }
  return all;
}

void tableTests() {
  const std::vector<ColorRole>& roles = allColorRoles();
  CHECK(!roles.empty());
  std::set<QString> names;
  for (std::size_t i = 0; i < roles.size(); ++i) {
    // In the enum's order: the table is read by the role's value.
    CHECK_ROLE(static_cast<std::size_t>(roles[i]) == i, roles[i]);
    const QString name = colorRoleName(roles[i]);
    CHECK(!name.isEmpty());
    CHECK_ROLE(names.insert(name).second, roles[i]);
    CHECK_ROLE(themeColor(roles[i], false).isValid() && themeColor(roles[i], true).isValid(), roles[i]);
  }
  // Every role of the enum has its row: the table is as long as the enum
  // (its end marker, not the last role's name, which every branch adding a
  // role would have to change).
  CHECK(roles.size() == static_cast<std::size_t>(ColorRole::Count));
  // A palette's lightness picks the value; the 3D view's by its background.
  QPalette night;
  night.setColor(QPalette::Window, QColor(0x14, 0x15, 0x18));
  QPalette day;
  day.setColor(QPalette::Window, QColor(0xe4, 0xe7, 0xec));
  CHECK(themeColor(ColorRole::ErrorText, night) == themeColor(ColorRole::ErrorText, true));
  CHECK(themeColor(ColorRole::ErrorText, day) == themeColor(ColorRole::ErrorText, false));
  CHECK(errorColor(day) == themeColor(ColorRole::ErrorText, false));
  // Every dark window's error text is the dark theme's: the window, a panel,
  // the Floating card (their contrast is in contrastTests).
  for (const QColor& window : {QColor(0x14, 0x15, 0x18), QColor(0x1f, 0x20, 0x24), QColor(0x46, 0x47, 0x48)}) {
    QPalette dark;
    dark.setColor(QPalette::Window, window);
    CHECK(errorColor(dark) == themeColor(ColorRole::ErrorText, true));
  }
  CHECK(warningColor(night) == themeColor(ColorRole::WarningText, true));
  CHECK(actionColor(day) == themeColor(ColorRole::Action, false));
  CHECK(viewColor(ColorRole::SelectLine, true) != viewColor(ColorRole::SelectLine, false));
  CHECK(viewColor(ColorRole::PrintOverhang, true) != viewColor(ColorRole::PrintOverhang, false));
  // One selection blue and one hover color in the 3D view on any background
  // (mitcad#852 C3).
  CHECK(viewColor(ColorRole::Select, true) == viewColor(ColorRole::Select, false));
  CHECK(viewColor(ColorRole::Hover, true) == viewColor(ColorRole::Hover, false));
  // The levels read the table (mitcad#1040).
  CHECK(noticeColor(NoticeLevel::Success, day) == themeColor(ColorRole::SuccessText, false));
  CHECK(noticeColor(NoticeLevel::Hint, night) == themeColor(ColorRole::InfoText, true));
  CHECK(noticeFill(NoticeLevel::Warning, night) == themeColor(ColorRole::WarningFill, true));
  // The command inputs' shared table, Qt's and AppKit's, cycling.
  CHECK(commandInputColor(0) == themeColor(ColorRole::Input1, false));
  CHECK(commandInputColor(5) == themeColor(ColorRole::Input6, false));
  CHECK(commandInputColor(7) == themeColor(ColorRole::Input8, false));
  CHECK(commandInputColor(8) == themeColor(ColorRole::Input1, false));
  CHECK(commandInputColor(-1) == themeColor(ColorRole::Input8, false));
  CHECK(kStateDimOpacity > 0.0 && kStateDimOpacity < 1.0);
}

void commandPaletteTests() {
  // Boundary Surface's Fill a Loop: five flat picks, a continuity list
  // shown only with Boundary Edges, and the two hidden Network picks.
  const QString edges = QStringLiteral("edges");
  const QString own = QStringLiteral("own_continuity");
  const QString chain = QStringLiteral("chain");
  const QString openFaces = QStringLiteral("open_faces");
  const auto pick = [](const QString& id) { return selectionInput(id, id, SelectKind::Edge); };
  const auto list = [](const QString& id, const InputDef& selection) {
    return listInput(id, id, {selection}, QStringLiteral("Add Chain"), QStringLiteral("Chain %1"), 0);
  };
  const InputDef continuity = list(own, pick(chain)).withVisible([&edges](const CommandState& state) {
    return !state.items(edges).isEmpty();
  });
  const auto network = [](const CommandState& state) {
    return state.choice(QStringLiteral("mode")) == QStringLiteral("network");
  };
  const QStringList flat{QStringLiteral("curves"), QStringLiteral("guides"), QStringLiteral("portions"), edges,
                         openFaces};
  QVector<InputDef> inputs{pick(flat[0]), pick(flat[1]), pick(flat[2]), pick(edges), pick(openFaces), continuity,
                           pick(QStringLiteral("u")).withVisible(network),
                           pick(QStringLiteral("v")).withVisible(network)};
  CommandState state;
  state.setChoice(QStringLiteral("mode"), QStringLiteral("loop"));
  state.setRows(own, 3);
  const auto row = [&own, &chain](int i) { return CommandState::rowKey(own, i, chain); };
  CHECK(!commandInputColors(inputs, state, false).contains(row(0)));
  state.setItems(edges, {{SelectKind::Edge, QStringLiteral("F1.b0"), QStringLiteral("E1"), QString()}});
  for (const bool dark : {false, true}) {
    const auto colors = commandInputColors(inputs, state, dark);
    QSet<QRgb> seen;
    for (int i = 0; i < flat.size(); ++i) {
      CHECK(colors.value(flat[i]) == commandInputColor(i, dark));
      CHECK(!seen.contains(colors.value(flat[i]).rgba()));
      seen.insert(colors.value(flat[i]).rgba());
    }
    for (int i = 0; i < 3; ++i) {
      CHECK(colors.value(row(i)) == commandInputColor(i + 5, dark));
      CHECK(!seen.contains(colors.value(row(i)).rgba()));
      seen.insert(colors.value(row(i)).rgba());
    }
  }
  // The ninth row of a list with the whole palette repeats its first.
  state.setRows(own, 9);
  auto colors = commandInputColors({continuity}, state, false);
  CHECK(colors.value(row(8)) == colors.value(row(0)));
  colors = commandInputColors(inputs, state, false);
  CHECK(colors.value(row(3)) == colors.value(row(0)));

  // A second list follows the first list's rows, and reserves neither a
  // hidden flat field nor a new slot for a click-only field.
  const QString secondList = QStringLiteral("second_list");
  const QString clickOnly = QStringLiteral("click_only");
  state.setRows(own, 1);
  state.setRows(secondList, 2);
  inputs.prepend(pick(clickOnly).withChosenByClick());
  inputs.append(list(secondList, pick(chain)));
  const QString secondRow = CommandState::rowKey(secondList, 0, chain);
  CHECK(commandInputColors(inputs, state, false).value(secondRow) == commandInputColor(6));

  // A row's explicit swatch stays in force and puts that color out of
  // reach of later default rows.
  state.setRows(own, 1);
  colors = commandInputColors({list(own, pick(chain).withColor(commandInputColor(0))), list(secondList, pick(chain))},
                              state, false);
  CHECK(colors.value(row(0)) == commandInputColor(0));
  CHECK(colors.value(secondRow) == commandInputColor(1));

  QVector<InputDef> allSwatches;
  for (int i = 0; i < kCommandInputPaletteSize; ++i) {
    allSwatches.append(pick(QString::number(i)));
  }
  allSwatches.append(list(own, pick(chain)));
  CHECK(commandInputColors(allSwatches, state, true).value(row(0)) == themeColor(ColorRole::Text, true));
}

void contrastTests() {
  // The ratio itself: black on white is 21:1, a colour on itself 1:1.
  CHECK(std::abs(contrastRatio(QColor(Qt::black), QColor(Qt::white)) - 21.0) < 0.01);
  CHECK(std::abs(contrastRatio(QColor(0x80, 0x80, 0x80), QColor(0x80, 0x80, 0x80)) - 1.0) < 1e-9);
  for (const ColorRole role : allColorRoles()) {
    for (const bool dark : {false, true}) {
      const QColor value = themeColor(role, dark);
      const QColor partner = themeColor(colorRolePartner(role), dark);
      switch (colorRoleUse(role)) {
      case ColorUse::Text:
        for (const QColor& surface : surfaces(dark)) {
          CHECK_ROLE(contrastRatio(value, surface) >= 4.5, role);
        }
        break;
      case ColorUse::Indicator:
        for (const QColor& surface : surfaces(dark)) {
          CHECK_ROLE(contrastRatio(value, surface) >= 3.0, role);
        }
        break;
      case ColorUse::Fill:
        // Under its text (the window's text, or its own).
        CHECK_ROLE(colorRolePartner(role) != role, role);
        CHECK_ROLE(contrastRatio(partner, value) >= 4.5, role);
        break;
      case ColorUse::Badge:
        // Under its mark or its text.
        CHECK_ROLE(colorRolePartner(role) != role, role);
        CHECK_ROLE(contrastRatio(partner, value) >= 4.5, role);
        break;
      case ColorUse::View:
        break;
      }
    }
  }
  // The status texts also on the Floating card (mitcad#961).
  const QColor card(0x46, 0x47, 0x48);
  for (const ColorRole role :
       {ColorRole::ErrorText, ColorRole::WarningText, ColorRole::SuccessText, ColorRole::InfoText}) {
    CHECK_ROLE(contrastRatio(themeColor(role, true), card) >= 4.5, role);
  }
  // The bound state's text on its own fill (the fx badges), as a Fill above.
  CHECK(colorRolePartner(ColorRole::BoundFill) == ColorRole::BoundText);
}

// A translucent colour over an opaque one, as the screen shows it.
QColor over(const QColor& top, const QColor& below) {
  const float a = top.alphaF();
  return QColor::fromRgbF(a * top.redF() + (1.0f - a) * below.redF(), a * top.greenF() + (1.0f - a) * below.greenF(),
                          a * top.blueF() + (1.0f - a) * below.blueF());
}

// The Boost development pill (mitcad#1990): its label in the window's text
// reads at least 4.5:1 also under the pointer's tint of Support, pressed
// (the strongest), on every surface, light and dark.
void boostTintTests() {
  for (const bool dark : {false, true}) {
    QColor tint = themeColor(ColorRole::Support, dark);
    tint.setAlpha(kBoostPressedTint);
    CHECK(kBoostHoverTint < kBoostPressedTint);
    for (const QColor& surface : surfaces(dark)) {
      CHECK(contrastRatio(themeColor(ColorRole::Text, dark), over(tint, surface)) >= 4.5);
    }
  }
}

// The Discord pill (mitcad#2159): one blurple on both themes, its white
// mark and × at least 4.5:1 on it, also on its darker shades under the
// pointer and pressed; a blue apart from the accent's.
void discordPillTests() {
  const QColor fill = themeColor(ColorRole::DiscordFill, false);
  CHECK(fill == themeColor(ColorRole::DiscordFill, true));
  CHECK(colorRolePartner(ColorRole::DiscordFill) == ColorRole::DiscordMark);
  CHECK(kDiscordHoverDarker > 100 && kDiscordHoverDarker < kDiscordPressedDarker);
  for (const bool dark : {false, true}) {
    const QColor mark = themeColor(ColorRole::DiscordMark, dark);
    CHECK(contrastRatio(mark, fill.darker(kDiscordHoverDarker)) >= 4.5);
    CHECK(contrastRatio(mark, fill.darker(kDiscordPressedDarker)) >= 4.5);
    CHECK(fill != themeColor(ColorRole::Action, dark));
  }
}

// The formula editor's token colours (mitcad#2179): each at least 4.5:1
// also on the current line's and the matching bracket's fills (the window
// colour is the field's, checked with the surfaces), as is an unknown
// name's error text; the hues away from the error's red and the warning's
// yellow.
void formulaSyntaxTests() {
  const ColorRole tokens[] = {ColorRole::FormulaName,    ColorRole::FormulaFunction, ColorRole::FormulaKeyword,
                              ColorRole::FormulaNumber,  ColorRole::FormulaUnit,     ColorRole::FormulaOperator,
                              ColorRole::FormulaString,  ColorRole::ErrorText,       ColorRole::Text};
  const QColor red = themeColor(ColorRole::ErrorBadge, false);
  const QColor yellow = themeColor(ColorRole::WarningBadge, false);
  for (const bool dark : {false, true}) {
    for (const ColorRole fill : {ColorRole::FormulaLine, ColorRole::FormulaBracket}) {
      for (const ColorRole role : tokens) {
        CHECK_ROLE(contrastRatio(themeColor(role, dark), themeColor(fill, dark)) >= 4.5, role);
      }
    }
    for (const ColorRole role : tokens) {
      if (role == ColorRole::ErrorText || role == ColorRole::Text) {
        continue;
      }
      const QColor value = themeColor(role, dark);
      const bool grey = value.hsvSaturationF() < 0.35;
      const double hueRed = std::min(std::abs(value.hsvHueF() - red.hsvHueF()) * 360.0,
                                     360.0 - std::abs(value.hsvHueF() - red.hsvHueF()) * 360.0);
      const double hueYellow = std::min(std::abs(value.hsvHueF() - yellow.hsvHueF()) * 360.0,
                                        360.0 - std::abs(value.hsvHueF() - yellow.hsvHueF()) * 360.0);
      CHECK_ROLE(grey || (hueRed >= 12.0 && hueYellow >= 12.0), role);
    }
  }
}

// A hidden Browser row's name (mitcad#1101): TextHidden at least 4.5:1 on
// every card a row is drawn on, Docked and Floating, light and dark, and
// still dimmer than a shown row's name (Text): less contrast on each card,
// and at least 1.2:1 apart from it. A Floating row's card is the
// window's colour at 80% (dark) or 85% (light) over the view
// (cardFillColor, BrowserTree::paintRowBox), so the view's background
// shows through: over a white view the dark card is about #5b5b5b, where
// the secondary grey (#b4b8be) read 3.4:1.
void hiddenRowTests() {
  // The view's backgrounds under a card: the presets' extremes (White, the
  // Gradient's top, the Dark preset's two) and a black one (Custom).
  const std::vector<QColor> views = {QColor(0xff, 0xff, 0xff), QColor(0xf7, 0xf8, 0xfa), QColor(0x3b, 0x42, 0x4d),
                                     QColor(0x1c, 0x20, 0x27), QColor(0x00, 0x00, 0x00)};
  // The windows a Floating card takes its material from, the platform's
  // palette: Qt's own style's and GTK's dark (#323232, the ticket's picture),
  // Windows 11's, macOS's; light ones likewise, and white.
  const std::vector<QColor> darkWindows = {QColor(0x32, 0x32, 0x32), QColor(0x2d, 0x2d, 0x2d),
                                           QColor(0x20, 0x20, 0x20), QColor(0x1e, 0x1e, 0x1e)};
  const std::vector<QColor> lightWindows = {QColor(0xef, 0xef, 0xef), QColor(0xf3, 0xf3, 0xf3),
                                            QColor(0xec, 0xec, 0xec), QColor(0xff, 0xff, 0xff)};
  for (const bool dark : {false, true}) {
    // Docked: the window, the panels, the raised controls (and white).
    std::vector<QColor> cards = surfaces(dark);
    if (dark) {
      cards.push_back(QColor(0x46, 0x47, 0x48)); // the Floating card of mitcad#961
    }
    // Floating: each window's card material over each view.
    const std::vector<QColor>& windows = dark ? darkWindows : lightWindows;
    for (const QColor& window : windows) {
      QPalette palette;
      palette.setColor(QPalette::Window, window);
      CHECK(isDarkPalette(palette) == dark);
      for (const QColor& view : views) {
        cards.push_back(over(cardFillColor(palette), view));
      }
    }
    const QColor hidden = themeColor(ColorRole::TextHidden, dark);
    const QColor shown = themeColor(ColorRole::Text, dark);
    for (const QColor& card : cards) {
      check(contrastRatio(hidden, card) >= 4.5, "contrastRatio(hidden, card) >= 4.5", __LINE__,
            QStringLiteral("%1 on %2").arg(hidden.name(), card.name()));
      check(contrastRatio(shown, card) > contrastRatio(hidden, card),
            "contrastRatio(shown, card) > contrastRatio(hidden, card)", __LINE__,
            QStringLiteral("%1 on %2").arg(hidden.name(), card.name()));
    }
    // Visibly dimmer than a shown row's name.
    CHECK(contrastRatio(hidden, shown) >= 1.2);
  }
}

// A hidden Browser row's name in the Docked layout (mitcad#4676, GitHub
// mitcad/Mitcad#1612): TextHiddenDocked at least 4.5:1 on every solid
// surface a Docked row is drawn on (the window, the panels, the raised
// controls, and white on a light theme), on the Rows background's box (the
// panel palette's card material over the panel) and under its hover tint
// (the text at 8%), light and dark; a wider step from a shown row's name
// (Text) than TextHidden's: at least 2:1 on the dark theme (TextHidden's
// 1.2:1 there was what the report could not tell apart), and more than
// TextHidden's on either theme. The active component's tint keeps
// TextHidden (browser_active_highlight, component_palettes), and so does the
// selection's band, where TextHidden keeps 4.5:1 (mitcad#4723).
void hiddenDockedRowTests() {
  for (const bool dark : {false, true}) {
    const QColor docked = themeColor(ColorRole::TextHiddenDocked, dark);
    const QColor hidden = themeColor(ColorRole::TextHidden, dark);
    const QColor shown = themeColor(ColorRole::Text, dark);
    const QColor panel = themeColor(ColorRole::Surface, dark);
    QColor hover = shown;
    hover.setAlphaF(0.08f);
    QPalette panelPalette;
    panelPalette.setColor(QPalette::Window, panel);
    CHECK(isDarkPalette(panelPalette) == dark);
    const QColor box = over(cardFillColor(panelPalette), panel);
    std::vector<QColor> backgrounds = surfaces(dark);
    backgrounds.push_back(box);
    backgrounds.push_back(over(hover, box));
    for (const QColor& background : backgrounds) {
      check(contrastRatio(docked, background) >= 4.5, "contrastRatio(docked, background) >= 4.5", __LINE__,
            QStringLiteral("%1 on %2").arg(docked.name(), background.name()));
      // Still dimmer than a shown name there.
      check(contrastRatio(shown, background) > contrastRatio(docked, background),
            "contrastRatio(shown, background) > contrastRatio(docked, background)", __LINE__,
            QStringLiteral("%1 on %2").arg(docked.name(), background.name()));
    }
    // The selection's band (mitcad#4723): the action blue at 30% (24% in an
    // inactive window) over the panel (paintRowBand), and with the Rows
    // background at 30% (16%) over the row's box (BrowserTree::paintRowBox).
    // The same blue for every component palette: the band does not take a
    // component's colour. TextHiddenDocked measures about 3.5:1 (light) and
    // 3.3:1 (dark) on the active band, under 4.5:1, so a selected hidden
    // Docked row's name is drawn in TextHidden (BrowserDelegate::
    // shownNameRole), which keeps 4.5:1 on every band and stays dimmer than
    // a shown name there.
    const QColor action = themeColor(ColorRole::Action, dark);
    std::vector<QColor> bands;
    for (const float alpha : {0.30f, 0.24f}) {
      QColor fill = action;
      fill.setAlphaF(alpha);
      bands.push_back(over(fill, panel));
    }
    for (const float alpha : {0.30f, 0.16f}) {
      QColor fill = action;
      fill.setAlphaF(alpha);
      bands.push_back(over(fill, box));
    }
    for (const QColor& band : bands) {
      check(contrastRatio(hidden, band) >= 4.5, "contrastRatio(hidden, band) >= 4.5", __LINE__,
            QStringLiteral("%1 on %2").arg(hidden.name(), band.name()));
      check(contrastRatio(shown, band) > contrastRatio(hidden, band),
            "contrastRatio(shown, band) > contrastRatio(hidden, band)", __LINE__,
            QStringLiteral("%1 on %2").arg(hidden.name(), band.name()));
    }
    // Further from Text than TextHidden: darker on a dark theme, lighter on
    // a light one.
    CHECK(contrastRatio(docked, shown) > contrastRatio(hidden, shown));
    CHECK(dark ? docked.lightness() < hidden.lightness() : docked.lightness() > hidden.lightness());
    if (dark) {
      CHECK(contrastRatio(docked, shown) >= 2.0);
    }
    // A grey, as TextHidden: no hue that reads as a state.
    CHECK(docked.hsvSaturationF() < 0.15);
  }
  // Text and TextHidden as they were (the Floating rows, the disabled
  // palette and the other lists keep them).
  CHECK(themeColor(ColorRole::TextHidden, false) == QColor(0x4c, 0x52, 0x5c));
  CHECK(themeColor(ColorRole::TextHidden, true) == QColor(0xd0, 0xd4, 0xda));
  CHECK(themeColor(ColorRole::Text, false) == QColor(0x1d, 0x20, 0x26));
  CHECK(themeColor(ColorRole::Text, true) == QColor(0xe6, 0xe8, 0xec));
}

// How far apart two hues are, in degrees (0 to 180).
double hueDistance(const QColor& a, const QColor& b) {
  const double d = std::abs(a.hsvHueF() - b.hsvHueF()) * 360.0;
  return std::min(d, 360.0 - d);
}

void reservedHueTests() {
  // The domain palettes with a legend keep away from the error's red and
  // the warning's yellow (mitcad#852 C2, C4, C5), or are grey enough not
  // to read as them.
  const QColor red = themeColor(ColorRole::ErrorBadge, false);
  const QColor yellow = themeColor(ColorRole::WarningBadge, false);
  const ColorRole domain[] = {
      ColorRole::Component0, ColorRole::Component1, ColorRole::Component2, ColorRole::Component3,
      ColorRole::Component4, ColorRole::Component5, ColorRole::Component6, ColorRole::Component7,
      ColorRole::RuleFrame,  ColorRole::RuleName,   ColorRole::RuleLiteral, ColorRole::RuleFormula,
      ColorRole::RuleLogic,  ColorRole::RuleAction, ColorRole::PrintOverhang, ColorRole::PrintThin,
      ColorRole::PrintGap,    ColorRole::DraftPositive, ColorRole::DraftUnder, ColorRole::DraftNegative,
      ColorRole::SearchMatch, ColorRole::JointA,    ColorRole::JointB,     ColorRole::JointOrigin,
      ColorRole::CamStock,    ColorRole::CamLeftThin, ColorRole::CamLeftThick, ColorRole::CamGouge,
      ColorRole::CamCompareLeft, ColorRole::CamCompareOver, ColorRole::CamCompareGouge,
      ColorRole::CamCompareNotJudged, ColorRole::CamStockAluminium, ColorRole::CamStockSteel,
      ColorRole::CamStockStainless, ColorRole::CamStockPlastic, ColorRole::CamStockWood, ColorRole::CamStockBrass, ColorRole::CamStockCopper,
      ColorRole::Support,     ColorRole::DiscordFill,
      ColorRole::DeviationInside, ColorRole::DeviationNeutral, ColorRole::DeviationOutside,
      ColorRole::DeviationUnmeasured,
      ColorRole::ContinuityNone, ColorRole::ContinuityG0, ColorRole::ContinuityG1, ColorRole::ContinuityG2,
      // mitcad#2517
      ColorRole::ZebraDark, ColorRole::ZebraLight, ColorRole::CurvatureConcave, ColorRole::CurvatureFlat,
      ColorRole::CurvatureConvex, ColorRole::Isocurve, ColorRole::EnvironmentSky, ColorRole::EnvironmentFloor,
      ColorRole::EnvironmentLight,
      // mitcad#2691
      ColorRole::PreviewPiece, ColorRole::PreviewPart,
      // mitcad#2639
      ColorRole::ThicknessLow, ColorRole::ThicknessMiddle, ColorRole::ThicknessHigh, ColorRole::ThicknessOver,
      ColorRole::SimulationLow, ColorRole::SimulationMid, ColorRole::SimulationHigh,
      // mitcad#3867
      ColorRole::SymmetrySymmetric, ColorRole::SymmetryAsymmetric, ColorRole::SymmetryUnique,
      // mitcad#5960
      ColorRole::SurfaceTypePlanar, ColorRole::SurfaceTypeCylindrical, ColorRole::SurfaceTypeConical,
      ColorRole::SurfaceTypeSpherical, ColorRole::SurfaceTypeToroidal, ColorRole::SurfaceTypeSpline,
      ColorRole::SurfaceTypeOther,
      // mitcad#6673
      ColorRole::AccessReached, ColorRole::AccessPartly, ColorRole::AccessUnreached,
      // mitcad#3881
      ColorRole::SimulationSupport, ColorRole::SimulationLoad, ColorRole::SimulationContactA,
      ColorRole::SimulationContactB,
      // mitcad#4809
      ColorRole::SimulationMember,
  };
  for (const ColorRole role : domain) {
    for (const bool dark : {false, true}) {
      const QColor value = themeColor(role, dark);
      const bool grey = value.hsvSaturationF() < 0.35;
      CHECK_ROLE(grey || hueDistance(value, red) >= 12.0, role);
      CHECK_ROLE(grey || hueDistance(value, yellow) >= 12.0, role);
    }
  }
  // The warning is yellow, apart from the handles' orange (C2).
  CHECK(hueDistance(yellow, themeColor(ColorRole::Handle, false)) >= 15.0);
  // An axis-colored handle hovered or dragged takes none of the axis
  // colors, nor a status hue (mitcad#1707): grey enough, or far in hue.
  for (const bool dark : {false, true}) {
    const QColor active = themeColor(ColorRole::HandleActive, dark);
    const bool grey = active.hsvSaturationF() < 0.35;
    for (const ColorRole axis : {ColorRole::AxisX, ColorRole::AxisY, ColorRole::AxisZ, ColorRole::Select}) {
      CHECK_ROLE(grey || hueDistance(active, themeColor(axis, dark)) >= 30.0, axis);
    }
    CHECK(grey || (hueDistance(active, red) >= 12.0 && hueDistance(active, yellow) >= 12.0));
  }
  // The rule blocks' actions and literals off the status hues (C5): not
  // the success's green either.
  const QColor green = themeColor(ColorRole::SuccessBadge, false);
  CHECK(hueDistance(themeColor(ColorRole::RuleLiteral, false), green) >= 40.0);
  CHECK(hueDistance(themeColor(ColorRole::RuleAction, false), yellow) >= 20.0);
  // Draft Analysis' three classes (mitcad#2166) and Accessibility
  // Analysis' (mitcad#2638) tell apart at a glance, on either background.
  for (const bool dark : {false, true}) {
    const std::array<std::array<ColorRole, 3>, 2> analyses = {
        {{ColorRole::DraftPositive, ColorRole::DraftUnder, ColorRole::DraftNegative},
         {ColorRole::AccessReached, ColorRole::AccessUnreached, ColorRole::AccessPartly}}};
    for (const std::array<ColorRole, 3>& classes : analyses) {
      const QColor first = themeColor(classes[0], dark);
      const QColor second = themeColor(classes[1], dark);
      const QColor third = themeColor(classes[2], dark);
      CHECK_ROLE(hueDistance(first, second) >= 40.0, classes[0]);
      CHECK_ROLE(hueDistance(first, third) >= 40.0, classes[1]);
      CHECK_ROLE(hueDistance(second, third) >= 40.0, classes[2]);
    }
  }
  // Draft Analysis' also by lightness alone (mitcad#6673): needs more draft
  // the lightest, then towards the pull, then against it, at least 7 steps
  // of L* apart in full light and in the deepest shade the view gives them
  // (0.6 of the light: DraftTriangles, PrintOverlay.cpp). No status green
  // either, and the body's edges are darker than each. The same on both
  // backgrounds, as the legends.
  {
    const auto lightness = [](const QColor& color, double light) {
      const auto linear = [](double c) { return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4); };
      const double y = light * (0.2126 * linear(color.redF()) + 0.7152 * linear(color.greenF()) +
                                0.0722 * linear(color.blueF()));
      return 116.0 * std::cbrt(y) - 16.0;
    };
    const ColorRole steps[] = {ColorRole::DraftUnder, ColorRole::DraftPositive, ColorRole::DraftNegative};
    for (std::size_t i = 0; i < 3; ++i) {
      const QColor color = themeColor(steps[i], false);
      CHECK_ROLE(color == themeColor(steps[i], true), steps[i]);
      CHECK_ROLE(hueDistance(color, green) >= 30.0, steps[i]);
      CHECK_ROLE(contrastRatio(color, themeColor(ColorRole::Edge, false)) >= 2.0, steps[i]);
      if (i + 1 < 3) {
        const QColor next = themeColor(steps[i + 1], false);
        for (const double light : {1.0, 0.6}) {
          CHECK_ROLE(lightness(color, light) - lightness(next, light) >= 7.0, steps[i]);
        }
      }
    }
  }
  // Point Cloud Deviation's scale (mitcad#2240): its two ends far apart in
  // hue, the middle grey enough to read as neither.
  for (const bool dark : {false, true}) {
    const QColor inside = themeColor(ColorRole::DeviationInside, dark);
    const QColor outside = themeColor(ColorRole::DeviationOutside, dark);
    CHECK(hueDistance(inside, outside) >= 60.0);
    CHECK(themeColor(ColorRole::DeviationNeutral, dark).hsvSaturationF() < 0.2);
    // The points not measured (mitcad#2265): grey too, dimmer than the
    // neutral one towards the background (lighter on the light view,
    // darker on the dark one).
    const QColor unmeasured = themeColor(ColorRole::DeviationUnmeasured, dark);
    const QColor neutral = themeColor(ColorRole::DeviationNeutral, dark);
    CHECK(unmeasured.hsvSaturationF() < 0.2);
    CHECK(dark ? unmeasured.lightnessF() < neutral.lightnessF() - 0.1
               : unmeasured.lightnessF() > neutral.lightnessF() + 0.1);
  }
  // A preview's pieces (mitcad#2691): its two tones far apart in lightness,
  // so that two pieces side by side differ once see-through; the joining
  // parts' far in hue from both.
  {
    const QColor add = themeColor(ColorRole::PreviewAdd, false);
    const QColor piece = themeColor(ColorRole::PreviewPiece, false);
    const QColor part = themeColor(ColorRole::PreviewPart, false);
    CHECK(std::abs(add.lightnessF() - piece.lightnessF()) >= 0.25);
    CHECK(hueDistance(part, add) >= 40.0);
    CHECK(hueDistance(part, piece) >= 40.0);
  }
  // Continuity Analysis' classes (mitcad#2521): each at least 30° in hue
  // from the next and from any other, on either background.
  for (const bool dark : {false, true}) {
    const ColorRole classes[] = {ColorRole::ContinuityNone, ColorRole::ContinuityG0, ColorRole::ContinuityG1,
                                 ColorRole::ContinuityG2};
    for (std::size_t i = 0; i < 4; ++i) {
      for (std::size_t j = i + 1; j < 4; ++j) {
        CHECK_ROLE(hueDistance(themeColor(classes[i], dark), themeColor(classes[j], dark)) >= 30.0, classes[j]);
      }
    }
  }
  // The surface quality analyses (mitcad#2517): the same on either
  // background (baked into what is drawn); a Zebra's stripes far apart in
  // lightness; a Curvature Map's ends far apart in hue, its middle grey.
  for (const ColorRole role : {ColorRole::ZebraDark, ColorRole::ZebraLight, ColorRole::CurvatureConcave,
                               ColorRole::CurvatureFlat, ColorRole::CurvatureConvex, ColorRole::Isocurve,
                               ColorRole::EnvironmentSky, ColorRole::EnvironmentFloor, ColorRole::EnvironmentLight}) {
    CHECK_ROLE(viewColor(role, true) == viewColor(role, false), role);
  }
  CHECK(contrastRatio(themeColor(ColorRole::ZebraLight, false), themeColor(ColorRole::ZebraDark, false)) >= 10.0);
  CHECK(hueDistance(themeColor(ColorRole::CurvatureConcave, false), themeColor(ColorRole::CurvatureConvex, false)) >=
        60.0);
  CHECK(themeColor(ColorRole::CurvatureFlat, false).hsvSaturationF() < 0.2);
  // Thickness Analysis (mitcad#2639): the same on either background; its
  // scale darkens from the thin end to the thick one, and the walls over
  // the maximum stand apart in hue from the scale and from the walls under
  // the minimum.
  for (const ColorRole role :
       {ColorRole::ThicknessLow, ColorRole::ThicknessMiddle, ColorRole::ThicknessHigh, ColorRole::ThicknessOver}) {
    CHECK_ROLE(viewColor(role, true) == viewColor(role, false), role);
  }
  CHECK(themeColor(ColorRole::ThicknessLow, false).lightnessF() >
        themeColor(ColorRole::ThicknessMiddle, false).lightnessF());
  CHECK(themeColor(ColorRole::ThicknessMiddle, false).lightnessF() >
        themeColor(ColorRole::ThicknessHigh, false).lightnessF());
  for (const ColorRole role : {ColorRole::ThicknessLow, ColorRole::ThicknessMiddle, ColorRole::ThicknessHigh,
                               ColorRole::PrintThin}) {
    CHECK_ROLE(hueDistance(themeColor(ColorRole::ThicknessOver, false), themeColor(role, false)) >= 60.0, role);
  }
  // Symmetry Check's classes (mitcad#3867) tell apart at a glance on either
  // background, the symmetric one apart from the success's green, and each
  // lighter on the dark view background than on the light one.
  for (const bool dark : {false, true}) {
    const ColorRole classes[] = {ColorRole::SymmetrySymmetric, ColorRole::SymmetryAsymmetric,
                                 ColorRole::SymmetryUnique};
    for (std::size_t i = 0; i < 3; ++i) {
      for (std::size_t j = i + 1; j < 3; ++j) {
        CHECK_ROLE(hueDistance(themeColor(classes[i], dark), themeColor(classes[j], dark)) >= 60.0, classes[j]);
      }
      CHECK_ROLE(hueDistance(themeColor(classes[i], dark), green) >= 30.0, classes[i]);
      CHECK_ROLE(themeColor(classes[i], true).lightnessF() > themeColor(classes[i], false).lightnessF(), classes[i]);
    }
  }
  // Simulate's stock compared with the part (mitcad#4262): what is still to
  // cut is not the success's green, and apart from the over-cut's blue and
  // the gouge's crimson, on either background.
  for (const bool dark : {false, true}) {
    const QColor left = themeColor(ColorRole::CamCompareLeft, dark);
    CHECK(hueDistance(left, green) >= 30.0);
    CHECK(hueDistance(left, themeColor(ColorRole::CamCompareOver, dark)) >= 30.0);
    CHECK(hueDistance(left, themeColor(ColorRole::CamCompareGouge, dark)) >= 60.0);
  }
  // Surface Type Analysis' classes (mitcad#5960): the six hues at least 30°
  // apart and from the success's green, the other surfaces' gray, each the
  // same on either background and of a middle lightness.
  {
    const ColorRole classes[] = {ColorRole::SurfaceTypePlanar,   ColorRole::SurfaceTypeCylindrical,
                                 ColorRole::SurfaceTypeConical,  ColorRole::SurfaceTypeSpherical,
                                 ColorRole::SurfaceTypeToroidal, ColorRole::SurfaceTypeSpline};
    for (std::size_t i = 0; i < 6; ++i) {
      for (std::size_t j = i + 1; j < 6; ++j) {
        CHECK_ROLE(hueDistance(themeColor(classes[i], false), themeColor(classes[j], false)) >= 30.0, classes[j]);
      }
      CHECK_ROLE(hueDistance(themeColor(classes[i], false), green) >= 30.0, classes[i]);
      CHECK_ROLE(themeColor(classes[i], false).hsvSaturationF() >= 0.35, classes[i]);
    }
    CHECK(themeColor(ColorRole::SurfaceTypeOther, false).hsvSaturationF() < 0.35);
    for (const ColorRole role : classes) {
      CHECK_ROLE(themeColor(role, true) == themeColor(role, false), role);
      CHECK_ROLE(themeColor(role, false).lightnessF() > 0.3 && themeColor(role, false).lightnessF() < 0.7, role);
    }
  }
}

// The uncut stock's outline (mitcad#2569): at least 3:1 on every view
// background of its tone (the presets' tops and bottoms) and over one or
// two of the stock's see-through faces there (CamStock at a quarter, the
// uncut stock's transparency 0.75); in the stock's own grey, so neither a
// status hue nor the body's edges' colour.
void camStockEdgeTests() {
  const std::vector<QColor> light = {QColor(0xf7, 0xf8, 0xfa), QColor(0xdf, 0xe3, 0xea), QColor(0xfc, 0xfc, 0xff),
                                     QColor(0xde, 0xe3, 0xeb), QColor(0xff, 0xff, 0xff)};
  const std::vector<QColor> dark = {QColor(0x3b, 0x42, 0x4d), QColor(0x1c, 0x20, 0x27)};
  for (const bool tone : {false, true}) {
    const QColor edge = viewColor(ColorRole::CamStockEdge, tone);
    QColor face = viewColor(ColorRole::CamStock, tone);
    face.setAlphaF(0.25f);
    for (const QColor& view : tone ? dark : light) {
      const QColor oneFace = over(face, view);
      const QColor twoFaces = over(face, oneFace);
      check(contrastRatio(edge, view) >= 3.0, "contrastRatio(edge, view) >= 3.0", __LINE__, view.name());
      check(contrastRatio(edge, oneFace) >= 3.0, "contrastRatio(edge, oneFace) >= 3.0", __LINE__, view.name());
      check(contrastRatio(edge, twoFaces) >= 3.0, "contrastRatio(edge, twoFaces) >= 3.0", __LINE__, view.name());
    }
    CHECK(edge.hsvSaturationF() < 0.35);
    CHECK(edge != viewColor(ColorRole::Edge, tone));
  }
}

// The hover (mitcad#3270, GitHub mitcad/Mitcad#1100): told apart from the
// selection's blue and from the sketch's blue curves on any background,
// far in hue from them (the earlier blue hover was 7 degrees from an
// unconstrained curve's), no status hue, and at least 2.6:1 on every view
// background preset (the light presets' tops and bottoms and the dark
// ones'), better than the selection's own blue there.
void hoverTests() {
  const QColor hover = viewColor(ColorRole::Hover, false);
  CHECK(hover.hsvSaturationF() >= 0.5);
  for (const bool dark : {false, true}) {
    for (const ColorRole blue : {ColorRole::Select, ColorRole::SelectLine, ColorRole::SketchFree,
                                 ColorRole::SketchPreview}) {
      CHECK_ROLE(hueDistance(hover, viewColor(blue, dark)) >= 75.0, blue);
    }
  }
  CHECK(hueDistance(hover, themeColor(ColorRole::ErrorBadge, false)) >= 30.0);
  CHECK(hueDistance(hover, themeColor(ColorRole::WarningBadge, false)) >= 30.0);
  CHECK(hueDistance(hover, themeColor(ColorRole::SuccessBadge, false)) >= 30.0);
  const std::vector<QColor> views = {QColor(0xf7, 0xf8, 0xfa), QColor(0xdf, 0xe3, 0xea), QColor(0xfc, 0xfc, 0xff),
                                     QColor(0xde, 0xe3, 0xeb), QColor(0xff, 0xff, 0xff), QColor(0x3b, 0x42, 0x4d),
                                     QColor(0x1c, 0x20, 0x27)};
  for (const QColor& view : views) {
    check(contrastRatio(hover, view) >= 2.6, "contrastRatio(hover, view) >= 2.6", __LINE__, view.name());
  }
}

void addedInputContrastTests() {
  const std::vector<QColor> light = {QColor(0xf7, 0xf8, 0xfa), QColor(0xdf, 0xe3, 0xea), QColor(0xfc, 0xfc, 0xff),
                                     QColor(0xde, 0xe3, 0xeb), QColor(Qt::white)};
  const std::vector<QColor> dark = {QColor(0x3b, 0x42, 0x4d), QColor(0x1c, 0x20, 0x27)};
  for (const bool tone : {false, true}) {
    for (int index = 4; index < kCommandInputPaletteSize; ++index) {
      const QColor input = commandInputColor(index, tone);
      CHECK(hueDistance(input, viewColor(ColorRole::ErrorBadge, tone)) >= 12.0);
      CHECK(hueDistance(input, viewColor(ColorRole::WarningBadge, tone)) >= 12.0);
      CHECK(hueDistance(input, viewColor(ColorRole::SuccessBadge, tone)) >= 25.0);
      CHECK(hueDistance(input, viewColor(ColorRole::Hover, tone)) >= 20.0);
      for (const ColorRole other : {ColorRole::Select, ColorRole::Handle}) {
        const QColor apart = viewColor(other, tone);
        CHECK(std::hypot(std::hypot(input.red() - apart.red(), input.green() - apart.green()),
                         input.blue() - apart.blue()) >= 60.0);
      }
      for (const QColor& view : tone ? dark : light) {
        CHECK(contrastRatio(input, view) >= 3.0);
        CHECK(contrastRatio(readableHoverColor(input.lighter(130), view, viewColor(ColorRole::Hover, tone)), view) >=
              kHoverContrast);
      }
    }
  }
}

// The hidden edges drawn as a Solid Line (mitcad#3313, Preferences ›
// Display › Hidden edge style): at least 3:1 on every view background
// preset of its tone (the presets' tops and bottoms, as above; the paper
// of Wireframe with Hidden Edges lies between them) and, in its light
// value, on the body's faces, which Shaded with Hidden Edges draws it over
// on either background; apart from the body's edges (Edge) in hue and
// colour, and from the selection's blue.
void hiddenEdgeSolidTests() {
  const std::vector<QColor> light = {QColor(0xf7, 0xf8, 0xfa), QColor(0xdf, 0xe3, 0xea), QColor(0xfc, 0xfc, 0xff),
                                     QColor(0xde, 0xe3, 0xeb), QColor(0xff, 0xff, 0xff)};
  const std::vector<QColor> dark = {QColor(0x3b, 0x42, 0x4d), QColor(0x1c, 0x20, 0x27)};
  const QColor faces = viewColor(ColorRole::Body, false);
  CHECK(viewColor(ColorRole::Body, true) == faces);
  for (const bool tone : {false, true}) {
    const QColor solid = viewColor(ColorRole::HiddenEdgeSolid, tone);
    for (const QColor& view : tone ? dark : light) {
      check(contrastRatio(solid, view) >= 3.0, "contrastRatio(solid, view) >= 3.0", __LINE__, view.name());
    }
    const QColor edge = viewColor(ColorRole::Edge, tone);
    CHECK(solid != edge);
    CHECK(solid.hsvSaturationF() >= 0.35 && edge.hsvSaturationF() < 0.2);
    const double apart = std::hypot(std::hypot(solid.red() - edge.red(), solid.green() - edge.green()),
                                     solid.blue() - edge.blue());
    CHECK(apart >= 50.0);
    CHECK(hueDistance(solid, viewColor(ColorRole::Select, tone)) >= 25.0);
    CHECK(hueDistance(solid, viewColor(ColorRole::SelectLine, tone)) >= 25.0);
    CHECK(solid != viewColor(ColorRole::HiddenEdge, tone));
  }
  CHECK(contrastRatio(viewColor(ColorRole::HiddenEdgeSolid, false), faces) >= 3.0);
  // Lighter on the dark paper, darker on the light one.
  CHECK(viewColor(ColorRole::HiddenEdgeSolid, true).lightnessF() >
        viewColor(ColorRole::HiddenEdgeSolid, false).lightnessF());
}

// A translucent colour over an opaque one as the 3D view blends them: in
// linear light, its frame buffer being sRGB (mitcad#6229).
QColor overInView(const QColor& top, const QColor& below) {
  const auto linear = [](double c) { return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4); };
  const auto encoded = [](double c) { return c <= 0.0031308 ? c * 12.92 : 1.055 * std::pow(c, 1.0 / 2.4) - 0.055; };
  const double a = top.alphaF();
  const auto mixed = [&](double upper, double lower) {
    return static_cast<float>(std::clamp(encoded(a * linear(upper) + (1.0 - a) * linear(lower)), 0.0, 1.0));
  };
  return QColor::fromRgbF(mixed(top.redF(), below.redF()), mixed(top.greenF(), below.greenF()),
                          mixed(top.blueF(), below.blueF()));
}

// Show › Unconstrained's halo (mitcad#5804): apart in hue from the
// selection's and the free curves' blues, the hover, the pick role's green
// and the status hues, and saturated; as drawn, its opacity counted
// (mitcad#6229), at least 3:1 on every view background preset (the light
// presets' tops and bottoms with its light value, the dark ones' with its
// dark value) and still apart there from the blues and from the constrained
// curves, the curve's own line readable through it. The contrast holds also
// where the values are blended as they are (a picture painted without the
// view's sRGB frame buffer).
void sketchUnconstrainedTests() {
  for (const bool dark : {false, true}) {
    const QColor halo = viewColor(ColorRole::SketchUnconstrained, dark);
    CHECK(halo.hsvSaturationF() >= 0.5);
    for (const ColorRole blue : {ColorRole::Select, ColorRole::SelectLine, ColorRole::SketchFree,
                                 ColorRole::SketchPreview}) {
      CHECK_ROLE(hueDistance(halo, viewColor(blue, dark)) >= 25.0, blue);
    }
    CHECK(hueDistance(halo, viewColor(ColorRole::Hover, dark)) >= 75.0);
    for (const ColorRole other : {ColorRole::SketchPicked, ColorRole::ErrorBadge, ColorRole::WarningBadge,
                                  ColorRole::SuccessBadge, ColorRole::SketchProjected}) {
      CHECK_ROLE(hueDistance(halo, themeColor(other, dark)) >= 30.0, other);
    }
  }
  // The view background presets (ViewSettings::colors), tops and bottoms.
  const std::vector<QColor> light = {QColor(0xf7, 0xf8, 0xfa), QColor(0xdf, 0xe3, 0xea), QColor(0xfc, 0xfc, 0xff),
                                     QColor(0xde, 0xe3, 0xeb), QColor(0xff, 0xff, 0xff)};
  const std::vector<QColor> dark = {QColor(0x3b, 0x42, 0x4d), QColor(0x1c, 0x20, 0x27)};
  // The blending itself, as measured on the view: the former 65 % #005050
  // over #eceef3 was drawn as #939fa2.
  QColor former(0x00, 0x50, 0x50);
  former.setAlphaF(0.65f);
  const QColor measured = overInView(former, QColor(0xec, 0xee, 0xf3));
  CHECK(std::abs(measured.red() - 0x93) <= 2 && std::abs(measured.green() - 0x9f) <= 2 &&
        std::abs(measured.blue() - 0xa2) <= 2);
  for (const bool tone : {false, true}) {
    const QColor halo = sketchUnconstrainedHighlight(tone);
    CHECK(halo.rgb() == viewColor(ColorRole::SketchUnconstrained, tone).rgb());
    CHECK(halo.alphaF() < 1.0f);
    const QColor freeLine = viewColor(ColorRole::SketchFree, tone);
    for (const QColor& view : tone ? dark : light) {
      const QColor drawn = overInView(halo, view);
      check(contrastRatio(drawn, view) >= 3.0, "contrastRatio(drawn, view) >= 3.0", __LINE__, view.name());
      check(contrastRatio(over(halo, view), view) >= 3.0, "contrastRatio(over(halo, view), view) >= 3.0", __LINE__,
            view.name());
      for (const ColorRole blue : {ColorRole::Select, ColorRole::SelectLine, ColorRole::SketchFree,
                                   ColorRole::SketchPreview}) {
        check(hueDistance(drawn, viewColor(blue, tone)) >= 25.0, "hueDistance(drawn, blue) >= 25.0", __LINE__,
              view.name());
      }
      const QColor constrained = viewColor(ColorRole::SketchFixed, tone);
      check(contrastRatio(drawn, constrained) >= 1.5, "contrastRatio(drawn, constrained) >= 1.5", __LINE__,
            view.name());
      // The free curve's line under the halo stands out from the halo, and
      // from the view more than the halo beside it does.
      const QColor line = overInView(halo, freeLine);
      check(contrastRatio(line, drawn) >= 1.25, "contrastRatio(line, drawn) >= 1.25", __LINE__, view.name());
      check(contrastRatio(line, view) >= 4.5, "contrastRatio(line, view) >= 4.5", __LINE__, view.name());
    }
  }
  // Lighter on a dark view.
  CHECK(viewColor(ColorRole::SketchUnconstrained, true).lightnessF() >
        viewColor(ColorRole::SketchUnconstrained, false).lightnessF());
}

// A direction marker's strokes on the 3D view (mitcad#6564, GitHub
// mitcad/Mitcad#1910: the dark ink on a dark view background): the ink at
// least 3:1 on every view background preset of its tone, tops and bottoms,
// and on its own halo over the darkest and the lightest thing behind it; the
// halo of the other tone, so that it sets the ink off a body as light (or as
// dark) as the ink; the caption's text at least 4.5:1 in its box over any of
// them.
void viewMarkerTests() {
  // The view background presets (ViewSettings::colors), tops and bottoms.
  const std::vector<QColor> light = {QColor(0xf7, 0xf8, 0xfa), QColor(0xdf, 0xe3, 0xea), QColor(0xfc, 0xfc, 0xff),
                                     QColor(0xde, 0xe3, 0xeb), QColor(0xff, 0xff, 0xff)};
  const std::vector<QColor> dark = {QColor(0x3b, 0x42, 0x4d), QColor(0x1c, 0x20, 0x27)};
  for (const bool tone : {false, true}) {
    const QColor ink = pointingMarkerInk(tone);
    const QColor halo = pointingMarkerHalo(tone);
    CHECK(ink == viewColor(ColorRole::ViewMarker, tone));
    CHECK(ink.alpha() == 255);
    CHECK(halo.rgb() == viewColor(ColorRole::ViewMarker, !tone).rgb());
    for (const QColor& view : tone ? dark : light) {
      check(contrastRatio(ink, view) >= 3.0, "contrastRatio(ink, view) >= 3.0", __LINE__, view.name());
      check(contrastRatio(viewColor(ColorRole::ViewInk, false), over(markerBoxFill(), view)) >= 4.5,
            "contrastRatio(ViewInk, over(markerBoxFill(), view)) >= 4.5", __LINE__, view.name());
    }
    for (const QColor& behind : {QColor(0x00, 0x00, 0x00), QColor(0xff, 0xff, 0xff), viewColor(ColorRole::Body, tone)}) {
      check(contrastRatio(ink, over(halo, behind)) >= 3.0, "contrastRatio(ink, over(halo, behind)) >= 3.0", __LINE__,
            behind.name());
    }
  }
}

// Results' other palettes (mitcad#6728). Traffic Palette uses the status
// hues on purpose, a scale the user chose with its legend beside it, and so
// neither is among reservedHueTests' palettes; its colors run from green to
// red, each apart from the next. Thermal grows lighter at every step.
void simulationScaleTests() {
  for (const bool dark : {false, true}) {
    const QColor green = viewColor(ColorRole::SimulationGreen, dark);
    const QColor yellow = viewColor(ColorRole::SimulationYellow, dark);
    const QColor orange = viewColor(ColorRole::SimulationOrange, dark);
    const QColor red = viewColor(ColorRole::SimulationRed, dark);
    CHECK(green.hsvHueF() > yellow.hsvHueF() && yellow.hsvHueF() > orange.hsvHueF() &&
          orange.hsvHueF() > red.hsvHueF());
    CHECK(hueDistance(green, yellow) >= 15.0);
    CHECK(hueDistance(yellow, orange) >= 15.0);
    CHECK(hueDistance(orange, red) >= 15.0);
    const ColorRole thermal[] = {ColorRole::SimulationThermal0, ColorRole::SimulationThermal1,
                                 ColorRole::SimulationThermal2, ColorRole::SimulationThermal3,
                                 ColorRole::SimulationThermal4};
    const QColor black(0, 0, 0);
    for (std::size_t k = 0; k + 1 < std::size(thermal); ++k) {
      CHECK_ROLE(contrastRatio(viewColor(thermal[k + 1], dark), black) >
                     1.2 * contrastRatio(viewColor(thermal[k], dark), black),
                 thermal[k]);
    }
    // Rainbow Palette's hues run from blue down to red; Purple to Yellow
    // Palette grows lighter as Thermal does (mitcad#7830).
    const ColorRole rainbow[] = {ColorRole::SimulationRainbow0, ColorRole::SimulationRainbow1,
                                 ColorRole::SimulationRainbow2, ColorRole::SimulationRainbow3,
                                 ColorRole::SimulationRainbow4};
    const ColorRole viridis[] = {ColorRole::SimulationViridis0, ColorRole::SimulationViridis1,
                                 ColorRole::SimulationViridis2, ColorRole::SimulationViridis3,
                                 ColorRole::SimulationViridis4};
    for (std::size_t k = 0; k + 1 < std::size(rainbow); ++k) {
      CHECK_ROLE(viewColor(rainbow[k], dark).hsvHueF() > viewColor(rainbow[k + 1], dark).hsvHueF() &&
                     hueDistance(viewColor(rainbow[k], dark), viewColor(rainbow[k + 1], dark)) >= 30.0,
                 rainbow[k]);
      CHECK_ROLE(contrastRatio(viewColor(viridis[k + 1], dark), black) >
                     1.2 * contrastRatio(viewColor(viridis[k], dark), black),
                 viridis[k]);
    }
  }
}

} // namespace

int colorRoleTests() {
  failures = 0;
  simulationScaleTests();
  tableTests();
  commandPaletteTests();
  contrastTests();
  hiddenRowTests();
  hiddenDockedRowTests();
  boostTintTests();
  discordPillTests();
  formulaSyntaxTests();
  reservedHueTests();
  camStockEdgeTests();
  hoverTests();
  addedInputContrastTests();
  hiddenEdgeSolidTests();
  sketchUnconstrainedTests();
  viewMarkerTests();
  return failures;
}
MITCAD_UNIT_TEST(colorRoleTests);
