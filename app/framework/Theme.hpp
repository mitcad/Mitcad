// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QColor>
#include <QGuiApplication>
#include <QPalette>
#include <QString>

class QToolButton;
class QWidget;

namespace mitcad {

// Whether a palette is a dark one: its window is darker than middle grey.
// Decided on the palette, which every platform's dark mode (system scheme,
// the dark palette of Qt's own style) changes, and not on QStyleHints::colorScheme(),
// which is Unknown where the platform gives none.
bool isDarkPalette(const QPalette& palette = QGuiApplication::palette());

// Whether MitCad's theme is dark now (mitcad#2145): the one answer that the
// window style (windowColors() of the application palette, the Docked
// window and the Floating chrome), the theme's log (AppTheme) and the 3D
// view's Follow System background (ViewSettings::Background::Automatic)
// share. It is the application
// palette that the theme settles on: the platform's for Theme System and
// for a choice the platform honours, MitCad's own (themePalette) where it
// does not (AppTheme.cpp, settle()). Not a widget's own palette: a widget
// that paints its own colours decides by this, not by what it was given.
bool isDarkTheme();

// The palette of what `widget` is drawn on: its own when its Window colour
// is opaque, else that of the first ancestor whose is, else the
// application's (also for nullptr). For the colour of what a widget paints
// itself, or of its style sheet: a sheet with `background: transparent`
// (setFlatCardButton) makes the widget's own Window colour a transparent
// black, which isDarkPalette takes for a dark one on a light card
// (mitcad#6453).
QPalette surfacePalette(const QWidget* widget);

// The color roles (mitcad#1041, docs/ui-conventions.md "Colors"): one table
// of what each color means, with a light and a dark value, read by the Qt
// chrome, the 3D view and the AppKit chrome (through dynamic colors that
// follow the appearance, app/platform/macos/NativeColors.hpp). Every color
// the user sees comes from a role or is a recorded exception of the check
// `repo.ui-colors` (tools/ui-colors-check).
//
// A chrome role takes its value by the palette it is drawn on (light or
// dark window); a role drawn in the 3D view by the view's background
// (viewColor), never by the widget palette.
enum class ColorRole {
  // Status: the levels of NoticeLevel.hpp, and nothing else.
  ErrorText,     // text and icons on a window
  ErrorBorder,   // rings, outlines and lines (at least 3:1)
  ErrorFill,     // the highlight box behind an error, under the window text
  ErrorBadge,    // the error badge's circle
  BadgeMark,     // the white mark on the error, information and success badges
  WarningText,   // the warning's text: yellow-brown on light, yellow on dark
  WarningBorder, // rings, outlines and lines
  WarningFill,   // the highlight box behind a warning
  WarningBadge,  // the yellow triangle
  WarningMark,   // the dark "!" on it
  SuccessText,
  SuccessBadge,
  InfoText, // information, hints and progress: the secondary text
  InfoBadge,
  // Interaction.
  Action,      // the chrome's accent where the system gives none (Docked, Linux, Windows)
  Select,      // the 3D view's selection: one fixed blue on every platform
  SelectLine,  // a feature's input lines in the 3D view, lighter on a dark background
  Hover,       // what the pointer is over, in the 3D view, sketch, drawings, pickers, timeline
  HoverFill,   // the chrome's hovered row or cell
  SearchMatch, // a match of a search (the timeline's ring); not a status hue
  DropAllowed, // a drop that will be taken
  DropRefused, // a drop that will not
  // Neutral: the chrome's surfaces and texts (Docked and Floating).
  Window,
  Surface,
  Raised,
  Text,
  TextSecondary,
  TextHidden, // a hidden item's name (with its eye icon)
  TitleText,
  Line,
  AccentText, // text on the accent
  TimelineMarker,
  GroupBand, // over an open timeline group's features
  ViewInk,   // text and outlines in the light boxes and pills over the 3D view
  PopupBorder, // the 1 px frame of a drop-down list, menu or completer under Qt's portable style
  // Object states (with their opacity, kStateDimOpacity).
  BoundText, // a value bound to a formula or a configuration (fx)
  BoundFill,
  // Command feedback in the 3D view.
  Input1, // the command panel's selection inputs, in order (with their swatches)
  Input2,
  Input3,
  Input4,
  PreviewAdd,      // material a feature adds
  PreviewRemove,   // material a cut removes (a recorded exception: red by convention)
  PreviewFailed,   // a feature that fails: a dashed outline, never the cut fill
  PreviewTarget,   // what an inspection points at (BUILD's auto-length target)
  ExtendedTool,    // a split's tool as the feature extends it (the second input's)
  Interference,    // overlapping volume an inspection found (a problem)
  Handle,          // manipulators, the timeline marker's handle, snaps, drawing picks
  Provisional,     // a mesh still being made
  ProvisionalEdge,
  FeatureFaces,      // a selected Fillet's or Chamfer's own faces, apart from its input lines
  FeatureFacesHover, // the same, hovered
  HandleActive,      // an axis-colored handle (Free Move's) hovered or dragged: none of the axis colors (mitcad#1707)
  // The 3D view's own objects.
  Body,
  Edge,
  HiddenEdge,
  Thread,
  BuildVolume,
  PrintBed,
  SectionCap, // the root component's section caps
  DatumPlane,
  DatumAxis, // datum axes, points and plane outlines
  ProfileFill,
  // Sketch, the same in the 3D view and the overlay.
  SketchFree,
  SketchFixed,
  SketchCenterline,
  SketchConstruction,
  SketchProjected,
  SketchInactive, // inactive constraints and dimensions
  SketchInactiveFill,
  SketchDriven,
  SketchDimension,
  SketchAxis,   // the sketch's axes and origin in the overlay
  SketchPicked, // a reference or trim pick while a tool runs (not a geometric
                // constraint's, which takes the Selection color, mitcad#3648)
  SketchPreview,
  SketchGuide,
  SketchTrim, // what a trim removes (a remove preview)
  SketchHalo, // the outline under fixed lines, in the background's tone
  // Domain palettes (with legends).
  Component0, // the components' colors: timeline bands, section caps, Component Colors
  Component1,
  Component2,
  Component3,
  Component4,
  Component5,
  Component6,
  Component7,
  AxisX, // the X, Y and Z axes: the view cube, the joint triad, Free Move's handles (a recorded exception)
  AxisY,
  AxisZ,
  JointA,
  JointB,
  JointOrigin,
  PrintOverhang, // Print Analysis' categories: no status hues
  PrintThin,
  PrintGap, // narrow gaps between bodies printed in place (mitcad#1519)
  RuleFrame, // configuration rule blocks (#808, #851): category hues with white text
  RuleName,
  RuleLiteral,
  RuleFormula,
  RuleLogic,
  RuleAction,
  RuleText,
  // Simulate's stock (mitcad#1013): the stock, the material left from thin
  // to thick, and a cut into the part, with the legend in its window.
  CamStock,
  CamLeftThin,
  CamLeftThick,
  CamGouge,
  // Simulate's stock compared with the part (S6): left, within the
  // tolerance, more removed than the leftover, cut into the part, not
  // judged; with the legend (mitcad#4262).
  CamCompareLeft,
  CamCompareOver,
  CamCompareGouge,
  CamCompareNotJudged,
  // Simulate's stock in its Stock Material's colour (S6-4): aluminium (also
  // when none is set), steel, stainless, plastic, wood, brass, copper.
  CamStockAluminium,
  CamStockSteel,
  CamStockStainless,
  CamStockPlastic,
  CamStockWood,
  CamStockBrass,
  CamStockCopper,
  // Draft Analysis' classes (mitcad#2166): draft towards the pull, too
  // little draft either way, draft against the pull; with the legend. The
  // same on either background, apart in lightness too (mitcad#6673).
  DraftPositive,
  DraftUnder,
  DraftNegative,
  // Point Cloud Deviation's diverging scale (mitcad#2240): a point inside
  // the material, within tolerance of the faces, outside; with the legend.
  DeviationInside,
  DeviationNeutral,
  DeviationOutside,
  // The cloud's points it did not measure (mitcad#2265), dimmed towards the
  // view's background.
  DeviationUnmeasured,
  // Surface quality analyses (mitcad#2517): a Zebra's dark and light
  // stripes; a Curvature Map's diverging scale, hollow (or a saddle), flat,
  // bulging (or a dome); an Isocurve Analysis' curves in one color; the
  // Environment Map's studio picture: its sky, floor and lights. With the
  // legend; the same on either background (baked into what is drawn).
  ZebraDark,
  ZebraLight,
  CurvatureConcave,
  CurvatureFlat,
  CurvatureConvex,
  Isocurve,
  EnvironmentSky,
  EnvironmentFloor,
  EnvironmentLight,
  // A call to support the project (mitcad#1990): the top bar's Boost
  // development pill's outline and rocket (its label in the window's text);
  // a warm pink apart from the error's red and the accent's blue.
  Support,
  // The top bar's Discord pill (mitcad#2159): Discord's blurple fill, the
  // same on both themes, and its logo mark and × in white on it.
  DiscordFill,
  DiscordMark,
  // The formula editor's text by its tokens' kinds (mitcad#2179): no
  // status hue (an unknown name is the error's), each at least 4.5:1 on
  // the fields and on the current line's and the matching bracket's fills.
  FormulaName,
  FormulaFunction,
  FormulaKeyword,
  FormulaNumber,
  FormulaUnit,
  FormulaOperator,
  FormulaString,
  FormulaLine,    // the line with the caret, under the text
  FormulaBracket, // the bracket at the caret and its match, under the text
  // Continuity Analysis' classes (mitcad#2521): edges whose faces do not
  // touch, touch (G0), are tangent (G1), curvature continuous (G2); with
  // the legend.
  ContinuityNone,
  ContinuityG0,
  ContinuityG1,
  ContinuityG2,
  // The uncut stock's outline (mitcad#2569): readable on light and dark
  // view backgrounds, in the stock's own grey.
  CamStockEdge,
  // A preview's made bodies told apart (mitcad#2691, CommandDef::previewTone):
  // a piece beside another in a second tone to the preview's blue, and a
  // part that joins pieces (Split for Print Bed's pins) in a contrasting
  // one; none of the status hues.
  PreviewPiece,
  PreviewPart,
  // Thickness Analysis (mitcad#2639): the colour scale from the thinnest
  // wall to the thickest (light teal, blue, indigo) and the walls over the
  // maximum (orange; those under the minimum are PrintThin's). With the
  // legend; the same on either background (baked into what is drawn).
  ThicknessLow,
  ThicknessMiddle,
  ThicknessHigh,
  ThicknessOver,
  // The 1 px frame of a text field, a spin box and a text edit and the ring
  // of a check box and a radio button under Qt's portable style
  // (mitcad#2727, IconSizeStyle): at least 3:1 on the field's fill and the
  // chrome's surfaces in both themes.
  FieldBorder,
  // Simulation results' colour contours (mitcad#1335): the lowest value
  // blue, through teal, to the highest violet, with the legend in the view.
  SimulationLow,
  SimulationMid,
  SimulationHigh,
  // The edges behind faces drawn as a Solid Line (mitcad#3313, Preferences
  // › Display › Hidden edge style): a muted indigo apart in hue from the
  // body's edges, at least 3:1 on the body's faces and on every view
  // background preset; the dark value only where the line lies on the
  // background's paper (Wireframe with Hidden Edges on a dark background).
  HiddenEdgeSolid,
  // The designs' tag colors (mitcad#3634, GitHub mitcad/Mitcad#1232,
  // framework/DesignTags.hpp): each open design's own, on its document tab
  // and its floating panels beside its name; none of the status hues nor
  // the accent's blue, at least 3:1 on the chrome's surfaces.
  DesignTag0,
  DesignTag1,
  DesignTag2,
  DesignTag3,
  DesignTag4,
  DesignTag5,
  DesignTag6,
  DesignTag7,
  // Symmetry Check's classes (mitcad#3867): a face whose mirror image lies
  // on the body everywhere (teal), in part (violet), nowhere (raspberry);
  // with the legend, lighter on a dark view background.
  SymmetrySymmetric,
  SymmetryAsymmetric,
  SymmetryUnique,
  // Simulate's tool as solids (simulation S4a, view/CamToolSolidOverlay.cpp):
  // the flutes are the handles' orange; the shank a light steel, the holder
  // a darker steel, the spindle nose darker still (each apart from the next
  // so the stick-out and the gauge line read), a lathe insert carbide gold.
  CamToolShank,
  CamToolHolder,
  CamToolSpindle,
  CamToolInsert,
  // A simulation study's glyphs in the view (mitcad#3881): its supports'
  // symbols, its loads' arrows and pressure hatching, and a contact's two
  // sides tinted apart; lighter on a dark view background.
  SimulationSupport,
  SimulationLoad,
  SimulationContactA,
  SimulationContactB,
  // A simulation study's beams and shells (mitcad#4809): a beam's line and
  // a shell's outline on its mid-surface, a blue gray; lighter on a dark
  // view background.
  SimulationMember,
  // A hidden Browser row's name in the Docked layout (mitcad#4676, GitHub
  // mitcad/Mitcad#1612): darker (on a dark theme) or lighter (on a light
  // one) than TextHidden, whose value the Floating row card pins, so that
  // a hidden row reads apart from a shown one across its whole name; at
  // least 4.5:1 on every solid Docked surface and the Rows background's
  // hover tint.
  TextHiddenDocked,
  // The machine's table in Simulate (FX1, view/CamTableOverlay.cpp) and its
  // holes' rings.
  CamTable,
  CamTableHole,
  // The fixtures in Simulate (FX2, OcctViewer::setCamFixtures).
  CamFixture,
  // The edges behind the faces of the body Shaded with Hidden Edges on
  // Hover reveals under the pointer (mitcad#5425, GitHub
  // mitcad/Mitcad#1712): a deep indigo apart from the body's edges and the
  // Hover color's tint, at least 3:1 on the body's faces and on the hovered
  // face's tint (the default Hover color's and a light one's). One value:
  // the lines always lie on the body's light faces, whatever the
  // background.
  HoverHiddenEdge,
  Input5, // additional command selection inputs, with light and dark values
  Input6,
  Input7,
  Input8,
  // Show Open Ends' marks in 2D sketch mode (mitcad#5753, GitHub
  // mitcad/Mitcad#1810): a hollow square round each open end of a profile
  // curve, a hollow circle round each end that touches a curve but is not
  // attached (mitcad#7657). Red as the request asked, a recorded exception
  // to the reserved status hues told apart from an error by its shape and
  // the palette's words beside it; lighter on a dark view background.
  SketchOpenEnd,
  // The Sketch Palette's Show › Unconstrained (mitcad#5804): a halo at the
  // highlight's width, see-through (sketchUnconstrainedHighlight below),
  // round the curves and points that are not fully constrained while the
  // option is on. A teal apart in hue
  // from the selection's and the free curves' blue, the hover, the pick
  // role's green and the status hues; lighter on a dark view background.
  SketchUnconstrained,
  // Surface Type Analysis' classes (mitcad#5960): planar (azure),
  // cylindrical (teal), conical (olive), spherical (violet), toroidal
  // (orchid), spline (brown) and other (gray); with the legend, the same
  // on either background (baked into the drawn vertices).
  SurfaceTypePlanar,
  SurfaceTypeCylindrical,
  SurfaceTypeConical,
  SurfaceTypeSpherical,
  SurfaceTypeToroidal,
  SurfaceTypeSpline,
  SurfaceTypeOther,
  // The strokes of a marker drawn straight on the 3D view (mitcad#6564,
  // GitHub mitcad/Mitcad#1910: a construction plane's normal, a path's
  // Direction; framework/PointingMarker.hpp): ViewInk's dark ink on a light
  // view background, a light ink on a dark one, at least 3:1 on every view
  // background preset. Its halo is the other tone's value, see-through.
  ViewMarker,
  // Simulation results' other palettes (mitcad#6728, Results' Palette), each
  // with its bar in the legend: Traffic Palette from the lowest value green
  // through yellow and orange to the highest red, and Thermal
  // from dark indigo through magenta and orange to a pale yellow, as a
  // thermal camera shows heat. Chosen by the user as a scale of values; the
  // one use of the status hues that says no status (a recorded exception).
  SimulationGreen,
  SimulationYellow,
  SimulationOrange,
  SimulationRed,
  SimulationThermal0,
  SimulationThermal1,
  SimulationThermal2,
  SimulationThermal3,
  SimulationThermal4,
  // Rainbow Palette from blue through cyan, green and yellow to red, and
  // Purple to Yellow Palette (Viridis), lighter at every step (mitcad#7830).
  SimulationRainbow0,
  SimulationRainbow1,
  SimulationRainbow2,
  SimulationRainbow3,
  SimulationRainbow4,
  SimulationViridis0,
  SimulationViridis1,
  SimulationViridis2,
  SimulationViridis3,
  SimulationViridis4,
  // Accessibility Analysis' classes (mitcad#2638): a face the tool reaches
  // (blue), reaches in part (violet), does not reach (raspberry); with the
  // legend, lighter on a dark view background. Draft Analysis' roles until
  // its colors changed (mitcad#6673).
  AccessReached,
  AccessPartly,
  AccessUnreached,
  // Not a role: the number of roles, which the color roles test compares
  // with the table, so that a role added to the enum without its row is
  // found whichever branch adds it. New roles go before it.
  Count
};

// How a role is used, for the contrast test: text (at least 4.5:1 on a
// window), an indicator (at least 3:1), a fill under the window text, a
// badge or category fill under its own mark or text, or a color of the 3D
// view or a domain palette with a legend (no chrome contrast).
enum class ColorUse { Text, Indicator, Fill, Badge, View };

// Every role, in the enum's order; its name ("ErrorText"); its use.
const std::vector<ColorRole>& allColorRoles();
QString colorRoleName(ColorRole role);
ColorUse colorRoleUse(ColorRole role);
// What a Fill role is read under (its text) and what a Badge role carries
// (its mark or text); the role itself for the others.
ColorRole colorRolePartner(ColorRole role);

// The role's value on `palette` (light or dark by isDarkPalette).
QColor themeColor(ColorRole role, const QPalette& palette = QGuiApplication::palette());
// The role's value on a light or a dark background.
QColor themeColor(ColorRole role, bool dark);
// A whole palette of the neutral roles of a light or a dark theme, for Qt's
// own style (QFusionStyle), which draws every control from the palette:
// the window and the dialogs in Surface, fields and lists in Window,
// buttons and tooltips in Raised, the texts in Text and TextSecondary, the
// selection in Action. Every role of every group is set, so that nothing
// resolves from the platform's palette under it. Windows 10's dark app
// mode (platform/WindowsTheme) and the Theme preference where the platform
// keeps its own palette (framework/AppTheme) set it.
QPalette themePalette(bool dark);
// The role's value in the 3D view, by the view's background.
QColor viewColor(ColorRole role, bool darkBackground);
// SketchUnconstrained as the sketch overlay draws it (mitcad#6229), its
// opacity in the alpha: the curve's own line shows through it, and over
// every view background preset, blended in linear light as the view blends,
// it is still at least 3:1.
QColor sketchUnconstrainedHighlight(bool darkBackground);
// The component palette's color of a component's index (componentColorIndex)
// on a light (`dark` false) or a dark surface: the palette in effect's
// (componentPalette below; Default's the Component0 to Component7 roles, one
// value on both). The chrome passes its palette's darkness (the Browser's
// bars, the timeline's bands, the History list, the timeline's search), the
// 3D view its background's (Component Colors, the section caps). The index
// cycles through the eight colors.
QColor componentPaletteColor(int index, bool dark = false);

// The component color palettes (mitcad#3134, GitHub mitcad/Mitcad#1072 and
// #263; Preferences › Display › Component colors, app/COMMANDS.md "Component
// color palettes"): Default, the role table's Component0 to Component7 as
// they always were; one made for each common color vision deficiency
// (Deuteranopia, Protanopia, Tritanopia) and one that tells its colors apart
// by lightness alone (Monochrome); Custom, eight colors of the user's. A
// pre-made palette has a value for light surfaces and one for dark surfaces
// of each of its eight colors, of one hue and chroma: each at least 3:1
// against its theme's surfaces, none of them a status hue (red, yellow, the
// success's green) or an olive (docs/ui-conventions.md, "Colors"), and the
// eight told apart under the deficiency it is made for (the unit test
// component_palettes checks it). Custom's colors are the same on both.
// None (mitcad#4122, GitHub mitcad/Mitcad#1387): no component colors in
// the chrome (componentColorsShown below); where a component's color is
// still drawn (View › Component Colors, the section caps, the Browser's
// Color ▸ menu, the active component's row tint), Default's.
enum class ComponentPalette { Default, Deuteranopia, Protanopia, Tritanopia, Monochrome, Custom, None };
inline constexpr int kComponentPaletteSize = 8;
// The palette's settings value ("default", "deuteranopia", "protanopia",
// "tritanopia", "monochrome", "custom", "none") and back; an unknown value
// is Default.
QString componentPaletteId(ComponentPalette palette);
ComponentPalette componentPaletteFromId(const QString& id);
// Every palette, in the order Preferences lists them.
const std::vector<ComponentPalette>& allComponentPalettes();
// A palette's color of `index` (cycling) on a light or a dark surface,
// whichever palette is in effect; Custom's are the colors in effect
// (customComponentColors), Default's where it has none; None's are
// Default's.
QColor componentPaletteColor(ComponentPalette palette, int index, bool dark);
// Whether the chrome shows the components' colors (mitcad#4122): the
// Browser's bars, the timeline's bands, the History list's bars and the
// timeline search's swatches; false while None is in effect.
bool componentColorsShown();
// The palette in effect and Custom's eight colors (Default's until set;
// opaque, a missing or invalid one Default's). The application sets them
// from the settings at its start and on every change
// (view/ComponentColorsPreference.hpp); nothing else does.
void setComponentPalette(ComponentPalette palette, const std::vector<QColor>& custom);
ComponentPalette componentPalette();
std::vector<QColor> customComponentColors();
// The command panel's selection inputs' colors in order, for the view background.
inline constexpr int kCommandInputPaletteSize = 8;
QColor commandInputColor(int index, bool darkBackground = false);

// How much of an object shows in a state that dims it (suppressed, rolled
// back), on both frontends.
inline constexpr double kStateDimOpacity = 0.35;

// The contrast ratio of two opaque colors (WCAG 2.2): 1 to 21.
double contrastRatio(const QColor& a, const QColor& b);

// The least contrast of a hover against the hovered object's resting color
// (docs/ui-conventions.md, Colors rules 5 and 12; mitcad#3180).
inline constexpr double kHoverContrast = 3.0;
// The hover's color in the 3D view over an object drawn in `resting` while
// a command's selection input is active (mitcad#3180): the input's `wanted`
// color when it is at least kHoverContrast against `resting`, else the
// view's `hover`; where that too is under it (the datums' orange), `hover`
// made darker on a light object, lighter on a dark one, just far enough.
QColor readableHoverColor(const QColor& wanted, const QColor& resting, const QColor& hover);
// The outline of what a command takes away whole (Delete, mitcad#8152), over
// its body drawn in `resting`: PreviewRemove where it is at least
// kHoverContrast against that color, else made darker on a light body and
// lighter on a dark one, just far enough (as readableHoverColor).
QColor takenAwayOutline(const QColor& resting, bool darkBackground = false);

// Colours for text on the palette's window or base: dark red, amber and blue
// on a light palette, lighter ones on a dark palette. The accent colour is
// the system's on macOS (the palette's Accent role, which the Docked chrome
// sets to the action colour), the action colour elsewhere.
QColor errorColor(const QPalette& palette = QGuiApplication::palette());
QColor warningColor(const QPalette& palette = QGuiApplication::palette());
QColor accentColor(const QPalette& palette = QGuiApplication::palette());
// Text on accentColor (mitcad#2727): the AccentText role (white on the light
// theme's accent, near black on the dark theme's light one), not the
// palette's HighlightedText, which the platform's palette keeps white; the
// palette's under the 0.48 macOS presentation, whose accent is the system's.
QColor accentTextColor(const QPalette& palette = QGuiApplication::palette());

// The icons' action blue (mitcad#230): #5aa2ff on a dark palette, #1a6ee0
// on a light one. The Docked chrome's one accent colour (mitcad#251), for
// the selection, the focus and the timeline's marker.
QColor actionColor(const QPalette& palette = QGuiApplication::palette());

// The material of the cards that float over the 3D view (macOS): a
// translucent fill (the window colour, about 85% opaque on a light palette,
// 80% on a dark one), a hairline border and the colour of the shadow below.
QColor cardFillColor(const QPalette& palette = QGuiApplication::palette());
// The role of a quiet text on content that a Floating card can hold (a
// hint, a section heading, a summary; mitcad#6416): TextSecondary in the
// Docked layout, whose panels are solid; TextHidden in the Floating one,
// where the view shows through the card: over a light view TextSecondary
// has about 4.3:1 on the dark theme's card, TextHidden at least 4.5:1 over
// every view background. The same colour on the light theme.
ColorRole quietTextRole();
QColor cardBorderColor(const QPalette& palette = QGuiApplication::palette());
QColor cardShadowColor(const QPalette& palette = QGuiApplication::palette());

// Sets a style sheet of a widget whose format has the error colour (or the
// warning colour) where it says %1, e.g. "color: %1;", for the palette of
// what it sits on (its first ancestor with an opaque background, else the
// application's; mitcad#961), and keeps it in step
// with it: it is set again when the palette or the parent changes.
// A format without %1 is set as it is; an empty one clears the style sheet.
// Call it again to change the format.
// While the format colours the text ("color: %1"), the widget's dynamic
// property kSemanticTextToneProperty is "error" or "warning", for presenters
// that do not paint Qt style sheets (the AppKit dialogs).
inline constexpr char kSemanticTextToneProperty[] = "semanticTextTone";
void setErrorStyleSheet(QWidget* widget, const QString& format = QStringLiteral("color: %1;"));
void setWarningStyleSheet(QWidget* widget, const QString& format = QStringLiteral("color: %1;"));
// The same with a second role's colour where the format says %2, kept in
// step with the palette too (mitcad#1152: a message box's fill, e.g.
// "color: %1; background: %2;" with ColorRole::ErrorFill, kept the old
// theme's fill under the new theme's text).
void setErrorStyleSheet(QWidget* widget, const QString& format, ColorRole fill);
void setWarningStyleSheet(QWidget* widget, const QString& format, ColorRole fill);
// The same with any role's color (mitcad#1041), e.g. the bound state's text.
void setRoleStyleSheet(QWidget* widget, ColorRole role, const QString& format = QStringLiteral("color: %1;"));
// The same with a second role's colour where the format says %2
// (mitcad#2691: a bound field's BoundText on its BoundFill).
void setRoleStyleSheet(QWidget* widget, ColorRole role, const QString& format, ColorRole second);

// The accent in a palette the platform gave (mitcad#5565): `palette`'s
// Highlight, HighlightedText and Accent, in every group, set to
// themePalette's of the palette's own scheme (light or dark by
// isDarkPalette): the selection, the selected text, the focus rings and a
// slider's filled part in the accent (Action with AccentText), whatever the
// platform's highlight is (the GTK theme's orange in its light scheme).
// IconSizeStyle applies it to every palette Qt takes from the platform
// (polish(QPalette&)) except on macOS, whose chrome follows the system's
// accent (docs/ui-conventions.md, Colors rule 10).
void setAccentHighlight(QPalette& palette);
// Whether `palette`'s Highlight, HighlightedText and Accent of the active
// and the inactive group are themePalette's of its scheme; else the first
// that is not, as "Highlight (active) #e95420, not #1a6ee0" (for tests).
QString accentHighlightProblem(const QPalette& palette);

// `button`, a checkable tool button with a folding arrow, drawn as a
// flat section heading (docs/ui-conventions.md, Typography; mitcad#5665):
// its text beside its 9 px arrow at 0.85 of its font, DemiBold, in
// quietTextRole() (kept in step with the theme), no box or fill in any state,
// checked (unfolded), hovered or pressed, as the command panel's section
// headings are drawn. Its checked state, its arrow and its signals are the
// caller's.
void setSectionHeadingStyle(QToolButton* button);

} // namespace mitcad
