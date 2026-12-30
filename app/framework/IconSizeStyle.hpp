// SPDX-License-Identifier: MIT
#pragma once

// MitCad's proxy around the application's style: Preferences › Display ›
// Icon size (mitcad#1556) for the icons that Qt's style sizes (mitcad#1561),
// and the highlighted row of a pop-up list as the States convention's band
// (docs/ui-conventions.md, mitcad#2084).
//
// Icon size: IconSizeStyle multiplies the style's icon pixel metrics
// (iconSizeMetric) by Icon size, as uiIconSize does the code's own sizes:
// menus, tool buttons, combo boxes and item views without an icon size of
// their own, a line edit's actions and clear button, tab bars and message
// boxes. At 100 % the metrics are the style's own. For a widget of a
// command's panel they are multiplied by Command panel icon size instead,
// where one is chosen (mitcad#7665, framework/PanelIcons.hpp).
//
// Pop-up lists: the row a drop-down's list (a QComboBox's, editable or
// not), a completer's list or another list in a pop-up window (Command
// Search) highlights is a band of the accent inset 2 px with the control
// radius (paintRowBand), with the row's text in its usual colour, instead
// of the style's square band in the system's highlight colour. Qt draws
// these rows through the combo box's or the view's style (a combo box's
// menu-like list as CE_MenuItem with the combo box as the widget, the
// others as CE_ItemViewItem and PE_PanelItemViewRow with the view), so
// every such list follows it in either theme and layout, with no delegate
// of its own. A list outside a pop-up window keeps the style's look.
//
// Where it is used:
//   - The application's style: MitCad runs its style (the platform's, the
//     shared macOS UI's or the one Windows 10's app mode chose) inside an
//     IconSizeStyle at every Icon size (applyIconSizeToApplicationStyle,
//     after applyTextAndIconSize; until mitcad#2084 only at an Icon size
//     other than 100 %). Code that replaces the application's style later
//     (WindowsTheme's light and dark app mode) does it with
//     setApplicationStyle, which wraps the new style in the same way.
//   - A widget's own style made from the application's (WindowStyle's
//     GapStyle for the main window, the macOS tool buttons and dialog
//     buttons) derives from IconSizeStyle and is made from
//     applicationStyleKey(): a proxy style has no name() of its own, so
//     QApplication::style()->name() is empty while the application's style
//     is wrapped.
// Like the rest of Icon size it is applied when MitCad starts.
//
// The popups' border (mitcad#2081): over Qt's portable style (QFusionStyle:
// Linux, Windows 10's dark app mode, or chosen with `-style`) IconSizeStyle
// also draws the 1 px frame of every popup in the theme's PopupBorder role
// (light or dark by isDarkPalette of the palette it is drawn with), the
// fill staying the palette's: the style's own frame, the window's colour
// darkened, is about 1.2:1 against a dark panel. The frames it draws over:
// PE_PanelMenu and PE_FrameMenu (menus, context menus and submenus; a combo
// box's drop-down list, whose container the style draws as a menu panel)
// and PE_Frame of a popup window (a completer's list, the combo box's
// container). The widget-local styles above, made from the same key, draw
// the border too. Over other styles (windows11, windowsvista, macOS)
// nothing is drawn. A highlighted pop-up row's band is inset inside the
// list, so it leaves the border whole.
//
// Fields, indicators and the primary button (mitcad#2727): over Qt's
// portable style too (the shared Qt UI on macOS, Linux, Windows 10's dark
// app mode), whose outlines are the window's colour darkened (about 1.1:1
// on a dark window, 2:1 on a light one):
//   - a text field's frame (PE_FrameLineEdit), a spin box's (CC_SpinBox
//     with a frame) and a text edit's (PE_Frame of a QTextEdit or a
//     QPlainTextEdit) in the FieldBorder role while it has no focus (the
//     style's focus ring stays);
//   - the check box's and the radio button's indicator drawn whole: the
//     field's fill, a 1 px ring in FieldBorder (the accent with the
//     keyboard's focus), the check mark, the dash of a partly checked box
//     or the radio's dot in the text colour; also in item views and menus,
//     which draw them through the same primitives;
//   - the primary button (docs/ui-conventions.md, Buttons): the accent fill
//     with the label in accentTextColor (AccentText), lighter under the
//     pointer and darker pressed. Primary is the push button marked with
//     markPrimaryButton (mac::styleDialogButtons marks a dialog's primary
//     and its other buttons on every platform), else the default button
//     (DefaultButton: the one Return presses, a message box's).
// Mnemonics: on macOS, which has no mnemonic convention and where Qt takes
// no Alt shortcuts, SH_UnderlineShortcut is 0, so that no label or button
// shows an underlined letter; elsewhere it is the base style's.
//
// Menus (mitcad#5565): a menu's highlighted row (a menu bar's menu, a
// context menu, a submenu) is the same band of the accent as a pop-up
// list's, with the row's text in its usual colour, on every style and in
// both themes and layouts, never the style's square band. And the accent
// itself: the palette Qt takes from the platform, and the platform's
// palettes of widget classes (Qt's GTK theme gives menus, text fields and
// item views palettes of their own), get MitCad's accent as their
// Highlight, HighlightedText and Accent (polish(QPalette&),
// setAccentHighlight), so that a selection, selected text, a focus ring and
// a slider's filled part are never the system's highlight colour (the GTK
// theme's orange in its light scheme). Not on macOS, whose chrome follows
// the system's accent (docs/ui-conventions.md, Colors rule 10). A palette
// set explicitly (MitCad's own, themePalette) has the accent already.
//
// Submenus (mitcad#2998, GitHub #997): SH_Menu_SubMenuDontStartSloppyOnLeave
// is 1 on every platform, so that an open submenu stays open while the
// pointer is off every menu and back (the ☰ menu's File while the pointer
// strays); another entry of its menu, a command, a key or a click outside
// closes it as before. A menu reads the hint as it is made, from the
// application's style then (tests/submenu_stray_pointer.cpp).
//
// Scroll bars on a card (mitcad#5571, docs/ui-conventions.md "Corners"): a
// scroll bar inside a Floating card (an ancestor up to its window marked
// with kCardMaterialProperty, which GlassCard sets) paints no track of its
// own: the card's material shows through it, and the scroll area's corner
// between two bars is not filled either. Over Qt's portable style the bar
// is drawn whole here: the handle a rounded bar of the text color (about
// a third opaque, more under the pointer and pressed), the arrows a small
// triangle on no fill (a light tint of the control radius under the
// pointer); its parts stay where the style puts them, so that a click
// does what it did. Over another style the style's own arrows and handle,
// without the track. A style whose bars are transient (macOS) draws its
// own. On a bare card (the Browser's Rows background, mitcad#419), where
// no material is behind the content, the bar gets a box of the card's
// material of its own, with the control radius, as each row does.
//
// Dialog buttons (mitcad#5569): SH_DialogButtonBox_ButtonsHaveIcons is 0 on
// every platform, so that a button box's or a message box's standard
// buttons (OK, Cancel, Apply, Close, …) are text only, as
// docs/ui-conventions.md's Buttons say; Qt's GTK platform theme gave them
// its red cross and green check (tests/icon_size_style.cpp).

