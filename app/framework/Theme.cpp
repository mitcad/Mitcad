// SPDX-License-Identifier: MIT
#include "Theme.hpp"

#include "ChromeStyle.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <optional>
#include <vector>

#include <QAbstractScrollArea>
#include <QEvent>
#include <QFont>
#include <QObject>
#include <QPointer>
#include <QRegularExpression>
#include <QSize>
#include <QStyleHints>
#include <QTimer>
#include <QToolButton>
#include <QVariant>
#include <QWidget>

namespace mitcad {
namespace {

// Re-applies a widget's themed style sheet when the palette changes. It is a
// child of the widget, so it goes with it. Applying a sheet changes the
// widget's palette too, but a sheet that is already in force is not set
// again, so that does not go round. Qt does not pass a parent's palette
// change on to a child with a style sheet of its own (mitcad#961: a badge
// stayed the light theme's dark red on a dark window), so the sheet is
// also checked when the widget shows and paints, and set again after the
// paint when it is stale. A scroll area (the command panel's message, a
// QTextEdit) paints in its viewport, not itself: the viewport's paints are
// watched too. And as neither event need reach a widget with a sheet of its
// own when the colour scheme switches (mitcad#1152: the command panel's
// error box kept the light theme's colours after a switch to the dark one
// in the Floating layout on Windows, where the new palette reaches the
// widgets only after the switch is announced, and a window that is not
// exposed, as in the build VM's tests, paints nothing), the parent's
// palette changes are watched too (the parent has no sheet of its own that
// keeps its palette), and the sheet is also checked after each switch of
// the colour scheme.
class ThemeWatcher : public QObject {
public:
  explicit ThemeWatcher(QWidget* widget) : QObject(widget), m_widget(widget) {
    widget->installEventFilter(this);
    if (auto* area = qobject_cast<QAbstractScrollArea*>(widget)) {
      m_viewport = area->viewport();
      m_viewport->installEventFilter(this);
    }
    watchParent();
    connect(QGuiApplication::styleHints(), &QStyleHints::colorSchemeChanged, this, [this] { refresh(); });
  }

  void setFormat(const QString& format, ColorRole role, std::optional<ColorRole> second) {
    m_format = format;
    m_role = role;
    m_second = second;
    m_applied.reset();
    apply();
  }

  bool eventFilter(QObject* watched, QEvent* event) override {
    if (watched == m_parent.data() && watched != m_widget) {
      if (event->type() == QEvent::PaletteChange) {
        refresh();
      }
      return false;
    }
    if (watched != m_widget && (watched != m_viewport || event->type() != QEvent::Paint)) {
      return false;
    }
    switch (event->type()) {
    case QEvent::ApplicationPaletteChange:
    case QEvent::PaletteChange:
    case QEvent::ParentChange:
      watchParent();
      apply();
      break;
    case QEvent::Show:
      apply();
      break;
    case QEvent::Paint:
      if (m_applied.has_value() && *m_applied != sheet()) {
        refresh();
      }
      break;
    default:
      break;
    }
    return false;
  }

private:
  void watchParent() {
    QWidget* parent = m_widget->parentWidget();
    if (parent == m_parent.data()) {
      return;
    }
    if (m_parent != nullptr) {
      m_parent->removeEventFilter(this);
    }
    m_parent = parent;
    if (parent != nullptr) {
      parent->installEventFilter(this);
    }
  }

  // The format with the colour for what the widget sits on (mitcad#961): a
  // dark card or window may be on an application palette that is light.
  // The first ancestor with an opaque background (the widget's own sheet
  // does not change theirs), else the application's.
  QString sheet() const {
    if (!m_format.contains(QLatin1String("%1"))) {
      return m_format;
    }
    const QPalette palette = surfacePalette(m_widget->parentWidget());
    // A second role where it says %2 (mitcad#1152): a box's fill follows
    // the palette with its text, not only the text on the old fill.
    if (m_second.has_value() && m_format.contains(QLatin1String("%2"))) {
      return m_format.arg(themeColor(m_role, palette).name(), themeColor(*m_second, palette).name());
    }
    return m_format.arg(themeColor(m_role, palette).name());
  }

  void apply() {
    const QString wanted = sheet();
    if (!m_applied.has_value() || *m_applied != wanted) {
      m_applied = wanted;
      m_widget->setStyleSheet(wanted);
    }
  }

  // The sheet set again a moment later (after a paint, or after the colour
  // scheme's palette has reached the widgets), and painted.
  void refresh() {
    if (m_pending) {
      return;
    }
    m_pending = true;
    QTimer::singleShot(0, this, [this] {
      m_pending = false;
      apply();
      m_widget->update();
      if (m_viewport != nullptr) {
        m_viewport->update();
      }
    });
  }