#include <QProxyStyle>
#include <QPushButton>
#include <QString>

class QPainter;
class QPalette;
class QRect;
class QStyleOption;
class QStyle;
class QWidget;

namespace mitcad {

class IconSizeStyle : public QProxyStyle {
public:
  // Takes `base` (made from a key by QStyleFactory; null: Qt's default).
  explicit IconSizeStyle(QStyle* base = nullptr);

  int pixelMetric(PixelMetric metric, const QStyleOption* option = nullptr,
                  const QWidget* widget = nullptr) const override;
  void drawControl(ControlElement element, const QStyleOption* option, QPainter* painter,
                   const QWidget* widget = nullptr) const override;

  // The base style's primitive (a pop-up list's selected row background
  // without its highlight), then the popups' border over a popup's frame
  // when the base style is Qt's portable style (popupBorderStyle); no fill
  // in a scroll area's corner on a card (mitcad#5571).
  void drawPrimitive(PrimitiveElement element, const QStyleOption* option, QPainter* painter,
                     const QWidget* widget = nullptr) const override;

  // The base style's spin box, then its frame in FieldBorder (mitcad#2727);
  // a scroll bar on a card without its track (mitcad#5571).
  void drawComplexControl(ComplexControl control, const QStyleOptionComplex* option, QPainter* painter,
                          const QWidget* widget = nullptr) const override;

  // No underlined letters on macOS (SH_UnderlineShortcut 0); a submenu
  // kept open while the pointer is off the menus
  // (SH_Menu_SubMenuDontStartSloppyOnLeave 1); a dialog's standard buttons
  // without the platform's icons (SH_DialogButtonBox_ButtonsHaveIcons 0,
  // mitcad#5569); the rest the base style's.
  int styleHint(StyleHint hint, const QStyleOption* option = nullptr, const QWidget* widget = nullptr,
                QStyleHintReturn* returnData = nullptr) const override;