  QWidget* m_widget;
  QString m_format;
  ColorRole m_role = ColorRole::ErrorText;
  std::optional<ColorRole> m_second; // the colour where the format says %2
  QPointer<QWidget> m_viewport; // a scroll area's, where it paints
  QPointer<QWidget> m_parent; // whose palette changes are watched
  bool m_pending = false; // a stale sheet seen in a paint, set again after it
  std::optional<QString> m_applied;
};

void setThemedStyleSheet(QWidget* widget, const QString& format, ColorRole role,
                         std::optional<ColorRole> second = std::nullopt) {
  if (widget == nullptr) {
    return;
  }
  ThemeWatcher* watcher = nullptr;
  for (QObject* child : widget->children()) {
    if (auto* found = dynamic_cast<ThemeWatcher*>(child)) {
      watcher = found;
      break;
    }
  }
  if (watcher == nullptr) {
    watcher = new ThemeWatcher(widget);
  }
  watcher->setFormat(format, role, second);
  // The state, not the colour, for presenters without style sheets.
  static const QRegularExpression textColour(QStringLiteral("(^|[\\s;{])color\\s*:\\s*%1"));
  const bool status = role == ColorRole::ErrorText || role == ColorRole::WarningText;
  const QVariant tone =
      status && textColour.match(format).hasMatch()
          ? QVariant(role == ColorRole::WarningText ? QStringLiteral("warning") : QStringLiteral("error"))
          : QVariant();
  if (widget->property(kSemanticTextToneProperty) != tone) {
    widget->setProperty(kSemanticTextToneProperty, tone);
  }
}

} // namespace

namespace {

// The role table (mitcad#1041). Values are sRGB, except those written with
// linear(): the 3D view's own colors, given in OCCT's linear RGB as they
// always were and converted here, so that they show as before.
QColor hex(unsigned rgb, int alpha = 255) {
  return QColor(static_cast<int>((rgb >> 16) & 0xff), static_cast<int>((rgb >> 8) & 0xff),
                static_cast<int>(rgb & 0xff), alpha);
}

double encode(double value) {
  return value <= 0.0031308 ? 12.92 * value : 1.055 * std::pow(value, 1.0 / 2.4) - 0.055;
}

QColor linear(double r, double g, double b) {
  return QColor::fromRgbF(static_cast<float>(encode(r)), static_cast<float>(encode(g)),
                          static_cast<float>(encode(b)));
}

struct RoleEntry {
  ColorRole role;
  const char* name;
  QColor light;
  QColor dark;
  ColorUse use;
  ColorRole partner;
};

#define MITCAD_ROLE(name, light, dark, use, partner)                                                           \
  RoleEntry { ColorRole::name, #name, light, dark, ColorUse::use, ColorRole::partner }
#define MITCAD_SAME(name, value, use) MITCAD_ROLE(name, value, value, use, name)

const std::vector<RoleEntry>& roleTable() {
  static const std::vector<RoleEntry> table = {
      // Status: the levels of mitcad#1040. Text at least 4.5:1 on the light
      // and dark windows and on the Floating card (#464748, mitcad#961);
      // the warning's hue is yellow (mitcad#852 C2): its text the darkest
      // yellow that reads on a light window.
      MITCAD_ROLE(ErrorText, hex(0xb00020), hex(0xff9c9c), Text, ErrorText),
      MITCAD_ROLE(ErrorBorder, hex(0xd02020), hex(0xff5a5a), Indicator, ErrorBorder),
      MITCAD_ROLE(ErrorFill, hex(0xfbe3e3), hex(0x4a2025), Fill, Text),
      MITCAD_ROLE(ErrorBadge, hex(0xd32f2f), hex(0xd32f2f), Badge, BadgeMark),
      MITCAD_SAME(BadgeMark, hex(0xffffff), View),
      MITCAD_ROLE(WarningText, hex(0x8a5a00), hex(0xe6b450), Text, WarningText),
      MITCAD_ROLE(WarningBorder, hex(0xa87d00), hex(0xf2c230), Indicator, WarningBorder),
      MITCAD_ROLE(WarningFill, hex(0xfff1c8), hex(0x4a3a14), Fill, Text),
      MITCAD_ROLE(WarningBadge, hex(0xf5c400), hex(0xf5c400), Badge, WarningMark),
      MITCAD_SAME(WarningMark, hex(0x2a2000), View),
      MITCAD_ROLE(SuccessText, hex(0x16702f), hex(0x6ccf86), Text, SuccessText),
      MITCAD_ROLE(SuccessBadge, hex(0x1a7f37), hex(0x1a7f37), Badge, BadgeMark),
      MITCAD_ROLE(InfoText, hex(0x4c525c), hex(0xb4b8be), Text, InfoText),
      MITCAD_ROLE(InfoBadge, hex(0x1a6ee0), hex(0x1a6ee0), Badge, BadgeMark),
      // Interaction. The 3D view's selection is one fixed blue (C3); the
      // chrome's follows the system's accent on macOS (accentColor).
      MITCAD_ROLE(Action, hex(0x1a6ee0), hex(0x5aa2ff), Indicator, Action),
      MITCAD_SAME(Select, hex(0x1f7aff), View),
      // About 4.6:1 against the dark background, where the plain blue has
      // about 2.6:1 (mitcad#957).
      MITCAD_ROLE(SelectLine, hex(0x1f7aff), hex(0x66b2ff), View, SelectLine),
      // Magenta, not a blue (mitcad#3270, GitHub mitcad/Mitcad#1100): the
      // earlier #2f9bff could hardly be told from an unconstrained sketch
      // curve's blue. At least 80 degrees of hue from the selection's and
      // the sketch's blues and at least 2.6:1 on every view background
      // preset (unit test color_roles); Preferences › Display › Hover
      // color overrides it in the view and sketch mode.
      MITCAD_SAME(Hover, hex(0xe040e0), View),
      MITCAD_ROLE(HoverFill, hex(0xe9f1fc), hex(0x343c48), Fill, Text),
      MITCAD_ROLE(SearchMatch, hex(0x00838f), hex(0x4dd0e1), Indicator, SearchMatch),
      MITCAD_ROLE(DropAllowed, hex(0x1a7f37), hex(0x6ccf86), Indicator, DropAllowed),
      MITCAD_ROLE(DropRefused, hex(0xd02020), hex(0xff5a5a), Indicator, DropRefused),
      // Neutral: the Docked chrome's tokens (WindowColors), Floating's too.
      MITCAD_ROLE(Window, hex(0xe4e7ec), hex(0x141518), View, Window),
      MITCAD_ROLE(Surface, hex(0xf8f9fb), hex(0x1f2024), View, Surface),
      MITCAD_ROLE(Raised, hex(0xe9ecf1), hex(0x2a2c31), View, Raised),
      MITCAD_ROLE(Text, hex(0x1d2026), hex(0xe6e8ec), Text, Text),
      MITCAD_ROLE(TextSecondary, hex(0x4c525c), hex(0xb4b8be), Text, TextSecondary),
      // A hidden Browser row's name (mitcad#1101): dimmed, yet at least
      // 4.5:1 also on a Floating row's card, the window's colour at 80%
      // over the view, which over a white view is about #5b5b5b on a dark
      // theme (the secondary grey #b4b8be read 3.4:1 there); still about
      // 1.2:1 dimmer than Text.
      MITCAD_ROLE(TextHidden, hex(0x4c525c), hex(0xd0d4da), Text, TextHidden),
      MITCAD_ROLE(TitleText, hex(0x5f6670), hex(0x9098a3), Text, TitleText),
      MITCAD_ROLE(Line, hex(0x000000, 22), hex(0xffffff, 18), View, Line),
      MITCAD_ROLE(AccentText, hex(0xffffff), hex(0x0b1220), View, AccentText),
      MITCAD_ROLE(TimelineMarker, hex(0x2b3a4a), hex(0xc8d0da), Indicator, TimelineMarker),
      MITCAD_SAME(GroupBand, hex(0x7d8c9e), View),
      MITCAD_SAME(ViewInk, hex(0x2b3a4a), View),
      // The frame of every popup (drop-down lists, menus, completers) under
      // Qt's portable style (mitcad#2081, IconSizeStyle): at least 3:1 on
      // the light and dark chrome's surfaces, so that an open list stands
      // apart from the panel under it, where the style's own frame (the
      // window's colour darkened) has about 1.2:1 on a dark theme.
      MITCAD_ROLE(PopupBorder, hex(0x7c828b), hex(0x707580), Indicator, PopupBorder),
      // Object states.
      MITCAD_ROLE(BoundText, hex(0x174ea6), hex(0xd6e4ff), Text, BoundText),
      MITCAD_ROLE(BoundFill, hex(0xdce8fb), hex(0x1e3a66), Fill, BoundText),
      // Command feedback in the 3D view: the four inputs, one table for Qt
      // and AppKit.
      MITCAD_SAME(Input1, hex(0x1f7aff), View),
      MITCAD_SAME(Input2, hex(0xff8c00), View),
      MITCAD_SAME(Input3, hex(0x2ca02c), View),
      MITCAD_SAME(Input4, hex(0x9b30ff), View),
      MITCAD_SAME(PreviewAdd, linear(0.30, 0.55, 0.95), View),
      MITCAD_SAME(PreviewRemove, linear(0.90, 0.20, 0.15), View),
      MITCAD_ROLE(PreviewFailed, hex(0xd02020), hex(0xff5a5a), View, PreviewFailed),
      MITCAD_SAME(PreviewTarget, hex(0x00a6b4), View),
      MITCAD_SAME(ExtendedTool, hex(0xff8c00), View),
      MITCAD_ROLE(Interference, hex(0xd02020), hex(0xff5a5a), View, Interference),
      MITCAD_SAME(Handle, hex(0xe07b1a), View),
      MITCAD_SAME(Provisional, linear(0.95, 0.62, 0.12), View),
      MITCAD_SAME(ProvisionalEdge, linear(0.80, 0.42, 0.02), View),
      MITCAD_SAME(FeatureFaces, hex(0xf5a524), View),
      MITCAD_SAME(FeatureFacesHover, hex(0xffcf86), View),
      // White over the handle's dark halo: no axis' hue, no status hue and
      // not the selection's blue, which the Z axis' is close to (mitcad#1707).
      MITCAD_SAME(HandleActive, hex(0xffffff), View),
      // The 3D view's own objects.
      MITCAD_SAME(Body, linear(0.70, 0.74, 0.80), View),
      MITCAD_SAME(Edge, linear(0.12, 0.13, 0.15), View),
      MITCAD_SAME(HiddenEdge, linear(0.45, 0.48, 0.54), View),
      MITCAD_SAME(Thread, linear(0.30, 0.33, 0.40), View),
      MITCAD_SAME(BuildVolume, linear(0.25, 0.45, 0.75), View),
      MITCAD_SAME(PrintBed, hex(0x2eb872), View),
      MITCAD_SAME(SectionCap, hex(0xf29e1a), View),
      MITCAD_SAME(DatumPlane, linear(0.95, 0.70, 0.35), View),
      MITCAD_SAME(DatumAxis, linear(0.85, 0.45, 0.10), View),
      MITCAD_SAME(ProfileFill, linear(0.55, 0.70, 0.95), View),
      // Sketch: one value for the 3D view and the overlay.
      MITCAD_SAME(SketchFree, linear(0.10, 0.35, 0.85), View),
      MITCAD_ROLE(SketchFixed, linear(0.08, 0.09, 0.11), linear(0.88, 0.90, 0.94), View, SketchFixed),
      MITCAD_ROLE(SketchCenterline, linear(0.25, 0.30, 0.40), linear(0.60, 0.66, 0.76), View, SketchCenterline),
      MITCAD_SAME(SketchConstruction, linear(0.85, 0.50, 0.10), View),
      MITCAD_SAME(SketchProjected, linear(0.55, 0.20, 0.70), View),
      MITCAD_ROLE(SketchInactive, hex(0xd63c8f), hex(0xf29cc8), View, SketchInactive),
      MITCAD_SAME(SketchInactiveFill, hex(0xfde4f1, 0xe6), View),
      MITCAD_ROLE(SketchDriven, hex(0x707680), hex(0xa0a8b4), View, SketchDriven),
      MITCAD_ROLE(SketchDimension, hex(0x2a303a), hex(0xd8dee8), View, SketchDimension),
      // The sketch's axes in the overlay as the origin's axes in the view.
      MITCAD_SAME(SketchAxis, linear(0.85, 0.45, 0.10), View),
      MITCAD_SAME(SketchPicked, hex(0x2ca02c), View),
      MITCAD_SAME(SketchPreview, hex(0x266ee8), View),
      MITCAD_SAME(SketchGuide, hex(0x808896), View),
      MITCAD_SAME(SketchTrim, hex(0xe03020), View),
      MITCAD_ROLE(SketchHalo, QColor::fromRgbF(0.98f, 0.98f, 0.99f), QColor::fromRgbF(0.13f, 0.14f, 0.16f), View,
                  SketchHalo),
      // Domain palettes. The components' without a red or an olive, which
      // read as an error and a warning (mitcad#852 C4).
      MITCAD_SAME(Component0, hex(0xe0892a), View),
      MITCAD_SAME(Component1, hex(0x3aa35b), View),
      MITCAD_SAME(Component2, hex(0x8e5bd0), View),
      MITCAD_SAME(Component3, hex(0x2aa7a7), View),
      MITCAD_SAME(Component4, hex(0x5560c8), View),
      MITCAD_SAME(Component5, hex(0x8d6e63), View),
      MITCAD_SAME(Component6, hex(0xc45a9a), View),
      MITCAD_SAME(Component7, hex(0x3d8bd9), View),
      MITCAD_SAME(AxisX, hex(0xe84f4f), View),
      MITCAD_SAME(AxisY, hex(0x4cb05e), View),
      MITCAD_SAME(AxisZ, hex(0x3f8cff), View),
      MITCAD_SAME(JointA, hex(0xf28c28), View),
      MITCAD_SAME(JointB, hex(0x2ab57d), View),
      MITCAD_SAME(JointOrigin, hex(0x17a2b8), View),
      // Print Analysis' categories, violet, magenta and teal, by the view's
      // background.
      MITCAD_ROLE(PrintOverhang, hex(0x7e3fd0), hex(0xb48cff), View, PrintOverhang),
      MITCAD_ROLE(PrintThin, hex(0xc2188b), hex(0xff6ec7), View, PrintThin),
      // Narrow gaps between bodies printed in place (mitcad#1519): teal,
      // apart from the other two and from the status hues.
      MITCAD_ROLE(PrintGap, hex(0x00897b), hex(0x4dd0c0), View, PrintGap),
      // Rule blocks: category hues no status uses, each at least 4.5:1
      // under white text, the same on both themes.
      MITCAD_ROLE(RuleFrame, hex(0x7b55bd), hex(0x7b55bd), Badge, RuleText),
      MITCAD_ROLE(RuleName, hex(0x23766f), hex(0x23766f), Badge, RuleText),
      MITCAD_ROLE(RuleLiteral, hex(0x904a7c), hex(0x904a7c), Badge, RuleText),
      MITCAD_ROLE(RuleFormula, hex(0x69707a), hex(0x69707a), Badge, RuleText),
      MITCAD_ROLE(RuleLogic, hex(0x3d6bc2), hex(0x3d6bc2), Badge, RuleText),
      MITCAD_ROLE(RuleAction, hex(0x8b4f3a), hex(0x8b4f3a), Badge, RuleText),
      MITCAD_SAME(RuleText, hex(0xffffff), View),
      // Simulate's stock (mitcad#1013): a grey stock (nothing left over the
      // part reads as the stock), the material left from teal to violet,
      // a cut into the part pink; none of the status hues.
      MITCAD_ROLE(CamStock, hex(0xb0aaa2), hex(0x8c877f), View, CamStock),
      MITCAD_ROLE(CamLeftThin, hex(0x4fb3bf), hex(0x6fd0db), View, CamLeftThin),
      MITCAD_ROLE(CamLeftThick, hex(0x5e35b1), hex(0x9575cd), View, CamLeftThick),
      MITCAD_ROLE(CamGouge, hex(0xb3123a), hex(0xd62d55), View, CamGouge),
      // The stock compared with the part (mitcad#4262): teal still to cut
      // (at least 30° in hue from the success's green, as Symmetry
      // Check's teal), deep crimson a gouge (red is always trouble; 12° off
      // the error badge's red, as the domain colours keep), blue over-cut
      // within what was allowed, a pale grey not judged; within tolerance
      // the stock's own material colour.
      MITCAD_ROLE(CamCompareLeft, hex(0x26a69a), hex(0x4db6ac), View, CamCompareLeft),
      MITCAD_ROLE(CamCompareOver, hex(0x7fb3e0), hex(0x6a9fcc), View, CamCompareOver),
      MITCAD_ROLE(CamCompareGouge, hex(0xb3123a), hex(0xd62d55), View, CamCompareGouge),
      MITCAD_ROLE(CamCompareNotJudged, hex(0xececec), hex(0x5a5a5a), View, CamCompareNotJudged),
      // The stock in its Stock Material's colour (S6-4), lit as metal or
      // plastic or wood by the overlay; greys and soft tans, none of the
      // status hues.
      MITCAD_ROLE(CamStockAluminium, hex(0xc9ccd0), hex(0xb4b8bd), View, CamStockAluminium),
      MITCAD_ROLE(CamStockSteel, hex(0x8e9297), hex(0x7d8186), View, CamStockSteel),
      MITCAD_ROLE(CamStockStainless, hex(0xa9afb6), hex(0x979ea6), View, CamStockStainless),
      MITCAD_ROLE(CamStockPlastic, hex(0xe8e6e1), hex(0xd6d3cc), View, CamStockPlastic),
      MITCAD_ROLE(CamStockWood, hex(0xc8a47a), hex(0xb08d64), View, CamStockWood),
      MITCAD_ROLE(CamStockBrass, hex(0xc2ad80), hex(0xad9a72), View, CamStockBrass),
      MITCAD_ROLE(CamStockCopper, hex(0xc07a52), hex(0xa86846), View, CamStockCopper),
      // Draft Analysis' classes (mitcad#2166): apricot where a face needs
      // more draft, blue towards the pull, violet against it; none of the
      // status hues, each far in hue from the others. In steps of lightness
      // (mitcad#6673: L* about 85, 74 and 65) that hold in the shade too,
      // all lighter than the body's edges drawn over them. The same on
      // either background: the edges outline them there, and the panel's
      // swatches are the view's.
      MITCAD_SAME(DraftPositive, hex(0x5fc0f5), View),
      MITCAD_SAME(DraftUnder, hex(0xffcb90), View),
      MITCAD_SAME(DraftNegative, hex(0xb08cee), View),
      // Point Cloud Deviation's diverging scale (mitcad#2240): blue inside
      // the material, a neutral grey within tolerance, magenta outside;
      // none of the status hues, the two ends far apart in hue.
      MITCAD_ROLE(DeviationInside, hex(0x2166ac), hex(0x6baed6), View, DeviationInside),
      MITCAD_ROLE(DeviationNeutral, hex(0xa0a0a0), hex(0xbdbdbd), View, DeviationNeutral),
      MITCAD_ROLE(DeviationOutside, hex(0xc51b7d), hex(0xe77fc0), View, DeviationOutside),
      // The points a deviation did not measure (mitcad#2265): a grey
      // between the neutral one and the view's background, so the whole
      // cloud stays in sight without reading as within tolerance.
      MITCAD_ROLE(DeviationUnmeasured, hex(0xcfcfcf), hex(0x6e6e6e), View, DeviationUnmeasured),
      // Surface quality analyses (mitcad#2517): a Zebra's near black and
      // near white stripes; a Curvature Map's blue hollow, grey flat and
      // magenta bulging ends, none of the status hues, far apart in hue;
      // dark blue iso curves over the faces; the studio picture's pale sky,
      // dark floor and white lights. The same on either background: the
      // colors are baked into the vertices and the picture.
      MITCAD_SAME(ZebraDark, hex(0x1d2126), View),
      MITCAD_SAME(ZebraLight, hex(0xf3f5f8), View),
      MITCAD_SAME(CurvatureConcave, hex(0x3366b3), View),
      MITCAD_SAME(CurvatureFlat, hex(0xb0b4ba), View),
      MITCAD_SAME(CurvatureConvex, hex(0xc2408f), View),
      MITCAD_SAME(Isocurve, hex(0x1b2a4a), View),
      MITCAD_SAME(EnvironmentSky, hex(0xc9d8ea), View),
      MITCAD_SAME(EnvironmentFloor, hex(0x3a3f46), View),
      MITCAD_SAME(EnvironmentLight, hex(0xffffff), View),
      // The Boost development pill (mitcad#1990): an outline and a rocket in
      // a warm pink, the label in the window's text; it fills with a
      // translucent tint of the pink only under the pointer. At least 3:1
      // on the windows as an indicator; lighter on a dark theme; off the
      // error's red.
      MITCAD_ROLE(Support, hex(0xd81b60), hex(0xf06292), Indicator, Support),
      // The Discord pill (mitcad#2159): Discord's own blurple (#5865F2) on
      // both themes, its logo mark and × in white, 4.6:1 on it.
      MITCAD_ROLE(DiscordFill, hex(0x5865f2), hex(0x5865f2), Badge, DiscordMark),
      MITCAD_SAME(DiscordMark, hex(0xffffff), View),
      // The formula editor's tokens (mitcad#2179): texts on the fields
      // (the window's colour) and on the two fills below, none of them a
      // status hue; the fills under the window's text.
      MITCAD_ROLE(FormulaName, hex(0x0a559f), hex(0x86bdff), Text, FormulaName),
      MITCAD_ROLE(FormulaFunction, hex(0x6238b5), hex(0xc9b1ff), Text, FormulaFunction),
      MITCAD_ROLE(FormulaKeyword, hex(0x961e74), hex(0xf59ad9), Text, FormulaKeyword),
      MITCAD_ROLE(FormulaNumber, hex(0x00636c), hex(0x4fd1d9), Text, FormulaNumber),
      MITCAD_ROLE(FormulaUnit, hex(0x87420e), hex(0xf2a96a), Text, FormulaUnit),
      MITCAD_ROLE(FormulaOperator, hex(0x505664), hex(0xb0b6c0), Text, FormulaOperator),
      MITCAD_ROLE(FormulaString, hex(0x505d00), hex(0xc8d46a), Text, FormulaString),
      MITCAD_ROLE(FormulaLine, hex(0xdde3ec), hex(0x23272e), Fill, Text),
      MITCAD_ROLE(FormulaBracket, hex(0xd3e2f7), hex(0x2b3b55), Fill, Text),
      // Continuity Analysis' classes (mitcad#2521): magenta where the faces
      // do not touch, violet G0, blue G1, teal G2, by the view's
      // background; none of the status hues, each far in hue from the next.
      MITCAD_ROLE(ContinuityNone, hex(0xb5179e), hex(0xe27ad3), View, ContinuityNone),
      MITCAD_ROLE(ContinuityG0, hex(0x7b4fd0), hex(0xb398f2), View, ContinuityG0),
      MITCAD_ROLE(ContinuityG1, hex(0x2166ac), hex(0x6b9be0), View, ContinuityG1),
      MITCAD_ROLE(ContinuityG2, hex(0x00897b), hex(0x4dd0c0), View, ContinuityG2),
      // The uncut stock's outline (mitcad#2569): the stock's own warm grey,
      // darker on a light background and lighter on a dark one, at least
      // 3:1 on every view background and over two of the stock's
      // see-through faces (HiddenEdge's one grey-blue read 1.2:1 to 2:1 on
      // the light ones).
      MITCAD_ROLE(CamStockEdge, hex(0x5c5650), hex(0xc8c2b9), View, CamStockEdge),
      // A preview's pieces and the parts that join them (mitcad#2691): the
      // pieces alternate the preview's light blue with a dark blue, far
      // apart in lightness (a violet of the same lightness read as the same
      // blue once see-through), so that two pieces side by side differ at a
      // glance; a joining part is a deep magenta, apart from both, from the
      // handles' orange and from the status hues.
      MITCAD_SAME(PreviewPiece, hex(0x2f4fa8), View),
      MITCAD_SAME(PreviewPart, hex(0xc04fd0), View),
      // Thickness Analysis (mitcad#2639): a sequential scale darkening from
      // a light teal through blue to indigo, and an orange for the walls
      // over the maximum; none of the status hues, and away from PrintThin's
      // magenta, which marks the walls under the minimum. The same on either
      // background: the colors are baked into the drawn vertices.
      MITCAD_SAME(ThicknessLow, hex(0x74d3b0), View),
      MITCAD_SAME(ThicknessMiddle, hex(0x3f8fd2), View),
      MITCAD_SAME(ThicknessHigh, hex(0x2e2a8c), View),
      MITCAD_SAME(ThicknessOver, hex(0xe8740c), View),
      // The frame of the text fields, spin boxes and text edits and the ring
      // of the check boxes and radio buttons under Qt's portable style
      // (mitcad#2727, IconSizeStyle): the style's own (the window's colour
      // darkened) read about 1.1:1 on a dark window and 2:1 on a light one.
      MITCAD_ROLE(FieldBorder, hex(0x6b717a), hex(0x80858f), Indicator, FieldBorder),
      // Simulation results (mitcad#1335): a continuous scale from blue
      // (lowest) through teal to violet (highest), with its legend; none of
      // the status hues, so a high stress never reads as an error.
      MITCAD_ROLE(SimulationLow, hex(0x2b4fa8), hex(0x6f8fe0), View, SimulationLow),
      MITCAD_ROLE(SimulationMid, hex(0x2aa7a7), hex(0x4fc9c9), View, SimulationMid),
      MITCAD_ROLE(SimulationHigh, hex(0x8e24aa), hex(0xce6fdd), View, SimulationHigh),
      // The hidden edges drawn as a Solid Line (mitcad#3313): a muted
      // indigo, a hint of the body's blue-grey edges yet apart from them in
      // hue, at least 3:1 on the body's faces and the light view
      // backgrounds; its light value over the faces of Shaded with Hidden
      // Edges whatever the background (the faces are light), its dark value
      // on the dark paper of Wireframe with Hidden Edges.
      MITCAD_ROLE(HiddenEdgeSolid, hex(0x5f58a8), hex(0x9f95ea), View, HiddenEdgeSolid),
      // The designs' tag colors (mitcad#3634): teal, orange, violet, sea
      // green, magenta, indigo, brown and orchid, in the order designs take
      // them, far apart in hue one after another; away from the error's red
      // and the warning's yellow and from the accent's blue (the chosen
      // tab's block), darker on a light theme and lighter on a dark one, at
      // least 3:1 on the chrome's surfaces. Each is named beside its swatch
      // (Tab Color) and the design's name stands beside it everywhere.
      MITCAD_ROLE(DesignTag0, hex(0x158993), hex(0x19a4b0), Indicator, DesignTag0),
      MITCAD_ROLE(DesignTag1, hex(0xc16310), hex(0xe77613), Indicator, DesignTag1),
      MITCAD_ROLE(DesignTag2, hex(0x7a33cc), hex(0xad81df), Indicator, DesignTag2),
      MITCAD_ROLE(DesignTag3, hex(0x198d66), hex(0x1ea97b), Indicator, DesignTag3),
      MITCAD_ROLE(DesignTag4, hex(0xd22da1), hex(0xdf6abc), Indicator, DesignTag4),
      MITCAD_ROLE(DesignTag5, hex(0x3939c6), hex(0x8c8cde), Indicator, DesignTag5),
      MITCAD_ROLE(DesignTag6, hex(0xb56a4a), hex(0xc3866c), Indicator, DesignTag6),
      MITCAD_ROLE(DesignTag7, hex(0xb339c6), hex(0xca75d7), Indicator, DesignTag7),
      // Symmetry Check's classes (mitcad#3867): teal where a face's mirror
      // image lies on the body everywhere, violet where only in part,
      // raspberry where nowhere; none of the status hues (the teal at least
      // 30° from the success's green), each at least 60° in hue from the
      // others, lighter on a dark view background.
      MITCAD_ROLE(SymmetrySymmetric, hex(0x128c7e), hex(0x4ccbbd), View, SymmetrySymmetric),
      MITCAD_ROLE(SymmetryAsymmetric, hex(0x7b4fd0), hex(0xb398f2), View, SymmetryAsymmetric),
      MITCAD_ROLE(SymmetryUnique, hex(0xad1457), hex(0xf06292), View, SymmetryUnique),
      // Simulate's tool as solids (S4a): lit steel greys stepping darker from
      // the shank to the holder to the spindle nose, and a carbide gold for a
      // lathe insert; the same on either background (lit solids, not lines).
      MITCAD_SAME(CamToolShank, hex(0xb4bac2), View),
      MITCAD_SAME(CamToolHolder, hex(0x7d8590), View),
      MITCAD_SAME(CamToolSpindle, hex(0x5f6670), View),
      MITCAD_SAME(CamToolInsert, hex(0xd4a017), View),
      // A simulation study's glyphs (mitcad#3881): the supports' symbols
      // indigo, the loads' arrows and pressure hatching orange, a
      // contact's sides cyan and purple; none of the status hues, apart
      // from the results' scale, lighter on a dark view background.
      MITCAD_ROLE(SimulationSupport, hex(0x3949ab), hex(0x8c9eff), View, SimulationSupport),
      MITCAD_ROLE(SimulationLoad, hex(0xe8590c), hex(0xff9a5c), View, SimulationLoad),
      MITCAD_ROLE(SimulationContactA, hex(0x00838f), hex(0x4dd0e1), View, SimulationContactA),
      MITCAD_ROLE(SimulationContactB, hex(0x7b1fa2), hex(0xce93d8), View, SimulationContactB),
      // A simulation study's beams and shells (mitcad#4809): a beam's line
      // and a shell's mid-surface outline in a blue gray, apart from the
      // glyphs' hues and the status hues; lighter on a dark view background.
      MITCAD_ROLE(SimulationMember, hex(0x455a64), hex(0xb0bec5), View, SimulationMember),
      // A hidden Browser row's name in the Docked layout (mitcad#4676): the
      // dimmest grey (dark) and the lightest (light) of TextHidden's blue
      // grey that keep 4.5:1 on the window, the panels, the raised controls
      // and the Rows background's box under the pointer's tint (the text at
      // 8% over the panel): about 2.4:1 (dark) and 2.9:1 (light) apart from
      // Text, where TextHidden is 1.2:1 and 2.1:1. Not on the Floating card,
      // whose see-through material keeps TextHidden, nor on the active
      // component's tint, where the name keeps TextHidden too.
      MITCAD_ROLE(TextHiddenDocked, hex(0x636870), hex(0x9398a0), Text, TextHiddenDocked),
      // The machine's table in Simulate (FX1): a cast iron grey under the
      // stock, its holes' rings dark on it.
      MITCAD_SAME(CamTable, hex(0x9aa0a6), View),
      MITCAD_SAME(CamTableHole, hex(0x2b2e32), View),
      // What holds the stock (FX2): a blued steel, apart from the table's
      // grey and from every stock material.
      MITCAD_SAME(CamFixture, hex(0x8fabc8), View),
      // The revealed body's edges behind its faces (mitcad#5425): HiddenEdgeSolid's
      // indigo, deeper and more saturated, so that it keeps 3:1 also on the
      // hovered face's tint in the default Hover color (HiddenEdgeSolid read
      // 2.7:1 there); about 6.9:1 on the body's faces.
      MITCAD_SAME(HoverHiddenEdge, hex(0x4436a0), View),
      // Further command inputs (mitcad#5679): teal, brown, rose and navy.
      MITCAD_ROLE(Input5, hex(0x007c83), hex(0x3eb9bf), View, Input5),
      MITCAD_ROLE(Input6, hex(0x886345), hex(0xc7996e), View, Input6),
      MITCAD_ROLE(Input7, hex(0xae3a77), hex(0xea86ac), View, Input7),
      MITCAD_ROLE(Input8, hex(0x443c94), hex(0x9b95e7), View, Input8),
      // Show Open Ends' hollow squares (mitcad#5753): the error ring's red
      // values, at least 3:1 on the light and the dark view backgrounds; a
      // recorded exception, told apart from an error by its shape.
      MITCAD_ROLE(SketchOpenEnd, hex(0xd02020), hex(0xff5a5a), View, SketchOpenEnd),
      // Show › Unconstrained's halo (mitcad#5804): teal, apart from the
      // blues, the hover, the pick role and the status hues. Drawn see-
      // through (sketchUnconstrainedHighlight), so the light value is deep:
      // at least 3:1 as drawn on every view background preset (mitcad#6229).
      MITCAD_ROLE(SketchUnconstrained, hex(0x005c5c), hex(0x3fd6d6), View, SketchUnconstrained),
      // Surface Type Analysis' classes (mitcad#5960): azure planes, teal
      // cylinders, olive cones, violet spheres, orchid tori, brown splines
      // and a gray for the other surfaces; none of the status hues (each
      // at least 30° from the success's green), the six hues at least 30°
      // apart, of a middle lightness that reads on the light and the dark
      // view backgrounds. The same on either background: the colors are
      // baked into the drawn vertices; with the legend.
      MITCAD_SAME(SurfaceTypePlanar, hex(0x4f8fd6), View),
      MITCAD_SAME(SurfaceTypeCylindrical, hex(0x1aa39a), View),
      MITCAD_SAME(SurfaceTypeConical, hex(0x8aa62a), View),
      MITCAD_SAME(SurfaceTypeSpherical, hex(0x7e57d9), View),
      MITCAD_SAME(SurfaceTypeToroidal, hex(0xc24fb0), View),
      MITCAD_SAME(SurfaceTypeSpline, hex(0xa65f2c), View),
      MITCAD_SAME(SurfaceTypeOther, hex(0x8e939a), View),
      // A direction marker's strokes on the view (mitcad#6564), readable on
      // each view background preset of its tone (unit test color_roles).
      MITCAD_ROLE(ViewMarker, hex(0x2b3a4a), hex(0xe6ebf1), View, ViewMarker),
      // Simulation results' other palettes (mitcad#6728), chosen in Results:
      // the same on either background, as the legend's bar beside them.
      // Traffic Palette, Thermal and Rainbow Palette use the status hues, a
      // recorded exception: the colors are a scale the user chose, with its
      // legend. Thermal and Purple to Yellow Palette grow lighter from end to
      // end.
      MITCAD_SAME(SimulationGreen, hex(0x2f9e44), View),
      MITCAD_SAME(SimulationYellow, hex(0xf2cc2e), View),
      MITCAD_SAME(SimulationOrange, hex(0xf08a24), View),
      MITCAD_SAME(SimulationRed, hex(0xd42a2a), View),
      MITCAD_SAME(SimulationThermal0, hex(0x1c1050), View),
      MITCAD_SAME(SimulationThermal1, hex(0x7a1a8c), View),
      MITCAD_SAME(SimulationThermal2, hex(0xd6404f), View),
      MITCAD_SAME(SimulationThermal3, hex(0xf79a24), View),
      MITCAD_SAME(SimulationThermal4, hex(0xfff2b3), View),
      MITCAD_SAME(SimulationRainbow0, hex(0x2447d6), View),
      MITCAD_SAME(SimulationRainbow1, hex(0x22c1dc), View),
      MITCAD_SAME(SimulationRainbow2, hex(0x2fb344), View),
      MITCAD_SAME(SimulationRainbow3, hex(0xf2d22e), View),
      MITCAD_SAME(SimulationRainbow4, hex(0xd92b2b), View),
      MITCAD_SAME(SimulationViridis0, hex(0x440154), View),
      MITCAD_SAME(SimulationViridis1, hex(0x3b528b), View),
      MITCAD_SAME(SimulationViridis2, hex(0x21918c), View),
      MITCAD_SAME(SimulationViridis3, hex(0x5ec962), View),
      MITCAD_SAME(SimulationViridis4, hex(0xfde725), View),
      // Accessibility Analysis' classes (mitcad#2638): blue where a tool
      // reaches a face, violet in part, raspberry where it does not; Draft
      // Analysis' colors before mitcad#6673.
      MITCAD_ROLE(AccessReached, hex(0x2b8cbe), hex(0x74c0e8), View, AccessReached),
      MITCAD_ROLE(AccessPartly, hex(0x7b5cc4), hex(0xb59cf0), View, AccessPartly),
      MITCAD_ROLE(AccessUnreached, hex(0xc2185b), hex(0xec6aa0), View, AccessUnreached),
  };
  return table;
}

#undef MITCAD_SAME
#undef MITCAD_ROLE

const RoleEntry& entry(ColorRole role) { return roleTable()[static_cast<std::size_t>(role)]; }

double luminance(const QColor& color) {
  const auto channel = [](double c) { return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4); };
  const QColor rgb = color.toRgb();
  return 0.2126 * channel(rgb.redF()) + 0.7152 * channel(rgb.greenF()) + 0.0722 * channel(rgb.blueF());
}

} // namespace

const std::vector<ColorRole>& allColorRoles() {
  static const std::vector<ColorRole> roles = [] {
    std::vector<ColorRole> all;
    for (const RoleEntry& row : roleTable()) {
      all.push_back(row.role);
    }
    return all;
  }();
  return roles;
}

QString colorRoleName(ColorRole role) { return QString::fromLatin1(entry(role).name); }

ColorUse colorRoleUse(ColorRole role) { return entry(role).use; }

ColorRole colorRolePartner(ColorRole role) { return entry(role).partner; }

QColor themeColor(ColorRole role, const QPalette& palette) { return themeColor(role, isDarkPalette(palette)); }

QColor themeColor(ColorRole role, bool dark) { return dark ? entry(role).dark : entry(role).light; }

QColor viewColor(ColorRole role, bool darkBackground) { return themeColor(role, darkBackground); }

QColor sketchUnconstrainedHighlight(bool darkBackground) {
  QColor color = viewColor(ColorRole::SketchUnconstrained, darkBackground);
  // The view blends in linear light (an sRGB frame buffer), where a dark
  // color over a light view comes out much lighter than its values mixed
  // as they are: the light tone needs more opacity.
  color.setAlphaF(darkBackground ? 0.6f : 0.84f);
  return color;
}

// The component color palettes (mitcad#3134). Each pre-made one's eight
// colors are one hue and chroma (CIE LCh) at a lightness for light surfaces
// and at one for dark surfaces, chosen to keep the eight apart under its
// deficiency (simulated as Machado, Oliveira and Fernandes 2009 do, at full
// severity) and in normal vision, each at least 3:1 against its theme's
// surfaces and off the status hues and olive. The smallest CIELAB difference
// of two of them under the deficiency is about 19 (Monochrome, by lightness
// alone: about 6, what eight steps of lightness at 3:1 leave).
namespace {

struct PremadePalette {
  unsigned light[kComponentPaletteSize];
  unsigned dark[kComponentPaletteSize];
};

const PremadePalette kDeuteranopia = {
    {0xb75b07, 0x327cd9, 0xb43468, 0x5c883e, 0x3a859c, 0x5d3a21, 0x82339b, 0x534167},
    {0xf89243, 0x5e9bfc, 0xd75686, 0x7ba85b, 0x76bdd5, 0xf1c3a4, 0xb462cd, 0x88749d}};
const PremadePalette kProtanopia = {
    {0x1685b4, 0xc06312, 0x93268c, 0x845d42, 0x2d5fcc, 0x62466a, 0x0f8c7b, 0x27530a},
    {0x6fc5f7, 0xee8a3c, 0xbe51b5, 0xf1c3a4, 0x597dee, 0x9879a0, 0x40ac9a, 0xbcea9a}};
const PremadePalette kTritanopia = {
    {0x3c8883, 0xd23577, 0x744f35, 0xac5bc4, 0x2e5a13, 0xb75b07, 0x706891, 0x0351bb},
    {0x8ed9d3, 0xf75a96, 0xa57b5f, 0xdf8af8, 0x639045, 0xf89243, 0x8f86b1, 0x597dee}};
const PremadePalette kMonochrome = {
    {0x508f4d, 0x380548, 0x8c696a, 0x2a3a4f, 0x5f664e, 0x604f64, 0x354c3b, 0x2c2c2c},
    {0x9ddf97, 0x9962a9, 0xd3adad, 0x8797b0, 0xdbe3c7, 0x938097, 0x92ac98, 0xf1f1f1}};

int paletteSlot(int index) { return ((index % kComponentPaletteSize) + kComponentPaletteSize) % kComponentPaletteSize; }

QColor defaultComponentColor(int index) {
  static const ColorRole palette[] = {ColorRole::Component0, ColorRole::Component1, ColorRole::Component2,
                                      ColorRole::Component3, ColorRole::Component4, ColorRole::Component5,
                                      ColorRole::Component6, ColorRole::Component7};
  return themeColor(palette[paletteSlot(index)], false);
}

struct ComponentPaletteState {
  ComponentPalette palette = ComponentPalette::Default;
  std::vector<QColor> custom;
};

ComponentPaletteState& paletteState() {
  static ComponentPaletteState state;
  return state;
}

} // namespace

QString componentPaletteId(ComponentPalette palette) {
  switch (palette) {
  case ComponentPalette::Deuteranopia:
    return QStringLiteral("deuteranopia");
  case ComponentPalette::Protanopia:
    return QStringLiteral("protanopia");
  case ComponentPalette::Tritanopia:
    return QStringLiteral("tritanopia");
  case ComponentPalette::Monochrome:
    return QStringLiteral("monochrome");
  case ComponentPalette::Custom:
    return QStringLiteral("custom");
  case ComponentPalette::None:
    return QStringLiteral("none");
  case ComponentPalette::Default:
    break;
  }
  return QStringLiteral("default");
}

ComponentPalette componentPaletteFromId(const QString& id) {
  for (const ComponentPalette palette : allComponentPalettes()) {
    if (id == componentPaletteId(palette)) {
      return palette;
    }
  }
  return ComponentPalette::Default;
}

const std::vector<ComponentPalette>& allComponentPalettes() {
  static const std::vector<ComponentPalette> palettes = {
      ComponentPalette::Default,    ComponentPalette::Deuteranopia, ComponentPalette::Protanopia,
      ComponentPalette::Tritanopia, ComponentPalette::Monochrome,   ComponentPalette::Custom,
      ComponentPalette::None};
  return palettes;
}

QColor componentPaletteColor(ComponentPalette palette, int index, bool dark) {
  const int slot = paletteSlot(index);
  const PremadePalette* premade = nullptr;
  switch (palette) {
  case ComponentPalette::Deuteranopia:
    premade = &kDeuteranopia;
    break;
  case ComponentPalette::Protanopia:
    premade = &kProtanopia;
    break;
  case ComponentPalette::Tritanopia:
    premade = &kTritanopia;
    break;
  case ComponentPalette::Monochrome:
    premade = &kMonochrome;
    break;
  case ComponentPalette::Custom: {
    const std::vector<QColor>& custom = paletteState().custom;
    const std::size_t at = static_cast<std::size_t>(slot);
    return at < custom.size() && custom[at].isValid() ? custom[at] : defaultComponentColor(slot);
  }
  case ComponentPalette::None: // Default's where a color is still drawn
  case ComponentPalette::Default:
    break;
  }
  if (premade == nullptr) {
    return defaultComponentColor(slot);
  }
  return hex(dark ? premade->dark[slot] : premade->light[slot]);
}

QColor componentPaletteColor(int index, bool dark) {
  return componentPaletteColor(paletteState().palette, index, dark);
}

void setComponentPalette(ComponentPalette palette, const std::vector<QColor>& custom) {
  ComponentPaletteState& state = paletteState();
  state.palette = palette;
  state.custom.clear();
  for (int i = 0; i < kComponentPaletteSize; ++i) {
    const std::size_t at = static_cast<std::size_t>(i);
    const bool given = at < custom.size() && custom[at].isValid();
    state.custom.push_back(given ? QColor(custom[at].rgb()) : defaultComponentColor(i));
  }
}

ComponentPalette componentPalette() { return paletteState().palette; }

bool componentColorsShown() { return paletteState().palette != ComponentPalette::None; }

std::vector<QColor> customComponentColors() {
  std::vector<QColor> colors = paletteState().custom;
  for (int i = static_cast<int>(colors.size()); i < kComponentPaletteSize; ++i) {
    colors.push_back(defaultComponentColor(i));
  }
  return colors;
}

QColor commandInputColor(int index, bool darkBackground) {
  static constexpr ColorRole inputs[] = {ColorRole::Input1, ColorRole::Input2, ColorRole::Input3, ColorRole::Input4,
                                        ColorRole::Input5, ColorRole::Input6, ColorRole::Input7, ColorRole::Input8};
  static_assert(sizeof(inputs) / sizeof(inputs[0]) == kCommandInputPaletteSize);
  const int count = kCommandInputPaletteSize;
  return viewColor(inputs[(index % count + count) % count], darkBackground);
}

double contrastRatio(const QColor& a, const QColor& b) {
  const double la = luminance(a);
  const double lb = luminance(b);
  return (std::max(la, lb) + 0.05) / (std::min(la, lb) + 0.05);
}

QColor readableHoverColor(const QColor& wanted, const QColor& resting, const QColor& hover) {
  if (contrastRatio(wanted, resting) >= kHoverContrast) {
    return wanted;
  }
  if (contrastRatio(hover, resting) >= kHoverContrast) {
    return hover;
  }
  // Black is at least 3:1 against a luminance from 0.1 up, white against
  // one up to 0.3: darker from about their middle up, lighter below it.
  const bool darken = luminance(resting) >= 0.18;
  QColor shade = hover;
  for (int factor = 110; factor <= 2000; factor += 10) {
    shade = darken ? hover.darker(factor) : hover.lighter(factor);
    if (contrastRatio(shade, resting) >= kHoverContrast) {
      break;
    }
  }
  return shade;
}

QColor takenAwayOutline(const QColor& resting, bool darkBackground) {
  const QColor red = viewColor(ColorRole::PreviewRemove, darkBackground);
  return readableHoverColor(red, resting, red);
}

bool isDarkPalette(const QPalette& palette) { return palette.color(QPalette::Window).lightness() < 128; }

bool isDarkTheme() { return isDarkPalette(QGuiApplication::palette()); }

QPalette surfacePalette(const QWidget* widget) {
  for (const QWidget* up = widget; up != nullptr; up = up->parentWidget()) {
    if (up->palette().color(QPalette::Window).alpha() == 255) {
      return up->palette();
    }
  }
  return QGuiApplication::palette();
}

QPalette themePalette(bool dark) {
  const auto role = [dark](ColorRole r) { return themeColor(r, dark); };
  const QColor window = role(ColorRole::Surface); // the panels' and the dialogs' colour
  const QColor base = role(ColorRole::Window);    // fields and lists, recessed below it
  const QColor raised = role(ColorRole::Raised);  // buttons and tooltips
  const QColor text = role(ColorRole::Text);
  const QColor secondary = role(ColorRole::TextSecondary);
  // Disabled text: further from the text than the secondary text, on either.
  const QColor disabledText = dark ? secondary.darker(150) : secondary.lighter(140);
  const QColor action = role(ColorRole::Action);
  const QColor accentText = role(ColorRole::AccentText);

  QPalette palette;
  const auto set = [&palette](QPalette::ColorRole which, const QColor& enabled, const QColor& disabled) {
    palette.setColor(QPalette::Active, which, enabled);
    palette.setColor(QPalette::Inactive, which, enabled);
    palette.setColor(QPalette::Disabled, which, disabled);
  };
  set(QPalette::Window, window, window);
  set(QPalette::WindowText, text, disabledText);
  set(QPalette::Base, base, window);
  set(QPalette::AlternateBase, window, window);
  set(QPalette::ToolTipBase, raised, raised);
  set(QPalette::ToolTipText, text, text);
  set(QPalette::PlaceholderText, secondary, disabledText);
  set(QPalette::Text, text, disabledText);
  set(QPalette::Button, raised, window);
  set(QPalette::ButtonText, text, disabledText);
  set(QPalette::BrightText, QColor(Qt::white), QColor(Qt::white));
  set(QPalette::Light, raised.lighter(150), raised.lighter(150));
  set(QPalette::Midlight, raised.lighter(125), raised.lighter(125));
  set(QPalette::Mid, raised.darker(130), raised.darker(130));
  set(QPalette::Dark, raised.darker(200), raised.darker(200));
  set(QPalette::Shadow, QColor(Qt::black), QColor(Qt::black));
  set(QPalette::Highlight, action, raised);
  set(QPalette::HighlightedText, accentText, secondary);
  set(QPalette::Link, action, secondary);
  set(QPalette::LinkVisited, action, secondary);
  set(QPalette::Accent, action, raised);
  return palette;
}

QColor errorColor(const QPalette& palette) {
  // At least 4.5:1 on a dark window, panel or Floating card (#464748, mitcad#961).
  return themeColor(ColorRole::ErrorText, palette);
}

QColor warningColor(const QPalette& palette) { return themeColor(ColorRole::WarningText, palette); }

QColor accentColor(const QPalette& palette) {
#ifdef MITCAD_MAC_UI
  return palette.color(QPalette::Accent);
#else
  return actionColor(palette);
#endif
}

QColor accentTextColor(const QPalette& palette) {
#ifdef MITCAD_MAC_UI
  return palette.color(QPalette::HighlightedText);
#else
  return themeColor(ColorRole::AccentText, palette);
#endif
}

QColor actionColor(const QPalette& palette) { return themeColor(ColorRole::Action, palette); }

QColor cardFillColor(const QPalette& palette) {
  QColor color = palette.color(QPalette::Window);
  color.setAlphaF(isDarkPalette(palette) ? 0.80f : 0.85f);
  return color;
}

ColorRole quietTextRole() {
  return chromeStyle() == ChromeStyle::Floating ? ColorRole::TextHidden : ColorRole::TextSecondary;
}

QColor cardBorderColor(const QPalette& palette) {
  return isDarkPalette(palette) ? QColor(255, 255, 255, 31) : QColor(0, 0, 0, 26);
}

QColor cardShadowColor(const QPalette& palette) {
  return QColor(0, 0, 0, isDarkPalette(palette) ? 115 : 46);
}

void setErrorStyleSheet(QWidget* widget, const QString& format) {
  setThemedStyleSheet(widget, format, ColorRole::ErrorText);
}

void setWarningStyleSheet(QWidget* widget, const QString& format) {
  setThemedStyleSheet(widget, format, ColorRole::WarningText);
}

void setErrorStyleSheet(QWidget* widget, const QString& format, ColorRole fill) {
  setThemedStyleSheet(widget, format, ColorRole::ErrorText, fill);
}

void setWarningStyleSheet(QWidget* widget, const QString& format, ColorRole fill) {
  setThemedStyleSheet(widget, format, ColorRole::WarningText, fill);
}

void setRoleStyleSheet(QWidget* widget, ColorRole role, const QString& format) {
  setThemedStyleSheet(widget, format, role);
}

void setRoleStyleSheet(QWidget* widget, ColorRole role, const QString& format, ColorRole second) {
  setThemedStyleSheet(widget, format, role, second);
}

namespace {

// The roles that carry the accent (mitcad#5565).
constexpr QPalette::ColorRole kAccentRoles[] = {QPalette::Highlight, QPalette::HighlightedText, QPalette::Accent};

QString accentRoleName(QPalette::ColorRole role) {
  switch (role) {
  case QPalette::Highlight:
    return QStringLiteral("Highlight");
  case QPalette::HighlightedText:
    return QStringLiteral("HighlightedText");
  default:
    return QStringLiteral("Accent");
  }
}

} // namespace

void setAccentHighlight(QPalette& palette) {
  const QPalette own = themePalette(isDarkPalette(palette));
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive, QPalette::Disabled}) {
    for (const QPalette::ColorRole role : kAccentRoles) {
      palette.setColor(group, role, own.color(group, role));
    }
  }
}