  // The base style's, then the accent in the palette (setAccentHighlight,
  // mitcad#5565) but on macOS. Qt polishes with the application's style the
  // palette it takes from the platform and the platform's palettes of
  // widget classes (the GTK theme's menus, fields and lists).
  using QProxyStyle::polish;
  void polish(QPalette& palette) override;

private:
  // A scroll bar on a card (cardScrollBarBack not None), see above.
  void drawCardScrollBar(const QStyleOptionComplex* option, QPainter* painter, const QWidget* widget,
                         bool box) const;

  // The base style computes some icon metrics from others through its
  // proxy (a tab bar's or a list view's from the small icon size): those
  // nested queries are answered unscaled, so that the size is multiplied
  // once.
  mutable int m_depth = 0;
};

// The icon pixel metrics that Icon size multiplies.
bool iconSizeMetric(QStyle::PixelMetric metric);

// The key QStyleFactory makes `style` from: its name(), or the name of the
// style inside it when it is a proxy (IconSizeStyle, GapStyle); empty when
// none is known.
QString styleKey(const QStyle* style);

// Whether `style` (or the style inside it, through proxies) is Qt's
// portable style (QFusionStyle), over which IconSizeStyle draws the popups'
// border.
bool popupBorderStyle(const QStyle* style);

// Whether `element`, drawn for `widget`, is a popup's frame: a menu's panel
// or frame, or the frame of a popup window.
bool popupFrameElement(QStyle::PrimitiveElement element, const QWidget* widget);

// The popups' border: the 1 px band inside `rect` in PopupBorder, light or
// dark by `palette`.
void drawPopupBorder(QPainter* painter, const QRect& rect, const QPalette& palette);

// The key of the application's style, through Icon size's proxy.
QString applicationStyleKey();

// The application's style replaced by the style of `key`, inside an
// IconSizeStyle. False (and nothing replaced) when Qt has no style of that
// key.
bool setApplicationStyle(const QString& key);

// After applyTextAndIconSize, before the first window: the application's
// style inside an IconSizeStyle. Returns what it did for the start-up's log
// ("windows11 with the style's icons at 100%", "windows11 with the style's
// icons at 150%"; "windows11, not wrapped (Qt has no style of that name)").
QString applyIconSizeToApplicationStyle();

// True when the application's style is inside an IconSizeStyle.
bool applicationStyleWrapped();

// True when `widget` is a list in a pop-up window (a drop-down's list, a
// completer's, Command Search's), whose highlighted row IconSizeStyle
// paints as the accent's band.
bool popupList(const QWidget* widget);

// Fields, indicators and the primary button (mitcad#2727), see above.
//
// The push button's property that marks it as its dialog's primary button
// (true) or as one that is not, even while it is the default one (false),
// for IconSizeStyle's accent fill; set by markPrimaryButton (in the header,
// for the header-only dialog helpers).
inline constexpr char kPrimaryButtonProperty[] = "mitcadPrimaryButton";
inline void markPrimaryButton(QPushButton* button, bool primary) {
  if (button != nullptr) {
    button->setProperty(kPrimaryButtonProperty, primary);
    button->update();
  }
}

// Whether a push button drawn with `option` for `widget` is the primary
// one: enabled, not flat, and marked (markPrimaryButton), else the default
// button.
bool primaryButton(const QStyleOption* option, const QWidget* widget);

// Whether `element`, drawn for `widget`, is a field's frame that
// IconSizeStyle draws in FieldBorder: a text field's, or a text edit's.
bool fieldFrameElement(QStyle::PrimitiveElement element, const QWidget* widget);

// A field's 1 px frame inside `rect` in FieldBorder (light or dark by
// `palette`), with the corners of the portable style's fields.
void drawFieldFrame(QPainter* painter, const QRect& rect, const QPalette& palette);

// Scroll bars on a card (mitcad#5571), see above.
//
// The property of a widget whose content sits on a card: true while the
// card's material is behind its content (GlassCard), false while it is
// bare (GlassCard::setBare: no material behind the content).
inline constexpr char kCardMaterialProperty[] = "mitcadCardMaterial";
// What is behind a scroll bar (or a scroll area's corner) drawn for
// `widget`: by the first ancestor up to its window, the widget itself
// included, that has kCardMaterialProperty.
enum class CardScrollBarBack {
  None,     // not on a card: the style's own bar
  Material, // the card's material: no track
  Box,      // a bare card: no track, a box of the material of its own
};
CardScrollBarBack cardScrollBarBack(const QWidget* widget);

} // namespace mitcad