QString accentHighlightProblem(const QPalette& palette) {
  const QPalette own = themePalette(isDarkPalette(palette));
  for (const QPalette::ColorGroup group : {QPalette::Active, QPalette::Inactive}) {
    for (const QPalette::ColorRole role : kAccentRoles) {
      const QColor seen = palette.color(group, role);
      const QColor wanted = own.color(group, role);
      if (seen.rgba() != wanted.rgba()) {
        return QStringLiteral("%1 (%2) %3, not %4")
            .arg(accentRoleName(role),
                 group == QPalette::Active ? QStringLiteral("active") : QStringLiteral("inactive"),
                 seen.name(QColor::HexArgb), wanted.name(QColor::HexArgb));
      }
    }
  }
  return QString();
}

void setSectionHeadingStyle(QToolButton* button) {
  if (button == nullptr) {
    return;
  }
  button->setAutoRaise(true);
  button->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  button->setIconSize(QSize(9, 9));
  QFont font = button->font();
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * 0.85);
  } else if (font.pixelSize() > 0) {
    font.setPixelSize(std::max(1, static_cast<int>(std::lround(font.pixelSize() * 0.85))));
  }
  font.setWeight(QFont::DemiBold);
  button->setFont(font);
  // The style draws a checked or hovered auto-raise tool button as a box:
  // none here, in any state.
  setRoleStyleSheet(button, quietTextRole(),
                    QStringLiteral("QToolButton { color: %1; border: none; background: transparent; "
                                   "padding: 2px 0px; }"));
}

} // namespace mitcad
