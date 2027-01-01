// SPDX-License-Identifier: MIT
#include "BrowserPanel.hpp"
#include "BrowserRows.hpp"
// The design policy's badge on component rows (mitcad#4042).
#include "BrowserPolicy.hpp"
// The shape badge on a bent board's row.
#include "BrowserBoard.hpp"
#include "DeleteRows.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdlib>
#include <functional>
#include <initializer_list>
#include <iterator>
#include <optional>
#include <utility>
#include <vector>

#include <QApplication>
#include <QByteArray>
#include <QCursor>
#include <QDir>
#include <QFont>
#include <QFontMetrics>
#include <QJsonArray>
#include <QJsonObject>
#include <QAction>
#include <QContextMenuEvent>
#include <QLineEdit>
#include <QHelpEvent>
#include <QIconEngine>
#include <QItemSelectionModel>
#include <QKeyEvent>
#include <QMenu>
#include <QMouseEvent>
#include <QPainter>
#include <QPen>
#include <QPersistentModelIndex>
#include <QRegularExpression>
#include <QScrollBar>
#include <QSet>
#include <QSignalBlocker>
#include <QStyledItemDelegate>
#include <QTimer>
#include <QToolTip>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVBoxLayout>
#include <QVariant>
#include <QtLogging>

#include "../agent/PrivateMark.hpp"
#include "../framework/BusyTurns.hpp"
#include "../framework/ChromeStyle.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/KeyPosition.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../mcp/LogNames.hpp"
#include "../view/ViewToolTip.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/ParameterField.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/TestSync.hpp"
#include "../framework/Theme.hpp"
#include "../framework/WindowStyle.hpp"
#include "../files/DesignPresetIcons.hpp"
#include "../files/ExportOnSaveText.hpp"
#include "Bindings.hpp"
#include "BrowserNotebook.hpp"
#include "BrowserVariants.hpp"
#include "CamRows.hpp"
#include "EyeSwipe.hpp"
#include "ComponentColors.hpp"
#include "ComponentOrigin.hpp"
#include "FeatureStatus.hpp"
#include "SelectionSets.hpp"
#include "../view/CenterOfMass.hpp"
#include "../view/OriginPlaneNames.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/UserText.hpp"
#include "../cam/CamManualCode.hpp"
#include "../cam/CamMessages.hpp"
#include "../cam/CamPatterns.hpp"
#include "../commands/SurfaceAnalysis.hpp"
#include "../simulate/FlowStudy.hpp"
#include "../simulate/LoadCases.hpp"
#include "../simulate/SelfContact.hpp"
#include "../simulate/SimulationUnits.hpp"

namespace mitcad {
namespace {

// Delete deletes; on macOS the delete key of the keyboard (Backspace) too.
bool isDeleteKey(int key) {
#ifdef Q_OS_MACOS
  return key == Qt::Key_Delete || key == Qt::Key_Backspace;
#else
  return key == Qt::Key_Delete;
#endif
}

// One column: the tree's indentation and arrows, then each row's light
// bulb, icon, name and (components) radio button, drawn by BrowserDelegate.
constexpr int kName = 0;
// A row's light bulb (whether it shows) and a component's radio button
// (whether it is active); none when not set.
constexpr int kEyeRole = Qt::UserRole + 1;
constexpr int kRadioRole = Qt::UserRole + 2;
// A feature row whose result is in other components than its sketch
// (mitcad#177): their names.
constexpr int kLinkedRole = Qt::UserRole + 3;
// A row whose item follows expressions (mitcad#862): how many of its
// properties do, shown as the fx badge after its name (`fx 3`).
constexpr int kBindingsRole = Qt::UserRole + 4;
// The light bulb's tooltip of a row that follows a Show When condition and
// of a folder that holds such rows (mitcad#863), in place of Hide / Show.
constexpr int kEyeTipRole = Qt::UserRole + 8;
// A row that follows a Show When condition itself (mitcad#863): its bulb
// has the small fx badge; a folder's never has.
constexpr int kEyeBoundRole = Qt::UserRole + 9;
// A body row's Make tab marker (mitcad#1049): what of its material and
// print settings differs from its component's, the marker's tooltip;
// empty without one.
constexpr int kMakeRole = Qt::UserRole + 10;
// A transparent body or component (mitcad#1093): its light bulb, while on,
// is the half-open eye.
constexpr int kEyeTransparentRole = Qt::UserRole + 11;
// A row's name colour role (a ColorRole as an int, mitcad#1104; see
// setNameRole).
constexpr int kTextRole = Qt::UserRole + 12;
// A sketch row under a feature's row (mitcad#1699) whose sketch several
// features use: how many, drawn as the shared mark on its icon.
constexpr int kSharedRole = Qt::UserRole + 13;
// A row whose light bulb is on but which Isolate leaves out (mitcad#1700):
// its bulb is the closed eye, dimmed, so that it differs from a row hidden
// by its own light bulb.
constexpr int kEyeIsolatedRole = Qt::UserRole + 14;
// A row marked as the owner of what is selected in the view (mitcad#1704):
// its body, sketch or occurrence; true, else none.
constexpr int kOwnerMarkRole = Qt::UserRole + 15;
// The colour of the bar at a row's left (mitcad#1876): its component's, as
// the timeline's band under the component's features (ComponentColors.hpp);
// none for a row of no component.
constexpr int kComponentColorRole = Qt::UserRole + 16;
// A row whose light bulb is on but which a hidden occurrence above it hides
// (mitcad#1995): that occurrence's name. Its bulb is the closed eye, dimmed
// as Isolate's, its tooltip names the occurrence.
constexpr int kEyeParentRole = Qt::UserRole + 17;
// The text a rename starts with when it is not the row's label
// (mitcad#2692): an occurrence row's component name, `Bracket` on the row
// `Bracket:2`, a mount frame's joint origin's, `mount:end_a` on the row
// `End A` (mitcad#7050); none for every other row.
constexpr int kEditNameRole = Qt::UserRole + 18;
// An occurrence row of a component's variants or of a component that keeps
// values per occurrence (mitcad#2691): the name its text shows
// ("Cable box:2", or ":2" under its family's row; BrowserVariants.hpp) and
// what follows it (a dash and "Label = Shelf A"), which a rename in place
// leaves out; its text is elided in the middle, so that the values stay in
// sight.
constexpr int kValuesRole = Qt::UserRole + 19;
// A configurable component's row (mitcad#2778; mitcad#2865: one with
// options to change, the `components` query's `has_options`): the gear
// after its name, shown while the pointer is over the row or the row is selected,
// which opens its options' card.
constexpr int kOptionsRole = Qt::UserRole + 20;
// A row whose item is itself isolated: a component's occurrence
// (mitcad#3243) or a body in its occurrence (mitcad#3604). The isolated
// marker, the filter icon in the accent colour, left of its eye; the
// marker's tooltip ("Isolated component", "Isolated body"), none without
// one.
constexpr int kIsolatedTargetRole = Qt::UserRole + 21;
// A feature row of the Features folder (mitcad#3199): how many sketch rows
// are under it, its first children; its sketch buttons while they are on
// (BrowserPanel::setSketchButtons). None on other rows.
constexpr int kSketchButtonsRole = Qt::UserRole + 22;
// A body's or a sketch's row whose Selectable is off in its occurrence
// (mitcad#3244): the unselectable marker, the crossed pointer in the accent
// colour, left of its eye, in the isolated marker's place; left of the
// isolated marker on a row that has both (mitcad#3604). Its value says why
// (mitcad#5140): kUnselectableOwn for the row's own entry, kUnselectableInside
// for a placed component's row with something inside it left out.
constexpr int kUnselectableRole = Qt::UserRole + 23;
constexpr int kUnselectableOwn = 1;
constexpr int kUnselectableInside = 2;
// A row at one end of a geometry link between components (mitcad#3288): the
// lines its marker's tooltip lists ("Uses Extrude1 in Bracket:1", "Used by
// Sketch2 in Plate:1"), one per counterpart; none without one.
constexpr int kGeometryLinksRole = Qt::UserRole + 24;
// A placed component's row whose Assembly Pose is not its default
// (mitcad#3494, BrowserNode::assemblyPose): "on" or "as_built", its marker
// left of its eye in the isolated marker's place when that slot is free.
constexpr int kAssemblyPoseRole = Qt::UserRole + 25;
// A linked component's row (mitcad#3617, BrowserPanel::setLinkedRows): the
// control in its Activate radio button's place, a LinkedControl as an int
// (Unavailable: the radio button disabled; EditInPlace: the Edit in Place
// button), and that control's tooltip; none on other rows.
constexpr int kLinkedControlRole = Qt::UserRole + 26;
constexpr int kLinkedTipRole = Qt::UserRole + 27;
// A component's or a body's row whose name may be given by a text formula
// (mitcad#3861): its formula (empty: a literal name) and why its name is
// not the formula's value now (empty: it is), for Rename's fx; none on
// other rows.
constexpr int kNameFormulaRole = Qt::UserRole + 28;
// A component's row and the Root row (mitcad#4042): its design policy's
// badge kind (BrowserPolicy.hpp: hybrid, part, assembly, custom) and the
// badge's tooltip; none on other rows. Shown while setShowDesignPolicy is
// on.
constexpr int kPolicyRole = Qt::UserRole + 29;
constexpr int kPolicyTipRole = Qt::UserRole + 30;
// A row whose name is gray (TextHidden) for being construction geometry,
// not for being hidden (a shown sketch's construction curve, mitcad#4126):
// true, its icon is not faded as a hidden row's is; else none.
constexpr int kConstructionGrayRole = Qt::UserRole + 31;
// The row of a board that a Bend Board bent: its shape now ("flat" or
// "bent", BrowserBoard.hpp), the badge after its name, which a click
// switches; none on other rows.
constexpr int kBoardRole = Qt::UserRole + 32;
// A row whose item has comments (mitcad#7223, BrowserPanel::setCommentMarks):
// the comments, its mark's tooltip; none on other rows.
constexpr int kCommentsRole = Qt::UserRole + 33;
// The letters of a board's name (of average width) that its shape badge
// leaves room for, or it gives way.
constexpr int kBoardNameRoom = 8;
// Every item data role of the rows, each a number of its own: two features
// that once shared one (mitcad#1143) misread each other's values, a
// transparent row's name painted red. A new role goes in this block and in
// this list.
constexpr int kRowRoles[] = {kEyeRole,      kRadioRole, kLinkedRole,         kBindingsRole, kEyeTipRole,
                             kEyeBoundRole, kMakeRole,  kEyeTransparentRole, kTextRole,     kSharedRole,
                             kEyeIsolatedRole, kOwnerMarkRole, kComponentColorRole, kEyeParentRole,
                             kEditNameRole, kValuesRole, kOptionsRole, kIsolatedTargetRole, kSketchButtonsRole,
                             kUnselectableRole, kGeometryLinksRole, kAssemblyPoseRole, kLinkedControlRole,
                             kLinkedTipRole, kNameFormulaRole, kPolicyRole, kPolicyTipRole,
                             kConstructionGrayRole, kBoardRole, kCommentsRole};
constexpr bool rowRolesDistinct() {
  for (std::size_t i = 0; i < std::size(kRowRoles); ++i) {
    for (std::size_t j = i + 1; j < std::size(kRowRoles); ++j) {
      if (kRowRoles[i] == kRowRoles[j]) {
        return false;
      }
    }
  }
  return true;
}
static_assert(rowRolesDistinct(), "two browser row roles share a number (mitcad#1143)");
// The roles a rebuild sets on the rows once they are all there, comparing
// them with what each row has (applyMakeMarkers, applyGeometryLinks,
// applyCommentMarks, applyOwnerMarks): a row that is kept keeps its value until then
// (mitcad#7018).
constexpr bool addedLater(int role) {
  return role == kMakeRole || role == kGeometryLinksRole || role == kCommentsRole || role == kOwnerMarkRole;
}

// The light bulb's tooltip of a row hidden with an occurrence above it
// (mitcad#1995): its name, and what a click does.
QString hiddenWithTip(const QString& parent) {
  return BrowserPanel::tr("Hidden with %1: click to show it").arg(parent);
}

// The fx badge's font and text (mitcad#862).
QFont bindingsFont(const QFont& font) {
  QFont badge = font;
  badge.setPointSizeF(
      std::max(6.0 * uiTextScale(), font.pointSizeF() > 0 ? font.pointSizeF() * 0.85 : 8.0 * uiTextScale()));
  badge.setWeight(QFont::DemiBold);
  badge.setItalic(false);
  return badge;
}
// The fx badge's colours (mitcad#862 review): dark text on a solid light
// fill (about 6.5:1), light text on a solid dark fill in a dark theme
// (about 9:1); opaque, so that a selected row's band does not thin them.
struct BindingsColors {
  QColor text;
  QColor fill;
};
BindingsColors bindingsColors(const QPalette& palette) {
  // The bound state's roles (mitcad#1041), by the base the rows sit on.
  const bool dark = palette.color(QPalette::Base).lightness() < 128;
  return {themeColor(ColorRole::BoundText, dark), themeColor(ColorRole::BoundFill, dark)};
}
QString bindingsText(int count) { return QStringLiteral("fx %1").arg(count); }
int bindingsWidth(const QFont& font, int count) {
  return QFontMetrics(bindingsFont(font)).horizontalAdvance(bindingsText(count)) + 10;
}
// A badge with a word, the design policy's (mitcad#4042) and a board's
// shape's: the fx badge's font, the word with the fx badge's padding.
int wordBadgeWidth(const QFont& font, const QString& word) {
  return QFontMetrics(bindingsFont(font)).horizontalAdvance(word) + 10;
}
int policyBadgeWidth(const QFont& font, const QString& kind) {
  return wordBadgeWidth(font, browserPolicyText(kind));
}
// The Make tab's marker's side (mitcad#1049): half an icon's.
int makeMarkSide(int iconSide) { return std::max(6, iconSide / 2); }
// The geometry link marker's side (mitcad#3288): three quarters of an
// icon's, compact beside the name and still read as a chain.
int linkMarkSide(int iconSide) { return std::max(10, iconSide * 3 / 4); }
// The sketch buttons of a feature row (mitcad#3199): a wider gap before the
// first than between the row's other parts, so that a click meant for the
// row does not open a sketch, and a small one between two buttons.
constexpr int kSketchButtonsLead = 12;
constexpr int kSketchButtonGap = 2;
// The width of `count` sketch buttons of `side`, one each, with `eyes` each
// followed by its sketch's Show eye, as wide (mitcad#7398).
int sketchButtonsWidth(int side, int count, bool eyes) {
  const int each = side + (eyes ? kSketchButtonGap + side : 0);
  return count * each + std::max(0, count - 1) * kSketchButtonGap;
}
// The width of the one button with the list of `count` sketches: a sketch's
// icon and the count after it, in the fx badge's font.
int sketchListWidth(const QFont& font, int side, int count) {
  return side + QFontMetrics(bindingsFont(font)).horizontalAdvance(QString::number(count)) + 4;
}
// The space between a light bulb and the icon, and between the name and
// the radio button.
constexpr int kGap = 4;
// The browser's width when it opens (mitcad#10).
constexpr int kDefaultWidth = 240;
// With the Rows background (mitcad#419), the room in a row's box after its
// name or radio button.
constexpr int kBoxPadding = 8;
// The indentation per level, which is also the width the style centres a
// branch's arrow in: the side panels' common one (framework/PanelTree.hpp).
constexpr int kIndentation = panel::kTreeIndentation;
// The component's colour bar at a row's left (mitcad#1876): as thick as the
// timeline's band under a feature (TimelineWidget's kBand, drawn 2.5 px), at
// the left edge of the room the style centres the row's arrow in (its 9 px
// arrow starts 3.5 px in), so before the arrow, the light bulb and the icon;
// a little shorter than the row, so that the bars of rows one under another
// read as one per row.
constexpr qreal kComponentBarLeft = 0.75;
constexpr qreal kComponentBarWidth = 2.5;
constexpr int kComponentBarInset = 3;

// A row's name in a state's or a level's colour: a hidden row's, a failed
// one's, a warned one's (the roles of mitcad#1041: the old fixed grey and
// red read about 3:1 and 2.2:1 on the light and the dark panel). The item
// keeps the colour role, which BrowserDelegate resolves when it paints the
// row, by the palette it is painted on (rowsPalette): a colour taken when
// the row was styled kept that theme's, so that after a switch to the dark
// theme a hidden row's light-theme grey stayed on the dark card and its
// name did not show (mitcad#1104). The role is kept under kTextRole.
void setNameRole(QTreeWidgetItem* item, ColorRole role) {
  item->setData(kName, kTextRole, static_cast<int>(role));
}
void clearNameRole(QTreeWidgetItem* item) { item->setData(kName, kTextRole, QVariant()); }
// The level's text role, the one noticeColor gives the colour of.
ColorRole noticeTextRole(NoticeLevel level) {
  switch (level) {
  case NoticeLevel::Error:
    return ColorRole::ErrorText;
  case NoticeLevel::Warning:
    return ColorRole::WarningText;
  case NoticeLevel::Success:
    return ColorRole::SuccessText;
  default:
    return ColorRole::InfoText;
  }
}
// The palette the rows are painted on, for a role's light or dark value:
// that of the view's first ancestor with an opaque background (a Docked
// panel's surface, the window), else the application's (a Floating card's
// material shows through), as setThemedStyleSheet picks it (mitcad#961).
QPalette rowsPalette(const QWidget* view) {
  for (const QWidget* up = view != nullptr ? view->parentWidget() : nullptr; up != nullptr;
       up = up->parentWidget()) {
    if (up->palette().color(QPalette::Window).alpha() == 255) {
      return up->palette();
    }
  }
  return QGuiApplication::palette();
}
// A name role's colour on the rows' palette (the delegate's and the log's).
QColor nameColor(ColorRole role, const QWidget* view) { return themeColor(role, rowsPalette(view)); }
// The role the Browser's own rows draw a hidden name in (mitcad#4676, GitHub
// mitcad/Mitcad#1612): on the Docked panel's solid surface TextHiddenDocked,
// a grey about 2.4:1 (dark) or 2.9:1 (light) apart from a shown name's Text;
// on a Floating card TextHidden, which keeps 4.5:1 on the card's see-through
// material over any view background and so cannot be dimmer. A Docked row on
// the active component's tint or the selection's band keeps TextHidden too
// (BrowserDelegate::shownNameRole, mitcad#4723).
ColorRole browserHiddenNameRole() {
  return chromeStyle() == ChromeStyle::Floating ? ColorRole::TextHidden : ColorRole::TextHiddenDocked;
}

// A row's name colour role (kTextRole, mitcad#1104) as a tone another
// presentation draws with its own colours (mitcad#1079,
// PresentationRow::tone): the same source as the Qt rows' colour.
QString rowTone(const QTreeWidgetItem* item) {
  const QVariant role = item->data(kName, kTextRole);
  if (!role.isValid()) {
    return QString();
  }
  switch (static_cast<ColorRole>(role.toInt())) {
  case ColorRole::ErrorText:
    return QStringLiteral("failed");
  case ColorRole::WarningText:
    return QStringLiteral("warning");
  case ColorRole::TextHidden:
    return QStringLiteral("dimmed");
  default:
    return QString();
  }
}

// The markers left of a row's eye, the one nearest the eye first: the
// isolated item's (`filter`: an isolated component's, mitcad#3243, or
// body's, mitcad#3604), then the unselectable item's (mitcad#3244,
// `select-off`). A body or a placed component that is both isolated and
// not selectable has both, the filter nearest the eye (mitcad#3604);
// empty: none.
QStringList rowMarkers(const QModelIndex& index) {
  QStringList markers;
  if (!index.data(kIsolatedTargetRole).toString().isEmpty()) {
    markers << QStringLiteral("filter");
  }
  if (index.data(kUnselectableRole).toBool()) {
    markers << QStringLiteral("select-off");
  }
  // The Assembly Pose marker (mitcad#3494) when neither is there, in the
  // isolated marker's place: the move arrows while an unjoined component
  // can be posed, the as-built mark while a joined one shows where it is
  // built.
  if (markers.isEmpty()) {
    const QString pose = index.data(kAssemblyPoseRole).toString();
    if (pose == QStringLiteral("on")) {
      markers << QStringLiteral("move");
    } else if (pose == QStringLiteral("as_built")) {
      markers << QStringLiteral("as-built-joint");
    }
  }
  return markers;
}

// The unselectable marker's tooltip (mitcad#3244, mitcad#5140): the row's
// own Selectable off, or (a component's row) something inside it.
QString unselectableMarkerTip(const QVariant& role) {
  return role.toInt() == kUnselectableInside ? BrowserPanel::tr("Something in it is not selectable in the view")
                                             : BrowserPanel::tr("Not selectable in the view");
}

// Whether a row's marker is its Assembly Pose marker (mitcad#3494), which a
// click turns off or on.
bool assemblyPoseMarker(const QModelIndex& index) {
  return index.data(kIsolatedTargetRole).toString().isEmpty() && !index.data(kUnselectableRole).toBool() &&
         !index.data(kAssemblyPoseRole).toString().isEmpty();
}

// The tooltip of the marker nearest a row's eye (Parts::isolated): the
// Assembly Pose marker's (mitcad#3494), else the isolated item's
// (mitcad#3243, mitcad#3604: "Isolated component", "Isolated body").
// `data`: the row's item data by role.
QString isolatedMarkerTip(const std::function<QVariant(int)>& data) {
  const QString isolated = data(kIsolatedTargetRole).toString();
  const QString pose = data(kAssemblyPoseRole).toString();
  if (isolated.isEmpty() && !data(kUnselectableRole).toBool() && !pose.isEmpty()) {
    // mitcad#3494: what the Assembly Pose shows, and what a click does. The
    // move arrows' (mitcad#7377) names the click's result alone: the pose is
    // kept, and the component may be where it is built already.
    return pose == QStringLiteral("on")
               ? BrowserPanel::tr("Click to turn off Assembly Pose and show the component as built")
               : BrowserPanel::tr("Assembly Pose off: shown where it is built. Click to turn it on");
  }
  return isolated;
}
QString isolatedMarkerTip(const QModelIndex& index) {
  return isolatedMarkerTip([&index](int role) { return index.data(role); });
}

// The row marker (mitcad#3243, mitcad#3244): the icon named `icon` in
// `ink`, the accent colour of the row's palette (the highlighted text's on
// a row the style highlights), in `rect`.
void paintIsolatedMarker(QPainter* painter, const QRect& rect, const QColor& ink, const QString& icon) {
  const qreal ratio = painter->device() != nullptr ? painter->device()->devicePixelRatioF() : 1.0;
  QPixmap mark = themeIcon(icon).pixmap(rect.size(), ratio);
  {
    QPainter tint(&mark);
    tint.setCompositionMode(QPainter::CompositionMode_SourceIn);
    tint.fillRect(mark.rect(), ink);
  }
  painter->drawPixmap(rect, mark);
}

// The design policy's badge (mitcad#4042) in `rect`: its word in the fx
// badge's font, on a pill told apart by more than hue, in the row's text
// colour: Component (the part preset) solid, the word in the theme's
// surface (the rows' palette may make its base transparent, as the Rows
// background does); Assembly outlined; Hybrid a faint fill; Drawing Only
// (mitcad#5815) outlined on a faint fill; Custom a dashed outline. `shown`:
// the word, another badge's in the same look (paintBoardBadge).
void paintPolicyBadge(QPainter* painter, const QStyleOptionViewItem& opt, const QRect& rect, const QString& kind,
                      const QString& shown) {
  const QColor text = opt.palette.color(QPalette::Text);
  const QRectF pill = QRectF(rect).adjusted(0.5, 0.5, -0.5, -0.5);
  const qreal radius = std::min<qreal>(4.0, pill.height() / 2);
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  QColor word = text;
  if (kind == QLatin1String("part")) {
    painter->setPen(QPen(text, 1.0));
    painter->setBrush(text);
    // The surface of the theme the text is for: light text, the dark
    // theme's (Text on Surface is at least 4.5:1 in both).
    word = themeColor(ColorRole::Surface, text.lightness() >= 128);
  } else if (kind == QLatin1String("hybrid")) {
    QColor fill = text;
    fill.setAlphaF(0.12f);
    painter->setPen(Qt::NoPen);
    painter->setBrush(fill);
  } else if (kind == QLatin1String("drawing")) {
    QColor fill = text;
    fill.setAlphaF(0.12f);
    painter->setPen(QPen(text, 1.0));
    painter->setBrush(fill);
  } else {
    QPen outline(text, 1.0);
    if (kind == QLatin1String("custom")) {
      outline.setStyle(Qt::DashLine);
      outline.setDashPattern({2.5, 2.0});
    }
    painter->setPen(outline);
    painter->setBrush(Qt::NoBrush);
  }
  painter->drawRoundedRect(pill, radius, radius);
  painter->setFont(bindingsFont(opt.font));
  painter->setPen(word);
  painter->drawText(rect, Qt::AlignCenter, shown);
  painter->restore();
}

// A bent board's badge in `rect`, drawn as the design policy's: Flat
// outlined, Bent on a faint fill.
void paintBoardBadge(QPainter* painter, const QStyleOptionViewItem& opt, const QRect& rect, const QString& shape) {
  paintPolicyBadge(painter, opt, rect,
                   shape == QLatin1String("flat") ? QStringLiteral("assembly") : QStringLiteral("hybrid"),
                   browserBoardText(shape));
}

// A component's row (an occurrence's, the Root's) given its design
// policy's badge and tooltip (mitcad#4042); none when the snapshot has no
// policy for it.
void markPolicy(QTreeWidgetItem* item, const DocumentSnapshot::Component* component) {
  const QString kind =
      component != nullptr ? browserPolicyKind(component->policyPreset, component->policyKnown) : QString();
  if (kind.isEmpty()) {
    item->setData(kName, kPolicyRole, QVariant());
    item->setData(kName, kPolicyTipRole, QVariant());
    return;
  }
  item->setData(kName, kPolicyRole, kind);
  item->setData(kName, kPolicyTipRole, browserPolicyTip(kind, component->policyOff));
}

// The opacity of a faded part of a row: the dimmed light bulb (mitcad#1700)
// and a hidden row's icon (mitcad#4126, FadedIconEngine).
constexpr qreal kFadedOpacity = 0.4;

// A light bulb before a row's icon, drawn as one decoration, so that the
// style lays out and highlights the row as it does any other.
class EyeIconEngine : public QIconEngine {
public:
  // `bulb`: the bulb's icon name (eye, eye-off, eye-half), which the icon
  // gives as its name (QIcon::name), for the unit test (mitcad#1143).
  EyeIconEngine(QIcon eye, QIcon icon, QString bulb)
      : m_eye(std::move(eye)), m_icon(std::move(icon)), m_bulb(std::move(bulb)) {}

  // A dimmed bulb (mitcad#1700: a row that only Isolate hides) gives
  // "eye-isolated" as its name.
  QString iconName() override { return m_dimmed ? QStringLiteral("eye-isolated") : m_bulb; }

  void setDimmed() { m_dimmed = true; }

  // The row markers' slots before the bulb (mitcad#3243; two while a row
  // has both markers, mitcad#3604), the bulb and the icon after them; the
  // markers `icons` in them in `ink`, the first in the slot nearest the
  // bulb (none: the slots empty).
  void setMarkerSlots(int slotCount, const QColor& ink, const QStringList& icons) {
    m_slots = slotCount;
    m_marker = ink;
    m_markerIcons = icons;
  }

  // The bulb of a row that follows a Show When condition (mitcad#863): the
  // whole plain bulb (open or closed eye) with a small fx badge in its lower
  // right corner, outlined in the accent colour as the row's fx badge
  // (mitcad#862), on the view's base colour, with darker text.
  void setBadge(const QColor& accent, const QColor& base, const QColor& text) {
    m_badge = true;
    m_accent = accent;
    m_base = base;
    m_text = text;
  }

  void paint(QPainter* painter, const QRect& rect, QIcon::Mode mode, QIcon::State state) override {
    const int side = rect.height();
    int left = rect.left();
    // The markers right-aligned to the bulb, the first nearest it.
    for (int i = 0; i < m_markerIcons.size() && i < m_slots; ++i) {
      const int slot = m_slots - 1 - i;
      paintIsolatedMarker(painter, QRect(left + slot * (side + kGap), rect.top(), side, side), m_marker,
                          m_markerIcons.at(i));
    }
    left += m_slots * (side + kGap);
    const QRect eye(left, rect.top(), side, side);
    if (m_dimmed) {
      painter->save();
      painter->setOpacity(painter->opacity() * kFadedOpacity);
      m_eye.paint(painter, eye, Qt::AlignCenter, mode, QIcon::Off);
      painter->restore();
    } else {
      m_eye.paint(painter, eye, Qt::AlignCenter, mode, QIcon::Off);
    }
    if (m_badge) {
      paintBadge(painter, eye);
    }
    // Without a row icon: the eye alone, in the right column (mitcad#2223).
    if (!m_icon.isNull()) {
      m_icon.paint(painter, QRect(rect.right() + 1 - side, rect.top(), side, side), Qt::AlignCenter, mode,
                   state);
    }
  }

  QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override {
    QPixmap pixmap(size);
    pixmap.fill(Qt::transparent);
    QPainter painter(&pixmap);
    paint(&painter, QRect(QPoint(), size), mode, state);
    return pixmap;
  }

  QIconEngine* clone() const override {
    auto* copy = new EyeIconEngine(m_eye, m_icon, m_bulb);
    if (m_badge) {
      copy->setBadge(m_accent, m_base, m_text);
    }
    copy->m_dimmed = m_dimmed;
    copy->m_slots = m_slots;
    copy->m_marker = m_marker;
    copy->m_markerIcons = m_markerIcons;
    return copy;
  }

private:
  // The badge in the eye's lower right corner, reaching a little into the
  // gap before the row's icon, so that it covers only the eye's corner.
  void paintBadge(QPainter* painter, const QRect& eye) const {
    const int height = std::max(7, eye.height() / 2);
    const int width = std::max(10, eye.width() * 3 / 4);
    const QRectF badge(eye.right() + 1 + kGap / 2 - width, eye.bottom() + 1 - height, width, height);
    const QRectF pill = badge.adjusted(0.5, 0.5, -0.5, -0.5);
    const qreal radius = pill.height() / 2;
    QColor tint = m_accent;
    tint.setAlphaF(0.14f);
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);
    painter->setPen(Qt::NoPen);
    painter->setBrush(m_base); // opaque: the eye does not show through
    painter->drawRoundedRect(pill, radius, radius);
    painter->setPen(QPen(m_accent, 1.0));
    painter->setBrush(tint);
    painter->drawRoundedRect(pill, radius, radius);
    QFont font = painter->font();
    font.setPixelSize(std::max(6, height - 2));
    font.setBold(true);
    font.setItalic(true);
    painter->setFont(font);
    painter->setPen(m_text);
    painter->drawText(badge, Qt::AlignCenter, QStringLiteral("fx"));
    painter->restore();
  }

  QIcon m_eye;
  QIcon m_icon;
  QString m_bulb;
  bool m_dimmed = false;
  int m_slots = 0;            // mitcad#3243, mitcad#3604: the markers' slots before the bulb
  QColor m_marker;            // the markers' ink
  QStringList m_markerIcons;  // their icons, the one nearest the bulb first (rowMarkers)
  bool m_badge = false;
  QColor m_accent;
  QColor m_base;
  QColor m_text;
};

// The icon of a feature row whose result is in another component than its
// sketch (mitcad#177): the feature's icon with a small component in its
// lower right corner.
class LinkedIconEngine : public QIconEngine {
public:
  LinkedIconEngine(QIcon icon, QIcon badge) : m_icon(std::move(icon)), m_badge(std::move(badge)) {}

  void paint(QPainter* painter, const QRect& rect, QIcon::Mode mode, QIcon::State state) override {
    m_icon.paint(painter, rect, Qt::AlignCenter, mode, state);
    const int side = std::max(6, rect.height() * 3 / 5);
    m_badge.paint(painter, QRect(rect.right() + 1 - side, rect.bottom() + 1 - side, side, side), Qt::AlignCenter,
                  mode, QIcon::Off);
  }

  QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override {
    QPixmap pixmap(size);
    pixmap.fill(Qt::transparent);
    QPainter painter(&pixmap);
    paint(&painter, QRect(QPoint(), size), mode, state);
    return pixmap;
  }

  QIconEngine* clone() const override { return new LinkedIconEngine(m_icon, m_badge); }

private:
  QIcon m_icon;
  QIcon m_badge;
};

// A row marked as the owner of what is selected in the view (mitcad#1704),
// and not selected itself: the first column's index has the mark.
bool ownerMarked(const QStyleOptionViewItem& option, const QModelIndex& index) {
  return index.column() == kName && !option.state.testFlag(QStyle::State_Selected) &&
         index.data(kOwnerMarkRole).toBool();
}

// The owner's mark (mitcad#1704) behind a row: an outline of the accent
// colour over a faint tint of it, without the selection's filled band, so
// that the two read apart. The outline is strong enough on a light and a
// dark surface and on the Floating card's material.
void paintOwnerMark(QPainter* painter, const QRectF& band, qreal radius, const QColor& accent) {
  QColor fill = accent;
  fill.setAlphaF(0.10f);
  QColor line = accent;
  line.setAlphaF(0.90f);
  constexpr qreal width = 1.5;
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(QPen(line, width));
  painter->setBrush(fill);
  painter->drawRoundedRect(band.adjusted(width / 2, width / 2, -width / 2, -width / 2), radius, radius);
  painter->restore();
}

// The active component's header tint (mitcad#2618) behind a row, where the
// selection's band would be: a fill of `tint` (BrowserDelegate::activeTintOf),
// nothing for an invalid one.
void paintActiveTint(QPainter* painter, const QRectF& band, qreal radius, const QColor& tint) {
  if (!tint.isValid() || band.isEmpty()) {
    return;
  }
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(Qt::NoPen);
  painter->setBrush(tint);
  painter->drawRoundedRect(band, radius, radius);
  painter->restore();
}
// The icon of a sketch row under a feature's row whose sketch several
// features use (mitcad#1699): the sketch's icon with the shared mark in its
// lower right corner, a small round badge on the rows' base colour with two
// linked rings in the accent colour, both the theme's (the delegate gives
// them by the palette the row is painted on).
class SharedIconEngine : public QIconEngine {
public:
  SharedIconEngine(QIcon icon, QColor accent, QColor base)
      : m_icon(std::move(icon)), m_accent(std::move(accent)), m_base(std::move(base)) {}

  void paint(QPainter* painter, const QRect& rect, QIcon::Mode mode, QIcon::State state) override {
    m_icon.paint(painter, rect, Qt::AlignCenter, mode, state);
    const qreal side = std::max(7, rect.height() * 11 / 20);
    const QRectF badge(rect.right() + 1 - side, rect.bottom() + 1 - side, side, side);
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);
    painter->setPen(QPen(m_accent, 1.0));
    painter->setBrush(m_base); // opaque: the icon does not show through
    painter->drawEllipse(badge.adjusted(0.5, 0.5, -0.5, -0.5));
    // Two rings, overlapping: the link.
    const qreal ring = side * 0.22;
    const QPointF middle = badge.center();
    painter->setPen(QPen(m_accent, std::max(1.0, side / 10.0)));
    painter->setBrush(Qt::NoBrush);
    painter->drawEllipse(QPointF(middle.x() - ring * 0.6, middle.y()), ring, ring);
    painter->drawEllipse(QPointF(middle.x() + ring * 0.6, middle.y()), ring, ring);
    painter->restore();
  }

  QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override {
    QPixmap pixmap(size);
    pixmap.fill(Qt::transparent);
    QPainter painter(&pixmap);
    paint(&painter, QRect(QPoint(), size), mode, state);
    return pixmap;
  }

  QIconEngine* clone() const override { return new SharedIconEngine(m_icon, m_accent, m_base); }

private:
  QIcon m_icon;
  QColor m_accent;
  QColor m_base;
};

// A hidden row's icon (mitcad#4126): the item's icon at kFadedOpacity, so
// that the row stands apart from a shown one by more than its name's
// TextHidden, which cannot be dimmer (it keeps 4.5:1, mitcad#1101). Its
// name is the icon's own.
class FadedIconEngine : public QIconEngine {
public:
  explicit FadedIconEngine(QIcon icon) : m_icon(std::move(icon)) {}

  QString iconName() override { return m_icon.name(); }

  void paint(QPainter* painter, const QRect& rect, QIcon::Mode mode, QIcon::State state) override {
    painter->save();
    painter->setOpacity(painter->opacity() * kFadedOpacity);
    m_icon.paint(painter, rect, Qt::AlignCenter, mode, state);
    painter->restore();
  }

  QPixmap pixmap(const QSize& size, QIcon::Mode mode, QIcon::State state) override {
    QPixmap pixmap(size);
    pixmap.fill(Qt::transparent);
    QPainter painter(&pixmap);
    paint(&painter, QRect(QPoint(), size), mode, state);
    return pixmap;
  }

  QIconEngine* clone() const override { return new FadedIconEngine(m_icon); }

private:
  QIcon m_icon;
};

// Draws a row: the style's item with the light bulb in its decoration,
// and the radio button right after the name, whose text is elided early
// enough to leave room for it. Either of the two may be in a column at the
// right edge of the visible row instead (mitcad#2223, setPlaces): the eye
// left of the radio button when both are, the name elided before them.
class BrowserDelegate : public TreeItemDelegate {
public:
  // Where a row's parts are, in the view's coordinates.
  struct Parts {
    QRect name;  // the name's text as drawn
    QRect eye;   // the light bulb (empty without one)
    // The isolated marker left of the eye (mitcad#3243, mitcad#3604; empty
    // without one).
    QRect isolated;
    // The unselectable marker left of the eye (mitcad#3244), or left of the
    // isolated marker on a row that has both (mitcad#3604); empty without
    // one.
    QRect unselectable;
    QRect radio; // the radio button (empty without one)
    // The row's icon (mitcad#3547: the Root row's preset icon is clicked);
    // empty on a row whose light bulb leads in its place (Classic).
    QRect icon;
    QRect fx;    // the fx badge of a bound row (mitcad#862; empty without one)
    // The design policy's badge (mitcad#4042; empty without one or while it
    // is not shown).
    QRect policy;
    QRect board; // a bent board's Flat or Bent (empty without one)
    QRect make;  // the Make tab's marker (mitcad#1049; empty without one)
    // The geometry link marker (mitcad#3288; empty without one).
    QRect links;
    // The comments' mark (mitcad#7223; empty without one).
    QRect comments;
    // A configurable component's gear (mitcad#2778; empty without one): its
    // place is kept whether it shows or not, so that nothing moves when it
    // comes with the pointer.
    QRect gear;
    // A feature row's sketch buttons (mitcad#3199; empty without them): one
    // per sketch under the row, in the rows' order, or with `sketchList`
    // the one button with the list of them; `sketchCount` sketches either
    // way.
    QVector<QRect> sketches;
    bool sketchList = false;
    int sketchCount = 0;
    // The sketch button at a point: its place in `sketches`, -1 on none.
    int sketchAt(const QPoint& at) const { return placeAt(sketches, at); }
    // The Show eye after each sketch button (mitcad#7398), in the buttons'
    // order; empty while they are off and beside the list's button.
    QVector<QRect> sketchEyes;
    // The sketch eye at a point: its place in `sketchEyes`, -1 on none.
    int sketchEyeAt(const QPoint& at) const { return placeAt(sketchEyes, at); }
    static int placeAt(const QVector<QRect>& places, const QPoint& at) {
      for (int i = 0; i < places.size(); ++i) {
        if (places.at(i).contains(at)) {
          return i;
        }
      }
      return -1;
    }
    bool elided = false; // the name cut short for the room (mitcad#1932)
    // Where the row's parts end: after the last of them, or at the right
    // column's edge when the row has a part there (mitcad#2223).
    int end = 0;
  };

  // The Activate radio button and the Show eye in the right column
  // (mitcad#2223; false: Classic, their places before it).
  void setPlaces(bool activateRight, bool eyeRight) {
    m_activateRight = activateRight;
    m_eyeRight = eyeRight;
  }
  bool anyRight() const { return m_activateRight || m_eyeRight; }

  // A hidden row's icon faded (mitcad#4126): on for the Browser's own tree,
  // off for the trees that borrow its painting (installDelegate).
  void setFadeHidden(bool fade) { m_fadeHidden = fade; }

  // The role a hidden row's name is drawn in (mitcad#4676): TextHidden, or
  // for the Browser's own tree in the Docked layout TextHiddenDocked
  // (browserHiddenNameRole); the trees that borrow the painting
  // (installDelegate) keep TextHidden.
  void setHiddenNameRole(ColorRole role) { m_hiddenName = role; }
  ColorRole hiddenNameRole() const { return m_hiddenName; }
  // The role a row's name is drawn in, from the role the row keeps
  // (kTextRole): a hidden row's TextHidden as hiddenNameRole, except on the
  // active component's tint (its header while the highlight is on), where
  // TextHidden is the grey that keeps 4.5:1 with every component colour
  // (browserRows::activeComponentTintAlpha), and on the selection's band (a
  // selected row, or the menu's row), where TextHidden keeps 4.5:1 and
  // TextHiddenDocked would not (mitcad#4723); a purchased item's
  // TextSecondary as quietTextRole, for the see-through card (mitcad#6416);
  // every other role as it is.
  ColorRole shownNameRole(ColorRole role, const QModelIndex& index, const QWidget* widget) const {
    if (role == ColorRole::TextSecondary) {
      return quietTextRole();
    }
    if (role != ColorRole::TextHidden || m_hiddenName == ColorRole::TextHidden ||
        activeTintOf(index, false).isValid() || shownSelectedRow(index, widget)) {
      return role;
    }
    return m_hiddenName;
  }
  // A row on the selection's band (mitcad#4723): in its view's selection, or
  // the row whose menu is open (mitcad#3262), as BrowserTree::shownSelected.
  // From the view, not the option: the delegates paint the row's own parts
  // with an option the selection was taken from (panelRowOption, the
  // SidebarDelegate's band).
  bool shownSelectedRow(const QModelIndex& index, const QWidget* widget) const {
    if (isMenuRow(index)) {
      return true;
    }
    const auto* view = qobject_cast<const QAbstractItemView*>(widget);
    return view != nullptr && view->selectionModel() != nullptr &&
           view->selectionModel()->isSelected(index.siblingAtColumn(kName));
  }

  // The rows' spacing (mitcad#2513): the height SidebarDelegate and
  // PanelDelegate give a row; Standard, the default, as it always was.
  void setSpacing(BrowserRowSpacing spacing) { m_spacing = spacing; }
  BrowserRowSpacing spacing() const { return m_spacing; }

  // The active component's header tinted (mitcad#2618): on while
  // Preferences > Display has it; off, the default, the rows as before.
  void setActiveTint(bool on) { m_activeTint = on; }

  // The isolated marker's slot (mitcad#3243): while anything is isolated,
  // every row with a Classic eye keeps the room for the marker before it,
  // so that the eyes stay in line whether a row is marked or not, and all
  // of them move back together when the isolation ends. Two slots while a
  // row has both markers (mitcad#3604); 0: none.
  void setMarkerSlots(int slotCount) { m_markerSlots = slotCount; }
  int markerSlots() const { return m_markerSlots; }
  bool activeTint() const { return m_activeTint; }

  // The feature rows' sketch buttons (mitcad#3199): on while Preferences >
  // General has them; off, the default, the rows as before.
  void setSketchButtons(bool on) { m_sketchButtons = on; }
  bool sketchButtons() const { return m_sketchButtons; }
  // The Show eye after each sketch button (mitcad#7398): on while
  // Preferences has it, and only with the buttons.
  void setSketchEyes(bool on) { m_sketchEyes = on; }
  bool sketchEyes() const { return m_sketchButtons && m_sketchEyes; }
  // The design policy's badges (mitcad#4042): on while Preferences >
  // General has them; off, the default, the rows as before.
  void setShowPolicy(bool on) { m_showPolicy = on; }
  bool showPolicy() const { return m_showPolicy; }
  // The sketch button under the pointer (its row and place in Parts::
  // sketches; -1: none), on a faint box as a button.
  void setSketchHover(const QModelIndex& index, int button) {
    m_sketchHover = index;
    m_sketchHoverAt = button;
  }
  bool sketchHovered(const QModelIndex& index, int button) const {
    return m_sketchHoverAt == button && m_sketchHover == index;
  }

  // The row under the pointer (mitcad#2778): a configurable component's
  // gear shows there, and on the selected rows.
  void setHovered(const QModelIndex& index) { m_hovered = index; }
  bool gearShown(const QStyleOptionViewItem& option, const QModelIndex& index) const {
    if (!index.data(kOptionsRole).toBool()) {
      return false;
    }
    if (m_hovered == index || isMenuRow(index)) {
      return true;
    }
    const auto* view = qobject_cast<const QAbstractItemView*>(option.widget);
    return view != nullptr && view->selectionModel() != nullptr && view->selectionModel()->isSelected(index);
  }
  // The row whose Browser menu is open (mitcad#3262,
  // BrowserPanel::setMenuRow): painted as a selected row without being
  // selected; an invalid index for none.
  void setMenuRow(const QModelIndex& index) { m_menuRow = index; }
  // The row dragged component rows would go into as their new parent
  // (mitcad#3194, BrowserTree::aimDrop), or the selection set's row dragged
  // rows are over (mitcad#3261): its name in `color`, the Browser's
  // DropAllowed or DropRefused; an invalid index for none.
  void setDropName(const QModelIndex& index, const QColor& color) {
    m_dropName = index;
    m_dropNameColor = color;
  }
  bool isMenuRow(const QModelIndex& index) const {
    return m_menuRow.isValid() && index.isValid() && m_menuRow == index.siblingAtColumn(kName);
  }
  // `option` as the row is shown: selected also when it is the menu's row.
  QStyleOptionViewItem shownOption(const QStyleOptionViewItem& option, const QModelIndex& index) const {
    QStyleOptionViewItem shown = option;
    if (isMenuRow(index)) {
      shown.state |= QStyle::State_Selected;
    }
    return shown;
  }
  // The tint behind a row now (browserRows::activeComponentTint): its
  // component's colour while the highlight is on, the row is a header of the
  // active component (its radio button on: the root's, or every occurrence
  // of the active component and every selection set's link to one, as
  // their radio buttons) and it is not selected
  // (the selection's band shows instead, and the tint again once the
  // selection moves on); invalid otherwise.
  QColor activeTintOf(const QModelIndex& index, bool selected) const {
    if (!m_activeTint || selected || index.column() != kName || !index.data(kRadioRole).toBool()) {
      return QColor();
    }
    // At less than 25% for a colour that would leave the names under 4.5:1
    // (mitcad#3134: an accessible or a custom component palette's).
    return browserRows::activeComponentTint(index.data(kComponentColorRole).value<QColor>(), isDarkPalette());
  }

  // A row's tooltip while its name is cut short (mitcad#1932): the name in
  // full, then the row's own tooltip, if any.
  static QString elidedTip(const QString& name, const QString& own) {
    if (own.isEmpty() || own.startsWith(name)) {
      return own.isEmpty() ? name : own;
    }
    return name + QLatin1Char('\n') + own;
  }

  using TreeItemDelegate::TreeItemDelegate;

  // The parts of a row whose option the view gave (its rect, font, state).
  // `natural`: the right column (mitcad#2223) right after the row's other
  // parts and the name in full, where it would be if the visible row ended
  // there (the Rows background's widest row, BrowserTree::fullBoxEnd).
  Parts parts(const QStyleOptionViewItem& option, const QModelIndex& index, bool natural = false) const {
    QStyleOptionViewItem opt = option;
    initStyleOption(&opt, index);
    return layout(opt, index, natural);
  }

  // An occurrence row's rename starts with its component's name, not the
  // label with the occurrence number (mitcad#2692): the view selects all
  // of it, so typing replaces the name and the number stays the model's.
  void setEditorData(QWidget* editor, const QModelIndex& index) const override {
    auto* line = qobject_cast<QLineEdit*>(editor);
    const QVariant name = index.data(kEditNameRole);
    if (line != nullptr && name.isValid()) {
      line->setText(name.toString());
      return;
    }
    TreeItemDelegate::setEditorData(editor, index);
  }

  // And gives the edited name back in that role, never as the label: so a
  // new name that reads like the label (`Bracket:2`) is still a rename, and
  // the row shows its label until the model relabels it
  // (BrowserPanel::itemEdited).
  void setModelData(QWidget* editor, QAbstractItemModel* model, const QModelIndex& index) const override {
    auto* line = qobject_cast<QLineEdit*>(editor);
    if (line != nullptr && index.data(kEditNameRole).isValid()) {
      model->setData(index, line->text(), kEditNameRole);
      return;
    }
    TreeItemDelegate::setModelData(editor, model, index);
  }

  // Rename's fx (mitcad#3861): a component's or a body's rename editor has
  // the fx button at its end, which ends the editing and opens the Formula
  // Editor on the name's formula (`nameFormula`). Typing a name stays the
  // default and takes a formula off. While the name is not the formula's
  // value (it cannot be one now), the editor says why as it opens.
  QWidget* createEditor(QWidget* parent, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QWidget* editor = TreeItemDelegate::createEditor(parent, option, index);
    auto* line = qobject_cast<QLineEdit*>(editor);
    const QStringList formula = index.data(kNameFormulaRole).toStringList();
    if (line == nullptr || formula.size() != 2 || !m_nameFormula) {
      return editor;
    }
    QAction* fx = line->addAction(formulaFieldIcon(*line), QLineEdit::TrailingPosition);
    fx->setObjectName(QStringLiteral("browserNameFormula"));
    const QString& saved = formula.at(0);
    const QString& problem = formula.at(1);
    fx->setToolTip(saved.isEmpty() ? BrowserPanel::tr("Name by a formula (fx)")
                                   : BrowserPanel::tr("Edit the name's formula (fx): %1").arg(saved));
    const QPersistentModelIndex row(index);
    QObject::connect(fx, &QAction::triggered, line, [this, row] {
      if (row.isValid() && m_nameFormula) {
        m_nameFormula(row);
      }
    });
    if (!problem.isEmpty()) {
      const QString shown = BrowserPanel::tr("The name keeps its last value: %1").arg(problem);
      line->setToolTip(shown);
      QTimer::singleShot(0, line, [line, shown] {
        if (line->isVisible()) {
          QToolTip::showText(line->mapToGlobal(QPoint(0, line->height())), shown, line);
        }
      });
      qDebug().noquote() << QStringLiteral("Browser rename: %1").arg(shown);
    }
    return editor;
  }

  // What Rename's fx calls with the row's index (BrowserTree).
  void setNameFormula(std::function<void(const QModelIndex&)> call) { m_nameFormula = std::move(call); }
  // A row's tooltip as shown, from its own (`own`): what the panel adds
  // when it is asked (a sketch's plane, mitcad#4296; BrowserTree).
  void setRowTip(std::function<QString(const QModelIndex&, const QString&)> tip) { m_rowTip = std::move(tip); }
  QString rowTip(const QModelIndex& index, const QString& own) const { return m_rowTip ? m_rowTip(index, own) : own; }

  QRect nameTextRect(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QStyleOptionViewItem opt = option;
    initStyleOption(&opt, index);
    const Parts at = layout(opt, index, false);
    return QRect(at.name.left(), opt.rect.top() + (opt.rect.height() - opt.fontMetrics.height()) / 2,
                 at.name.width(), opt.fontMetrics.height());
  }

  void paint(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QStyleOptionViewItem opt = option;
    initStyleOption(&opt, index);
    const Parts at = layout(opt, index, false);
    hideEditedText(opt, index);
    style(opt)->drawControl(QStyle::CE_ItemViewItem, &opt, painter, opt.widget);
    if (!editing(index) && !at.radio.isEmpty()) {
      const bool active = index.data(kRadioRole).toBool();
      // A linked component's row (mitcad#3617): the radio button disabled,
      // or the Edit in Place button in its place.
      const int linked = index.data(kLinkedControlRole).toInt();
      const bool unavailable = linked == static_cast<int>(BrowserPanel::LinkedControl::Unavailable);
      const bool edit = linked == static_cast<int>(BrowserPanel::LinkedControl::EditInPlace);
      const QString icon = edit ? QStringLiteral("edit") : active ? QStringLiteral("radio-on") : QStringLiteral("radio-off");
      themeIcon(icon).paint(painter, at.radio, Qt::AlignCenter,
                            unavailable                              ? QIcon::Disabled
                            : opt.state & QStyle::State_Selected ? QIcon::Selected
                                                                     : QIcon::Normal);
    }
    // The design policy's badge (mitcad#4042): the fx badge's pill and
    // font, told apart by more than hue: Component (the part preset) a
    // solid dark pill, Assembly an outlined one, Hybrid a faint fill,
    // Custom a dashed outline.
    if (!editing(index) && !at.policy.isEmpty()) {
      const QString kind = index.data(kPolicyRole).toString();
      paintPolicyBadge(painter, opt, at.policy, kind, browserPolicyText(kind));
    }
    // A bent board's shape in the same place, on a body's row.
    if (!editing(index) && !at.board.isEmpty()) {
      paintBoardBadge(painter, opt, at.board, index.data(kBoardRole).toString());
    }
    // The eye in the right column (mitcad#2223): the same bulb as in the
    // decoration, alone; under a rename editor it waits, as the radio does.
    if (m_eyeRight && !editing(index) && !at.eye.isEmpty()) {
      const int side = opt.decorationSize.height();
      const QRect bulb(at.eye.left() + (at.eye.width() - side) / 2, at.eye.top() + (at.eye.height() - side) / 2,
                       side, side);
      QIcon(eyeEngine(opt, index, QIcon()))
          .paint(painter, bulb, Qt::AlignCenter,
                 opt.state & QStyle::State_Selected ? QIcon::Selected : QIcon::Normal);
      // The isolated marker left of it (mitcad#3243, mitcad#3604), and the
      // unselectable one (mitcad#3244) left of that or of the eye.
      // The Assembly Pose marker (mitcad#3494) in the isolated one's place.
      if (!at.isolated.isEmpty()) {
        paintIsolatedMarker(painter, at.isolated, isolatedMarkerInk(opt), rowMarkers(index).value(0));
      }
      if (!at.unselectable.isEmpty()) {
        paintIsolatedMarker(painter, at.unselectable, isolatedMarkerInk(opt), QStringLiteral("select-off"));
      }
    }
    // The fx badge (mitcad#862): a solid pill with the count of the
    // properties that follow expressions.
    if (!editing(index) && !at.fx.isEmpty()) {
      const BindingsColors colors = bindingsColors(opt.palette);
      painter->save();
      painter->setRenderHint(QPainter::Antialiasing);
      painter->setPen(QPen(colors.text, 1.0));
      painter->setBrush(colors.fill);
      const QRectF pill = QRectF(at.fx).adjusted(0.5, 0.5, -0.5, -0.5);
      painter->drawRoundedRect(pill, pill.height() / 2, pill.height() / 2);
      painter->setFont(bindingsFont(opt.font));
      painter->setPen(colors.text);
      painter->drawText(at.fx, Qt::AlignCenter, bindingsText(index.data(kBindingsRole).toInt()));
      painter->restore();
    }
    // A configurable component's gear (mitcad#2778), the row's other
    // inline buttons' size, on the row under the pointer and the selected
    // rows.
    if (!editing(index) && !at.gear.isEmpty() && gearShown(option, index)) {
      themeIcon(QStringLiteral("settings"))
          .paint(painter, at.gear, Qt::AlignCenter,
                 option.state & QStyle::State_Selected ? QIcon::Selected : QIcon::Normal);
    }
    // The Make tab's marker (mitcad#1049): a small dot in the accent
    // colour after the name.
    if (!editing(index) && !at.make.isEmpty()) {
      painter->save();
      painter->setRenderHint(QPainter::Antialiasing);
      painter->setPen(Qt::NoPen);
      painter->setBrush(accentColor(opt.palette));
      painter->drawEllipse(QRectF(at.make).adjusted(0.5, 0.5, -0.5, -0.5));
      painter->restore();
    }
    // A geometry link between components at this row (mitcad#3288): the
    // chain after the name, its tooltip the counterparts. Not a button.
    if (!editing(index) && !at.links.isEmpty()) {
      themeIcon(QStringLiteral("component-link"))
          .paint(painter, at.links, Qt::AlignCenter,
                 option.state & QStyle::State_Selected ? QIcon::Selected : QIcon::Normal);
    }
    // The comments' mark (mitcad#7223): the Comments panel's icon after the
    // name, its tooltip the comments. Not a button.
    if (!editing(index) && !at.comments.isEmpty()) {
      themeIcon(QStringLiteral("comment"))
          .paint(painter, at.comments, Qt::AlignCenter,
                 option.state & QStyle::State_Selected ? QIcon::Selected : QIcon::Normal);
    }
    // A feature row's sketch buttons (mitcad#3199): each sketch's icon as
    // its row shows it, or the list's button (the first sketch's icon and
    // how many); the one under the pointer on a faint box.
    if (!editing(index) && !at.sketches.isEmpty()) {
      const QIcon::Mode mode = option.state & QStyle::State_Selected ? QIcon::Selected : QIcon::Normal;
      for (int i = 0; i < at.sketches.size(); ++i) {
        const QRect button = at.sketches.at(i);
        if (sketchHovered(index, i)) {
          QColor tint = opt.palette.color(QPalette::Text);
          tint.setAlphaF(0.12f);
          painter->save();
          painter->setRenderHint(QPainter::Antialiasing);
          painter->setPen(Qt::NoPen);
          painter->setBrush(tint);
          painter->drawRoundedRect(QRectF(button).adjusted(-1.5, -1.5, 1.5, 1.5), 4, 4);
          painter->restore();
        }
        const QModelIndex sketch = index.model()->index(at.sketchList ? 0 : i, kName, index);
        const int side = button.height();
        QIcon icon = sketch.data(Qt::DecorationRole).value<QIcon>();
        // With the eyes a hidden sketch's button is faded as its row's icon
        // is (mitcad#7398, initStyleOption).
        if (const QVariant role = sketch.data(kTextRole);
            i < at.sketchEyes.size() && role.isValid() && role.toInt() == static_cast<int>(ColorRole::TextHidden)) {
          icon = QIcon(new FadedIconEngine(icon));
        }
        icon.paint(painter, QRect(button.left(), button.top(), side, side), Qt::AlignCenter, mode);
        // Its Show eye after it (mitcad#7398): the bulb the sketch's own row
        // has, open or crossed, dimmed while a parent or Isolate hides it.
        if (i < at.sketchEyes.size()) {
          QIcon(eyeEngine(opt, sketch, QIcon())).paint(painter, at.sketchEyes.at(i), Qt::AlignCenter, mode);
        }
        if (at.sketchList) {
          painter->save();
          painter->setFont(bindingsFont(opt.font));
          painter->setPen(opt.palette.color(QPalette::Text));
          painter->drawText(QRect(button.left() + side, button.top(), button.width() - side, side), Qt::AlignCenter,
                            QString::number(at.sketchCount));
          painter->restore();
        }
      }
    }
  }

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QSize size = QStyledItemDelegate::sizeHint(option, index);
    if (index.data(kRadioRole).isValid()) {
      size.rwidth() += kGap + option.decorationSize.height();
    }
    // The eye in the right column (mitcad#2223) is not in the decoration.
    if (m_eyeRight && index.data(kEyeRole).isValid()) {
      size.rwidth() += kGap + option.decorationSize.height();
      // And the isolated and unselectable markers left of it (mitcad#3243,
      // mitcad#3244, mitcad#3604; in Classic they are in the decoration).
      size.rwidth() += static_cast<int>(rowMarkers(index).size()) * (kGap + option.decorationSize.height());
    }
    if (const int count = index.data(kBindingsRole).toInt(); count > 0) {
      size.rwidth() += kGap + bindingsWidth(option.font, count);
    }
    if (const QString kind = m_showPolicy ? index.data(kPolicyRole).toString() : QString(); !kind.isEmpty()) {
      size.rwidth() += kGap + policyBadgeWidth(option.font, kind); // mitcad#4042
    }
    if (const QString shape = index.data(kBoardRole).toString(); !shape.isEmpty()) {
      size.rwidth() += kGap + wordBadgeWidth(option.font, browserBoardText(shape));
    }
    if (!index.data(kMakeRole).toString().isEmpty()) {
      size.rwidth() += kGap + makeMarkSide(option.decorationSize.height());
    }
    if (!index.data(kGeometryLinksRole).toString().isEmpty()) {
      size.rwidth() += kGap + linkMarkSide(option.decorationSize.height()); // mitcad#3288
    }
    if (!index.data(kCommentsRole).toString().isEmpty()) {
      size.rwidth() += kGap + linkMarkSide(option.decorationSize.height()); // mitcad#7223
    }
    if (index.data(kOptionsRole).toBool()) {
      size.rwidth() += kGap + option.decorationSize.height(); // the gear (mitcad#2778)
    }
    // The sketch buttons (mitcad#3199), one each.
    if (const int sketches = m_sketchButtons ? index.data(kSketchButtonsRole).toInt() : 0; sketches > 0) {
      size.rwidth() += kSketchButtonsLead + sketchButtonsWidth(option.decorationSize.height(), sketches, sketchEyes());
    }
    return size;
  }

  bool helpEvent(QHelpEvent* event, QAbstractItemView* view, const QStyleOptionViewItem& option,
                 const QModelIndex& index) override {
    if (event->type() == QEvent::ToolTip && index.isValid()) {
      const Parts at = parts(option, index);
      QString tip;
      if (at.isolated.contains(event->pos())) {
        // The Assembly Pose marker's (mitcad#3494), else "Isolated
        // component" or "Isolated body" (mitcad#3243, mitcad#3604).
        tip = isolatedMarkerTip(index);
      } else if (at.unselectable.contains(event->pos())) {
        // mitcad#3244: Selectable off in its menu; mitcad#5140: something
        // inside a component's row.
        tip = unselectableMarkerTip(index.data(kUnselectableRole));
      } else if (at.eye.contains(event->pos())) {
        tip = eyeTip(index);
      } else if (const int eye = at.sketchEyeAt(event->pos()); eye >= 0) {
        tip = eyeTip(index.model()->index(eye, kName, index)); // mitcad#7398: as the sketch's own row's
      } else if (at.radio.contains(event->pos())) {
        // A linked component's control says what it does, or why it does
        // nothing (mitcad#3617).
        tip = index.data(kLinkedTipRole).toString();
        if (tip.isEmpty()) {
          tip = BrowserPanel::tr("Activate");
        }
      } else if (at.policy.contains(event->pos())) {
        tip = index.data(kPolicyTipRole).toString(); // mitcad#4042
      } else if (at.board.contains(event->pos())) {
        tip = browserBoardTip(index.data(kBoardRole).toString());
      } else if (at.make.contains(event->pos())) {
        tip = index.data(kMakeRole).toString(); // mitcad#1049
      } else if (at.links.contains(event->pos())) {
        tip = index.data(kGeometryLinksRole).toString(); // mitcad#3288
      } else if (at.comments.contains(event->pos())) {
        tip = index.data(kCommentsRole).toString(); // mitcad#7223
      } else if (at.gear.contains(event->pos())) {
        tip = BrowserPanel::tr("Edit Options"); // mitcad#2778
      } else if (const int button = at.sketchAt(event->pos()); button >= 0) {
        // A sketch button (mitcad#3199): its sketch's name and its row's
        // tooltip; the list's button names them all.
        if (at.sketchList) {
          QStringList names;
          for (int i = 0; i < at.sketchCount; ++i) {
            names << index.model()->index(i, kName, index).data(Qt::DisplayRole).toString();
          }
          tip = BrowserPanel::tr("Sketches: %1").arg(names.join(QStringLiteral(", ")));
        } else {
          const QModelIndex sketch = index.model()->index(button, kName, index);
          tip = rowTip(sketch, elidedTip(sketch.data(Qt::DisplayRole).toString(),
                                         sketch.data(Qt::ToolTipRole).toString()));
        }
      } else if (at.elided) {
        // The name in full (mitcad#1932).
        tip = rowTip(index, elidedTip(index.data(Qt::DisplayRole).toString(), index.data(Qt::ToolTipRole).toString()));
      }
      if (tip.isEmpty()) {
        // The row's own tooltip, with what is read only when it shows (a
        // sketch's plane, mitcad#4296).
        const QString own = index.data(Qt::ToolTipRole).toString();
        if (const QString full = rowTip(index, own); full != own) {
          tip = full;
        }
      }
      if (!tip.isEmpty()) {
        // Kept on the row (the viewport's pixels, where the moves go), and
        // never in the way of a click on the next row (mitcad#4105): the
        // 3D view's tips' helper.
        showViewToolTip(event->globalPos(), tip, view->viewport(), option.rect);
        if (at.comments.contains(event->pos())) {
          agent::markToolTipPrivateFromAgents(tip); // the comments' texts, as a pin's (mitcad#7223)
        }
        return true;
      }
    }
    return QStyledItemDelegate::helpEvent(event, view, option, index);
  }

protected:
  // A row's height with the spacing (mitcad#2513), from the layout's own
  // least height `standard` and the style's height for the row, `content`:
  // Compact keeps the icon (the decoration's height, also with the eye
  // before it) and the name whole, with 2 px of air above and below, inside
  // the selection's band and the Rows background's box.
  int spacedHeight(const QStyleOptionViewItem& option, int standard, int content) const {
    const int least = std::max(option.decorationSize.height(), option.fontMetrics.height()) + 4;
    return spacedBrowserRowHeight(m_spacing, standard, content, least);
  }

  QRect editorRect(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    const Parts at = parts(option, index);
    // Match the custom bulb/icon/name layout, rather than the style's
    // default item editor rectangle. The radio returns when editing ends.
    return QRect(QPoint(at.name.left() - 2, option.rect.top() + 1),
                 QPoint(option.rect.right() - 2, option.rect.bottom() - 1));
  }

  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    QStyledItemDelegate::initStyleOption(option, index);
    // A hidden, failed or warned row's name (mitcad#1104): its role's colour
    // in the theme the row is painted in now.
    if (const QVariant role = index.data(kTextRole); role.isValid()) {
      option->palette.setBrush(QPalette::Text,
                               nameColor(shownNameRole(static_cast<ColorRole>(role.toInt()), index, option->widget),
                                         option->widget));
    }
    // The parent dragged component rows would go into (mitcad#3194): its
    // name in the drop's colour, also on a selected row.
    if (m_dropName.isValid() && index.column() == kName && m_dropName == index.siblingAtColumn(kName)) {
      option->palette.setBrush(QPalette::Text, m_dropNameColor);
      option->palette.setBrush(QPalette::HighlightedText, m_dropNameColor);
    }
    // A sketch several features use, under one of them (mitcad#1699): the
    // shared mark, in the theme the row is painted in now.
    if (index.data(kSharedRole).toInt() > 1) {
      option->icon = QIcon(new SharedIconEngine(option->icon, accentColor(option->palette),
                                                option->palette.color(QPalette::Base)));
    }
    // A hidden row's icon (mitcad#4126): faded, as the dimmed light bulb,
    // besides its name's TextHidden; a rolled-back or suppressed feature's
    // row, gray as the hidden ones, too. Not the light bulb, which keeps its
    // own state, and not a construction curve's icon, gray for what it is.
    // The Browser's tree only: the History list's rows (installDelegate) as
    // they were.
    if (const QVariant role = index.data(kTextRole);
        m_fadeHidden && !option->icon.isNull() && index.column() == kName && role.isValid() &&
        role.toInt() == static_cast<int>(ColorRole::TextHidden) && !index.data(kConstructionGrayRole).toBool()) {
      option->icon = QIcon(new FadedIconEngine(option->icon));
    }
    // The light bulb before the icon, as one decoration; in the right
    // column (mitcad#2223) paint() draws it alone and the icon stays as is.
    // An isolated component's or body's marker (mitcad#3243, mitcad#3604)
    // before the bulb, in the same decoration.
    if (index.data(kEyeRole).isValid() && !m_eyeRight) {
      const int side = option->decorationSize.height();
      EyeIconEngine* engine = eyeEngine(*option, index, option->icon);
      // The slot on every such row while anything is isolated, the marker
      // in it on the marked rows.
      // The unselectable marker (mitcad#3244) in the same slot, or in a
      // second one left of the isolated marker (mitcad#3604), which every
      // such row keeps while any row has both.
      const QStringList markers = rowMarkers(index);
      const int slotCount = std::max(m_markerSlots, static_cast<int>(markers.size()));
      if (slotCount > 0) {
        engine->setMarkerSlots(slotCount, isolatedMarkerInk(*option), markers);
      }
      option->icon = QIcon(engine);
      option->decorationSize = QSize((2 + slotCount) * side + (1 + slotCount) * kGap, side);
      option->features |= QStyleOptionViewItem::HasDecoration;
    }
  }

private:
  static QStyle* style(const QStyleOptionViewItem& option) {
    return option.widget != nullptr ? option.widget->style() : QApplication::style();
  }

  // The isolated marker's colour (mitcad#3243): the accent, what is chosen
  // and acts now (ui-conventions, Colors 11), not a status hue; on a row the
  // style highlights (the Docked layout's) the highlighted text's.
  // (The Floating rows' tree has a transparent highlight: their band is
  // the accent's tint, under which the accent reads.)
  static QColor isolatedMarkerInk(const QStyleOptionViewItem& option) {
    const bool highlighted =
        option.state.testFlag(QStyle::State_Selected) && option.palette.color(QPalette::Highlight).alpha() > 0;
    return highlighted ? option.palette.color(QPalette::HighlightedText) : accentColor(option.palette);
  }

  // The tooltip of a row's light bulb: what a click on it does.
  static QString eyeTip(const QModelIndex& index) {
    // A conditioned row's bulb says what a click does to it (mitcad#863).
    // Left out by Isolate alone (mitcad#1700): a click shows it too and
    // changes no light bulb, conditioned or not.
    // Hidden with an occurrence above it (mitcad#1995): a click shows
    // that occurrence.
    const QString tip = index.data(kEyeIsolatedRole).toBool()
                            ? BrowserPanel::tr("Hidden by Isolate: click to show it too")
                        : index.data(kEyeParentRole).isValid()
                            ? hiddenWithTip(index.data(kEyeParentRole).toString())
                            : index.data(kEyeTipRole).toString();
    if (!tip.isEmpty()) {
      return tip;
    }
    return index.data(kEyeRole).toBool() ? BrowserPanel::tr("Hide") : BrowserPanel::tr("Show");
  }

  // The light bulb of a row with one, before `icon` (none: the bulb alone),
  // in the theme of the option's palette.
  static EyeIconEngine* eyeEngine(const QStyleOptionViewItem& option, const QModelIndex& index, const QIcon& icon) {
    // Two states, shown or hidden; shown and transparent (mitcad#1093) is
    // the half-open eye.
    const QString bulb = !index.data(kEyeRole).toBool()                ? QStringLiteral("eye-off")
                         : index.data(kEyeTransparentRole).toBool() ? QStringLiteral("eye-half")
                                                                     : QStringLiteral("eye");
    auto* engine = new EyeIconEngine(themeIcon(bulb), icon, bulb);
    // Shown by its light bulb, left out by Isolate (mitcad#1700) or
    // hidden with an occurrence above it (mitcad#1995).
    if (index.data(kEyeIsolatedRole).toBool() || index.data(kEyeParentRole).isValid()) {
      engine->setDimmed();
    }
    // A row that follows a condition: the fx corner badge (mitcad#863).
    if (index.data(kEyeBoundRole).toBool()) {
      const QColor accent = accentColor(option.palette);
      const QColor base = option.palette.color(QPalette::Base);
      engine->setBadge(accent, base, base.lightness() > 128 ? accent.darker(160) : accent.lighter(160));
    }
    return engine;
  }

  // Where the right column ends (mitcad#2223): at the visible right edge
  // of the row, the view's viewport, whatever the row's width or the
  // horizontal scroll, less the Rows background's box padding, so that a
  // row's box widened to the edge ends that far after the column.
  static int columnRight(const QStyleOptionViewItem& option) {
    int visible = option.rect.right();
    if (const auto* view = qobject_cast<const QAbstractItemView*>(option.widget)) {
      visible = view->viewport()->width() - 1;
    }
    return visible - kBoxPadding;
  }

  // The parts of a row whose option is set up; elides its text where the
  // radio button, the badges and the right column (mitcad#2223) need the
  // room. `natural`: see parts().
  Parts layout(QStyleOptionViewItem& opt, const QModelIndex& index, bool natural) const {
    QStyle* style = BrowserDelegate::style(opt);
    const QRect decoration = style->subElementRect(QStyle::SE_ItemViewItemDecoration, &opt, opt.widget);
    const QRect text = style->subElementRect(QStyle::SE_ItemViewItemText, &opt, opt.widget);
    // The margin the style keeps on either side of the text.
    const int margin = style->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, opt.widget) + 1;
    const int side = opt.decorationSize.height();
    const bool radio = index.data(kRadioRole).isValid();
    const bool eye = index.data(kEyeRole).isValid();
    // Right after the name (Classic) or in the right column.
    const bool radioAfterName = radio && !m_activateRight;
    const bool radioRight = radio && m_activateRight;
    const bool eyeRight = eye && m_eyeRight;
    // The isolated marker (mitcad#3243, mitcad#3604) and the unselectable
    // one (mitcad#3244): left of the eye, in either place, the isolated
    // one nearest the eye.
    const QStringList markers = eye ? rowMarkers(index) : QStringList();
    const int marked = static_cast<int>(markers.size());
    Parts parts;
    // Each marker's place, given where the eye begins: the first a gap
    // left of it, the next a gap left of that.
    const auto placeMarkers = [&](int eyeLeft, int top) {
      for (int i = 0; i < marked; ++i) {
        const QRect rect(eyeLeft - (i + 1) * (side + kGap), top, side, side);
        // The filter, or the Assembly Pose marker (mitcad#3494) in its
        // place.
        if (markers.at(i) == QLatin1String("select-off")) {
          parts.unselectable = rect;
        } else {
          parts.isolated = rect;
        }
      }
    };
    if (!(eye && !eyeRight)) {
      parts.icon = decoration;
    }
    if (eye && !eyeRight) {
      // In Classic the marker's slot leads the decoration on every row with
      // an eye while anything is isolated, the eye after it (two slots
      // while a row has both markers, mitcad#3604).
      const int slotCount = std::max(m_markerSlots, marked);
      const int eyeLeft = decoration.left() + slotCount * (side + kGap);
      parts.eye = QRect(eyeLeft, opt.rect.top(), side + kGap / 2, opt.rect.height());
      placeMarkers(eyeLeft, decoration.top() + (decoration.height() - side) / 2);
    }
    // The right column's room on this row, from the column's right edge to
    // its leftmost part: the radio button's place, which every row keeps
    // while the radio button is on the right so that the eyes line up
    // whether a row has a radio button or not, then the eye's left of it.
    int column = radioRight ? side : 0;
    if (eyeRight) {
      column = (m_activateRight ? side + kGap : 0) + side + marked * (side + kGap);
    }
    int columnEnd = 0;
    int textWidth = text.width();
    if (column > 0 && !natural) {
      columnEnd = columnRight(opt);
      // The text ends a gap before the column's leftmost part.
      textWidth = std::min(textWidth, columnEnd - column + 1 - kGap - text.left());
    }
    const int bound = index.data(kBindingsRole).toInt();
    const int badge = bound > 0 ? bindingsWidth(opt.font, bound) : 0;
    // The design policy's badge (mitcad#4042), right after the name and its
    // Classic radio button.
    const QString policyKind = m_showPolicy ? index.data(kPolicyRole).toString() : QString();
    const int policy = policyKind.isEmpty() ? 0 : policyBadgeWidth(opt.font, policyKind);
    // A bent board's shape, in the same place on a body's row.
    const QString boardShape = index.data(kBoardRole).toString();
    int board = boardShape.isEmpty() ? 0 : wordBadgeWidth(opt.font, browserBoardText(boardShape));
    const int mark = index.data(kMakeRole).toString().isEmpty() ? 0 : makeMarkSide(side);
    const int gear = index.data(kOptionsRole).toBool() ? side : 0; // mitcad#2778
    // mitcad#3288
    const int chain = index.data(kGeometryLinksRole).toString().isEmpty() ? 0 : linkMarkSide(side);
    const int comments = index.data(kCommentsRole).toString().isEmpty() ? 0 : linkMarkSide(side); // mitcad#7223
    int room = textWidth - 2 * margin - (radioAfterName ? kGap + side : 0) - (badge > 0 ? kGap + badge : 0) -
               (policy > 0 ? kGap + policy : 0) - (board > 0 ? kGap + board : 0) - (mark > 0 ? kGap + mark : 0) -
               (chain > 0 ? kGap + chain : 0) - (comments > 0 ? kGap + comments : 0) - (gear > 0 ? kGap + gear : 0);
    // The name comes first: where it would keep neither all its letters nor
    // kBoardNameRoom of them, the board's badge gives its room back. The
    // row's menu still switches the board, its tooltip and accessible
    // description still say the shape. The wider of the two words decides
    // for both: a click on the badge does not take it away.
    const int widerBoard =
        board == 0 ? 0
                   : std::max(wordBadgeWidth(opt.font, browserBoardText(QStringLiteral("flat"))),
                              wordBadgeWidth(opt.font, browserBoardText(QStringLiteral("bent"))));
    if (board > 0 && !natural &&
        room + board - widerBoard < std::min(opt.fontMetrics.horizontalAdvance(opt.text),
                                             kBoardNameRoom * opt.fontMetrics.averageCharWidth())) {
      room += kGap + board;
      board = 0;
    }
    room = qMax(0, room);
    // A feature row's sketch buttons (mitcad#3199), after its other parts:
    // a button each where they fit beside the whole name, else the one
    // button with their list (the name elided before it where even that
    // leaves too little room). One sketch always has its own button.
    // `natural`: a button each.
    const int sketchCount = m_sketchButtons ? index.data(kSketchButtonsRole).toInt() : 0;
    bool sketchList = false;
    int listWidth = 0;
    if (sketchCount > 0) {
      const int each = kSketchButtonsLead + sketchButtonsWidth(side, sketchCount, sketchEyes());
      listWidth = sketchListWidth(opt.font, side, sketchCount);
      sketchList =
          !natural && sketchCount > 1 && room - each < opt.fontMetrics.horizontalAdvance(opt.text);
      room = qMax(0, room - (sketchList ? kSketchButtonsLead + listWidth : each));
    }
    if (opt.fontMetrics.horizontalAdvance(opt.text) > room) {
      // A variant's row in the middle (mitcad#2691): its number and its
      // values, what tells it from its siblings, stay in sight.
      const Qt::TextElideMode elide = index.data(kValuesRole).isValid() ? Qt::ElideMiddle : Qt::ElideRight;
      opt.text = opt.fontMetrics.elidedText(opt.text, elide, room);
      parts.elided = true;
    }
    const int width = qMin(opt.fontMetrics.horizontalAdvance(opt.text), room);
    parts.name = QRect(text.left() + margin, opt.rect.top(), width, opt.rect.height());
    if (radioAfterName) {
      parts.radio = QRect(parts.name.right() + 1 + kGap, opt.rect.top() + (opt.rect.height() - side) / 2,
                          side, side);
    }
    int right = radioAfterName ? parts.radio.right() : parts.name.right();
    if (policy > 0) {
      const int height = std::min(opt.rect.height() - 4, QFontMetrics(bindingsFont(opt.font)).height() + 3);
      parts.policy = QRect(right + 1 + kGap, opt.rect.top() + (opt.rect.height() - height) / 2, policy, height);
      right = parts.policy.right();
    }
    if (board > 0) {
      const int height = std::min(opt.rect.height() - 4, QFontMetrics(bindingsFont(opt.font)).height() + 3);
      parts.board = QRect(right + 1 + kGap, opt.rect.top() + (opt.rect.height() - height) / 2, board, height);
      right = parts.board.right();
    }
    if (mark > 0) {
      parts.make = QRect(right + 1 + kGap, opt.rect.top() + (opt.rect.height() - mark) / 2, mark, mark);
      right = parts.make.right();
    }
    if (chain > 0) {
      parts.links = QRect(right + 1 + kGap, opt.rect.top() + (opt.rect.height() - chain) / 2, chain, chain);
      right = parts.links.right();
    }
    if (comments > 0) {
      parts.comments =
          QRect(right + 1 + kGap, opt.rect.top() + (opt.rect.height() - comments) / 2, comments, comments);
      right = parts.comments.right();
    }
    if (badge > 0) {
      const int height = std::min(opt.rect.height() - 4, QFontMetrics(bindingsFont(opt.font)).height() + 3);
      const int left = right + 1 + kGap;
      parts.fx = QRect(left, opt.rect.top() + (opt.rect.height() - height) / 2, badge, height);
      right = parts.fx.right();
    }
    if (gear > 0) {
      parts.gear = QRect(right + 1 + kGap, opt.rect.top() + (opt.rect.height() - gear) / 2, gear, gear);
      right = parts.gear.right();
    }
    if (sketchCount > 0) {
      parts.sketchCount = sketchCount;
      parts.sketchList = sketchList;
      int left = right + 1 + kSketchButtonsLead;
      const int top = opt.rect.top() + (opt.rect.height() - side) / 2;
      if (sketchList) {
        parts.sketches.append(QRect(left, top, listWidth, side));
      } else {
        for (int i = 0; i < sketchCount; ++i) {
          parts.sketches.append(QRect(left, top, side, side));
          left += side + kSketchButtonGap;
          if (sketchEyes()) { // its Show eye right after it (mitcad#7398)
            parts.sketchEyes.append(QRect(left, top, side, side));
            left += side + kSketchButtonGap;
          }
        }
      }
      right = parts.sketchEyes.isEmpty() ? parts.sketches.last().right() : parts.sketchEyes.last().right();
    }
    parts.end = right;
    if (column > 0) {
      if (natural) {
        // The column a gap (and the text's margin) after the last part: the
        // room the name in full needs before it.
        columnEnd = right + margin + kGap + column;
      }
      if (radioRight) {
        parts.radio = QRect(columnEnd - side + 1, opt.rect.top() + (opt.rect.height() - side) / 2, side, side);
      }
      if (eyeRight) {
        const int eyeEnd = columnEnd - (m_activateRight ? side + kGap : 0);
        parts.eye = QRect(eyeEnd - side + 1, opt.rect.top(), side, opt.rect.height());
        placeMarkers(parts.eye.left(), opt.rect.top() + (opt.rect.height() - side) / 2);
      }
      parts.end = std::max(parts.end, columnEnd);
    }
    return parts;
  }

  bool m_activateRight = false;
  bool m_eyeRight = false;
  BrowserRowSpacing m_spacing = BrowserRowSpacing::Standard; // mitcad#2513
  bool m_activeTint = false;                                 // mitcad#2618
  int m_markerSlots = 0;                                     // mitcad#3243, mitcad#3604
  QPersistentModelIndex m_hovered;                           // mitcad#2778
  QPersistentModelIndex m_menuRow;                           // mitcad#3262
  QPersistentModelIndex m_dropName;                          // mitcad#3194
  QColor m_dropNameColor;
  bool m_sketchButtons = false;                              // mitcad#3199
  bool m_sketchEyes = false;                                 // mitcad#7398
  bool m_showPolicy = false;                                 // mitcad#4042
  bool m_fadeHidden = false;                                 // mitcad#4126
  ColorRole m_hiddenName = ColorRole::TextHidden;            // mitcad#4676
  QPersistentModelIndex m_sketchHover;
  int m_sketchHoverAt = -1;
  std::function<void(const QModelIndex&)> m_nameFormula; // mitcad#3861
  std::function<QString(const QModelIndex&, const QString&)> m_rowTip; // mitcad#4296
};

// The rows of the tree in a floating card: like a macOS sidebar, a selected
// row is a rounded band of the accent colour (translucent) behind the whole
// row, with its text in semibold, instead of the style's highlight (the
// tree's palette makes that one transparent).
// With the Rows background (mitcad#419) the row's box shows the selection
// and the pointer instead (BrowserTree::drawRow).
class SidebarDelegate : public BrowserDelegate {
public:
  using BrowserDelegate::BrowserDelegate;

  void setRows(bool rows) { m_rows = rows; }

  void paint(QPainter* painter, const QStyleOptionViewItem& given, const QModelIndex& index) const override {
    // The menu's row as a selected one (mitcad#3262).
    const QStyleOptionViewItem option = shownOption(given, index);
    if (!m_rows && option.state.testFlag(QStyle::State_Selected)) {
      QColor fill = accentColor(option.palette);
      fill.setAlphaF(option.state.testFlag(QStyle::State_Active) ? 0.30f : 0.16f);
      const QRect cell = option.rect;
      const QRect band(cell.left() + 2, cell.top() + 1, option.widget->width() - cell.left() - 4 - 2,
                       cell.height() - 2);
      painter->save();
      painter->setRenderHint(QPainter::Antialiasing);
      painter->setPen(Qt::NoPen);
      painter->setBrush(fill);
      painter->drawRoundedRect(band, 7, 7);
      painter->restore();
    } else if (!m_rows) {
      const QRect cell = option.rect;
      const QRectF band(cell.left() + 2, cell.top() + 1, option.widget->width() - cell.left() - 4 - 2,
                        cell.height() - 2);
      // The active component's tint (mitcad#2618) where the band would be.
      paintActiveTint(painter, band, 7, activeTintOf(index, false));
      if (ownerMarked(option, index)) {
        // The owner's mark (mitcad#1704) where the band would be.
        paintOwnerMark(painter, band, 7, accentColor(option.palette));
      }
    }
    BrowserDelegate::paint(painter, option, index);
  }

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QSize size = BrowserDelegate::sizeHint(option, index);
    // At least 26 px with the Standard spacing (mitcad#2513: less or more
    // with the others).
    size.setHeight(spacedHeight(option, 26, size.height()));
    return size;
  }

protected:
  void initStyleOption(QStyleOptionViewItem* option, const QModelIndex& index) const override {
    BrowserDelegate::initStyleOption(option, index);
    // The band is the highlight; the name in semibold.
    if (option->state.testFlag(QStyle::State_Selected)) {
      option->state &= ~QStyle::State_Selected;
      option->font.setWeight(QFont::DemiBold);
      option->fontMetrics = QFontMetrics(option->font);
    }
    if (m_rows) {
      option->state &= ~QStyle::State_MouseOver; // the box shows it
    }
  }

private:
  bool m_rows = false;
};

// The rows of the tree in a Docked panel (mitcad#251): at least the panels'
// row height, a selected row a rounded band of the accent colour behind the
// whole row (WindowStyle) instead of the style's highlight.
class PanelDelegate : public BrowserDelegate {
public:
  using BrowserDelegate::BrowserDelegate;

  void paint(QPainter* painter, const QStyleOptionViewItem& given, const QModelIndex& index) const override {
    // The menu's row as a selected one (mitcad#3262).
    const QStyleOptionViewItem option = shownOption(given, index);
    paintPanelRowBand(painter, option, index);
    const QColor tint = activeTintOf(index, option.state.testFlag(QStyle::State_Selected));
    const bool owner = ownerMarked(option, index);
    if (tint.isValid() || owner) {
      int width = option.rect.right() + 1;
      if (const auto* view = qobject_cast<const QAbstractItemView*>(option.widget)) {
        width = view->viewport()->width();
      }
      const QRectF band(panel::kRowInset, option.rect.top() + 1, std::max(0, width - 2 * panel::kRowInset),
                        option.rect.height() - 2);
      // The active component's tint (mitcad#2618) where the selection's
      // band would be.
      paintActiveTint(painter, band, panel::kRowRadius, tint);
      if (owner) {
        // The owner's mark (mitcad#1704) there too, in the same action blue.
        paintOwnerMark(painter, band, panel::kRowRadius, actionColor());
      }
    }
    BrowserDelegate::paint(painter, panelRowOption(option), index);
  }

  QSize sizeHint(const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    QSize size = BrowserDelegate::sizeHint(option, index);
    // At least the panels' row height with the Standard spacing
    // (mitcad#2513: less or more with the others).
    size.setHeight(spacedHeight(option, panel::kRowHeight, size.height()));
    return size;
  }

};

struct OriginDatum {
  const char* uid;
  const char* name;
  const char* icon;
};
const OriginDatum kOriginDatums[] = {
    {"origin", "O", "construction-point"}, {"x", "X", "construction-axis"},
    {"y", "Y", "construction-axis"},       {"z", "Z", "construction-axis"},
    {"xy", "XY", "offset-plane"},          {"xz", "XZ", "offset-plane"},
    {"yz", "YZ", "offset-plane"}};

// An origin datum's row name: a plane by the name Preferences › Display ›
// Origin planes gives it (mitcad#3284), the built-in label without one; the
// row keeps the datum's uid, which picks and the model use.
QString originDatumName(const OriginDatum& datum) {
  return originPlaneLabel(QString::fromLatin1(datum.uid), QString::fromLatin1(datum.name));
}

SelectKind datumKind(const QString& type) {
  // A joint origin's datum is a plane with its frame (mitcad#55), as a
  // coordinate system's (mitcad#1775).
  if (type == QStringLiteral("construction_plane") || type == QStringLiteral("joint_origin") ||
      type == QStringLiteral("coordinate_system") || type.size() == 2) {
    return SelectKind::Plane;
  }
  if (type == QStringLiteral("construction_axis") || type.size() == 1) {
    return SelectKind::Axis;
  }
  // An Intersection Curve's row picks the feature, as its curve in the view
  // does (mitcad#1405); so does a Helix Curve's (mitcad#1777).
  if (DocumentSnapshot::Feature::makesCurve(type)) {
    return SelectKind::Feature;
  }
  return SelectKind::Point;
}

QString itemKey(const SelectionItem& item) {
  return QStringLiteral("%1|%2|%3")
      .arg(static_cast<unsigned>(item.kind))
      .arg(item.owner, item.occurrence);
}

// A body's print bed face in its row's tooltip (mitcad#731): "end face of
// Extrude1" by the feature and role of its name ("a face of Base1" for
// roles without a plain word), or why it cannot lie on the bed: "gone" and
// "not planar" for the model's own two reasons (document/print_bed.rs),
// "not printed" for a surface body's, else the model's reason as it is
// (mitcad#737), such as a renamed face whose plane is not found.
QString printBedText(const DocumentSnapshot& snapshot, const DocumentSnapshot::Body& body) {
  const QString& error = body.printBedError;
  if (error == QLatin1String("the print bed face is gone")) {
    return QObject::tr("gone");
  }
  if (error == QLatin1String("the print bed face is not planar")) {
    return QObject::tr("not planar");
  }
  if (error == QLatin1String("a surface body is not printed")) {
    return QObject::tr("not used, a surface body is not printed");
  }
  if (!error.isEmpty()) {
    return error;
  }
  const QString face = body.printBedFaces.value(0, body.printBedFace);
  const QString feature = face.section(QLatin1Char(':'), 0, 0);
  QString role = face.section(QLatin1Char(':'), 1).section(QLatin1Char('('), 0, 0).section(QLatin1Char('#'), 0, 0);
  // A box's sides are side0 to side3.
  while (role.startsWith(QStringLiteral("side")) && !role.isEmpty() && role.back().isDigit()) {
    role.chop(1);
  }
  const DocumentSnapshot::Feature* made = snapshot.feature(feature);
  const QString name = made != nullptr ? made->name : feature;
  if (role == QStringLiteral("end")) {
    return QObject::tr("end face of %1").arg(name);
  }
  if (role == QStringLiteral("start")) {
    return QObject::tr("start face of %1").arg(name);
  }
  if (role == QStringLiteral("side")) {
    return QObject::tr("side face of %1").arg(name);
  }
  if (role == QStringLiteral("top")) {
    return QObject::tr("top face of %1").arg(name);
  }
  if (role == QStringLiteral("bottom")) {
    return QObject::tr("bottom face of %1").arg(name);
  }
  return QObject::tr("a face of %1").arg(name);
}

// A joint's row (mitcad#55): its kind, whether it holds and its values
// ("Joint1: revolute, placed, rz 30 deg"); a rigid group's members.
QString jointTooltip(const DocumentSnapshot& snapshot, const DocumentSnapshot::Feature& feature) {
  if (feature.type == QStringLiteral("constraint_set")) {
    for (const QJsonValue& value : snapshot.joints.value(QStringLiteral("constraints")).toArray()) {
      const QJsonObject set = value.toObject();
      if (set.value(QStringLiteral("uid")).toString() == feature.uid) {
        return QObject::tr("%1: %n row(s), %2", nullptr, set.value(QStringLiteral("rows")).toArray().size())
            .arg(feature.name, set.value(QStringLiteral("state")).toString());
      }
    }
    return feature.name;
  }
  // A motion link (mitcad#466): "MotionLink1: gear, Joint1 rz to Joint2 rz,
  // placed".
  if (feature.isMotionLink()) {
    for (const QJsonValue& value : snapshot.joints.value(QStringLiteral("links")).toArray()) {
      const QJsonObject link = value.toObject();
      if (link.value(QStringLiteral("uid")).toString() == feature.uid) {
        const auto side = [&link](const char* key) {
          const QJsonObject s = link.value(QLatin1String(key)).toObject();
          return QStringLiteral("%1 %2").arg(s.value(QStringLiteral("name")).toString(),
                                             s.value(QStringLiteral("motion")).toString());
        };
        return QObject::tr("%1: %2, %3 to %4, %5")
            .arg(feature.name, link.value(QStringLiteral("coupling")).toString(), side("a"), side("b"),
                 link.value(QStringLiteral("state")).toString());
      }
    }
    return feature.name;
  }
  if (feature.type == QStringLiteral("rigid_group")) {
    for (const QJsonValue& value : snapshot.joints.value(QStringLiteral("rigid_groups")).toArray()) {
      const QJsonObject group = value.toObject();
      if (group.value(QStringLiteral("uid")).toString() == feature.uid) {
        return QObject::tr("%1: moves %2 as one")
            .arg(feature.name, group.value(QStringLiteral("names")).toVariant().toStringList().join(QStringLiteral(", ")));
      }
    }
    return feature.name;
  }
  const QJsonObject joint = snapshot.joint(feature.uid);
  if (joint.isEmpty()) {
    return feature.shownName(); // a joint origin too (mitcad#7050)
  }
  QStringList parts{joint.value(QStringLiteral("kind")).toString(), joint.value(QStringLiteral("state")).toString()};
  const QJsonObject values = joint.value(QStringLiteral("values")).toObject();
  for (auto it = values.begin(); it != values.end(); ++it) {
    const bool turn = it.key().startsWith(QLatin1Char('r'));
    const double value = turn ? it.value().toDouble() * 57.29577951308232 : it.value().toDouble();
    parts << QStringLiteral("%1 %2 %3")
                 .arg(it.key(), QString::number(std::round(value * 1e4) / 1e4, 'g', 10),
                      turn ? QStringLiteral("deg") : QStringLiteral("mm"));
  }
  const QString message = mitcad::modelMessage(joint.value(QStringLiteral("message")).toString());
  if (!message.isEmpty()) {
    parts << message;
  }
  return QStringLiteral("%1: %2").arg(feature.name, parts.join(QStringLiteral(", ")));
}


// An analysis' icon by its type: Section, Print (mitcad#620) or Draft
// Analysis (mitcad#2166).
QString analysisIcon(const QString& type) {
  // The surface quality analyses (mitcad#2517).
  if (isSurfaceAnalysis(type)) {
    return surfaceAnalysisIcon(type);
  }
  return type == QStringLiteral("print")   ? QStringLiteral("print-analysis")
         : type == QStringLiteral("draft") ? QStringLiteral("draft-analysis")
         // Point Cloud Deviation (mitcad#2240).
         : type == QStringLiteral("point_cloud_deviation") ? QStringLiteral("point-cloud-deviation")
         // Minimum Radius (mitcad#2518).
         : type == QStringLiteral("min_radius") ? QStringLiteral("min-radius")
         // Minimum Distance (mitcad#2519).
         : type == QStringLiteral("minimum_distance") ? QStringLiteral("minimum-distance")
         // Accessibility Analysis (mitcad#2638).
         : type == QStringLiteral("accessibility") ? QStringLiteral("accessibility-analysis")
         // An interference check (mitcad#2664).
         : type == QStringLiteral("interference") ? QStringLiteral("interference")
         // Thickness Analysis (mitcad#2639).
         : type == QStringLiteral("thickness") ? QStringLiteral("thickness-analysis")
         // Curvature Comb (mitcad#3636).
         : type == QStringLiteral("curvature_comb") ? QStringLiteral("curvature-comb")
         // Symmetry Check (mitcad#3867).
         : type == QStringLiteral("symmetry") ? QStringLiteral("symmetry-check")
         // Surface Type Analysis (mitcad#5960).
         : type == QStringLiteral("surface_type") ? QStringLiteral("surface-type-analysis")
         // Tolerance Stack (mitcad#7237).
         : type == QStringLiteral("tolerance_stack") ? QStringLiteral("tolerance-stack")
         // Manufacturing Check (mitcad#7292).
         : type == QStringLiteral("manufacturing") ? QStringLiteral("manufacturing-check")
                                                  : QStringLiteral("section-analysis");
}

// An analysis that is not drawn in the view (an interference check,
// mitcad#2664; a tolerance stack, mitcad#7237; a manufacturing check,
// mitcad#7292): no light bulb, never dimmed as hidden.
bool analysisDrawn(const QString& type) {
  return type != QStringLiteral("interference") && type != QStringLiteral("tolerance_stack") &&
         type != QStringLiteral("manufacturing");
}

// Esc during an eye swipe (mitcad#5167), wherever the keyboard is: it
// cancels the swipe and goes nowhere else (no command's panel, no shortcut
// takes it). Installed on the application while the swipe goes on.
class EyeSwipeKeys : public QObject {
public:
  EyeSwipeKeys(QObject* parent, std::function<void()> cancel) : QObject(parent), m_cancel(std::move(cancel)) {}

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride || event->type() == QEvent::KeyPress) {
      if (static_cast<QKeyEvent*>(event)->key() == Qt::Key_Escape) {
        event->accept();
        if (event->type() == QEvent::KeyPress) {
          m_cancel();
        }
        return true;
      }
    }
    return QObject::eventFilter(watched, event);
  }

private:
  std::function<void()> m_cancel;
};

} // namespace

QString BrowserNode::shownName() const { return DocumentSnapshot::Feature::shownName(featureType, name); }

SelectionItem BrowserNode::item() const {
  SelectionItem item;
  item.occurrence = occurrence;
  item.owner = uid;
  switch (type) {
  case Type::Body:
    item.kind = SelectKind::Body;
    if (mesh) {
      item.geometry = QStringLiteral("mesh"); // as the view's picks have it
    }
    break;
  case Type::Sketch:
    item.kind = SelectKind::Sketch;
    break;
  case Type::Datum:
  case Type::OriginDatum:
    item.kind = datumKind(type == Type::Datum ? featureType : uid);
    // An Intersection Curve's row picks its curve (mitcad#1417), as the view
    // does.
    item.geometry = item.kind == SelectKind::Feature ? featureCurveGeometry() : SelectionItem::kindName(item.kind);
    break;
  case Type::Component:
    if (occurrence.isEmpty()) {
      return SelectionItem(); // the root is everything
    }
    item.kind = SelectKind::Component;
    break;
  case Type::Joint:
    // A feature, as the timeline gives it (Drive Joint takes it).
    item.kind = SelectKind::Feature;
    break;
  case Type::SheetRules:
    item.kind = SelectKind::Feature;
    break;
  case Type::FlatPattern:
    item.kind = SelectKind::Body;
    break;
  case Type::SketchCurve:
    // As the view's pick of the curve (mitcad#1978).
    item.kind = SelectKind::SketchCurve;
    item.name = curve;
    item.geometry = featureType;
    break;
  default:
    return SelectionItem();
  }
  return item;
}

// A row whose right click keeps what is selected, as its menu acts on it: a
// selection set's (mitcad#2192) and the Notebook's that pin or name a place.
static bool keepsSelection(BrowserNode::Type type) {
  return type == BrowserNode::Type::SelectionSet || notebookMenuTakesSelection(type);
}

// The tree: clicks on a light bulb or a radio button do not select the row,
// F2 renames and Delete deletes. A slow second click on the name of the row
// that is selected and current renames it too (mitcad#177): when the
// double-click interval has passed without a second click, so that a
// double-click keeps its own action, and not after a drag.
class BrowserTree : public QTreeWidget {
public:
  explicit BrowserTree(BrowserPanel& panel)
      : QTreeWidget(&panel), m_panel(panel),
        m_delegate(chromeStyle() == ChromeStyle::Floating ? static_cast<BrowserDelegate*>(new SidebarDelegate(this))
                                                          : static_cast<BrowserDelegate*>(new PanelDelegate(this))) {
    setItemDelegate(m_delegate);
    // A hidden row's icon faded (mitcad#4126), and in the Docked layout its
    // name in the darker (lighter) grey of the solid panel (mitcad#4676).
    m_delegate->setFadeHidden(true);
    m_delegate->setHiddenNameRole(browserHiddenNameRole());
    if (chromeStyle() == ChromeStyle::Floating) {
      m_sidebar = static_cast<SidebarDelegate*>(m_delegate);
    }
    // Rename's fx (mitcad#3861): the editor ends and the panel asks for the
    // row's name formula.
    // A sketch row's plane, read as its tooltip shows (mitcad#4296).
    m_delegate->setRowTip([this](const QModelIndex& index, const QString& own) {
      return m_panel.rowTip(itemFromIndex(index.siblingAtColumn(kName)), own);
    });
    m_delegate->setNameFormula([this](const QModelIndex& index) {
      QTreeWidgetItem* item = itemFromIndex(index);
      if (item != nullptr) {
        m_panel.nameFormulaClicked(item);
      }
    });
    m_renameTimer.setSingleShot(true);
    QObject::connect(&m_renameTimer, &QTimer::timeout, this, [this] { emit m_panel.renameClicked(m_renameNode); });
    TestSync::watch(&m_renameTimer); // UI tests wait for the rename to start
    // The eye swipe at the rows' edges scrolls them (mitcad#5167).
    m_swipeScroll.setInterval(60);
    QObject::connect(&m_swipeScroll, &QTimer::timeout, this, [this] { scrollSwipe(); });
    m_swipeKeys = new EyeSwipeKeys(this, [this] { cancelSwipe(); });
  }

  QSize minimumSizeHint() const override { return dockedTreeMinimumSize(this, QTreeWidget::minimumSizeHint()); }

  // Forgets a slow second click that has not yet started a rename.
  void cancelSlowClick() {
    m_renameTimer.stop();
    m_renamePress = false;
  }

  bool isEditing() const { return state() == QAbstractItemView::EditingState; }

  bool cancelEdit() {
    if (state() != QAbstractItemView::EditingState) {
      return false;
    }
    if (QWidget* editor = indexWidget(currentIndex())) {
      closeEditor(editor, QAbstractItemDelegate::RevertModelCache);
    }
    return true;
  }

  // Where a row's name, light bulb and radio button are in the viewport.
  BrowserDelegate::Parts partsOf(QTreeWidgetItem* item) const {
    const QModelIndex index = indexFromItem(item, kName);
    QStyleOptionViewItem option;
    initViewItemOption(&option);
    option.rect = visualRect(index);
    return m_delegate->parts(option, index);
  }

  // The Activate radio button and the Show eye in the right column
  // (mitcad#2223): the rows laid out and painted again.
  void setPlaces(bool activateRight, bool eyeRight) {
    m_delegate->setPlaces(activateRight, eyeRight);
    scheduleDelayedItemsLayout(); // the rows' size hints changed
    viewport()->update();
  }

  // The rows' spacing (mitcad#2513): the rows laid out again at once with
  // their new height, the row at the top of the view still at the top
  // (scrolled per pixel, the same scroll value would show other rows); the
  // selection, the current row and what is open stay as they were.
  void setSpacing(BrowserRowSpacing spacing) {
    if (spacing == m_delegate->spacing()) {
      return;
    }
    const QPersistentModelIndex top =
        verticalScrollBar()->value() > 0 ? QPersistentModelIndex(indexAt(QPoint(1, 1))) : QPersistentModelIndex();
    m_delegate->setSpacing(spacing);
    doItemsLayout();
    if (top.isValid()) {
      scrollTo(top, QAbstractItemView::PositionAtTop);
    }
    viewport()->update();
  }

  // The isolated marker's slots (mitcad#3243, mitcad#3604): the rows laid
  // out again when they come or go.
  void setMarkerSlots(int slotCount) {
    if (slotCount == m_delegate->markerSlots()) {
      return;
    }
    m_delegate->setMarkerSlots(slotCount);
    scheduleDelayedItemsLayout();
    viewport()->update();
  }

  // The active component's header tint (mitcad#2618): the rows painted
  // again.
  void setActiveTint(bool on) {
    if (on == m_delegate->activeTint()) {
      return;
    }
    m_delegate->setActiveTint(on);
    viewport()->update();
  }
  // The tint behind a row now (BrowserDelegate::activeTintOf), for the panel's
  // log and tests.
  QColor activeTintOf(QTreeWidgetItem* item) const {
    const QModelIndex index = indexFromItem(item, kName);
    const bool selected = shownSelected(index);
    return m_delegate->activeTintOf(index, selected);
  }
  // The role a hidden row's name is drawn in (mitcad#4676), for the panel's
  // log.
  ColorRole hiddenNameRole() const { return m_delegate->hiddenNameRole(); }

  // The row whose Browser menu is open (mitcad#3262, BrowserPanel::setMenuRow),
  // none for nullptr: painted as a selected row, without being selected.
  void setMenuRow(QTreeWidgetItem* item) {
    m_delegate->setMenuRow(item != nullptr ? indexFromItem(item, kName) : QModelIndex());
    viewport()->update();
  }
  // The row of the drawn joint under the pointer in the 3D view
  // (mitcad#4351, BrowserPanel::pointFromView), none for nullptr: painted
  // as the row under the pointer, the row hover's HoverFill.
  void setViewPointedRow(QTreeWidgetItem* item) {
    const QPersistentModelIndex index(item != nullptr ? indexFromItem(item, kName) : QModelIndex());
    if (index == m_viewPointed) {
      return;
    }
    m_viewPointed = index;
    viewport()->update();
  }
  bool isViewPointed(const QModelIndex& index) const {
    return m_viewPointed.isValid() && index.isValid() && m_viewPointed == index.siblingAtColumn(kName);
  }
  // Whether a row is painted as selected: selected, or the menu's row.
  bool shownSelected(const QModelIndex& index) const {
    return (selectionModel() != nullptr && selectionModel()->isSelected(index)) || m_delegate->isMenuRow(index);
  }
  bool shownSelected(QTreeWidgetItem* item) const { return shownSelected(indexFromItem(item, kName)); }
  // The design policy's badges (mitcad#4042): the rows laid out and painted
  // again with them or without them.
  void setShowPolicy(bool on) {
    if (on == m_delegate->showPolicy()) {
      return;
    }
    m_delegate->setShowPolicy(on);
    scheduleDelayedItemsLayout(); // the rows' size hints changed
    viewport()->update();
  }
  // The feature rows' sketch buttons (mitcad#3199): the rows laid out and
  // painted again with them or without them.
  void setSketchButtons(bool on) {
    if (on == m_delegate->sketchButtons()) {
      return;
    }
    m_delegate->setSketchButtons(on);
    m_delegate->setSketchHover(QModelIndex(), -1);
    scheduleDelayedItemsLayout(); // the rows' size hints changed
    viewport()->update();
  }
  // The Show eye after each of them (mitcad#7398), the same way.
  void setSketchEyes(bool on) {
    m_delegate->setSketchEyes(on);
    scheduleDelayedItemsLayout(); // the rows' size hints changed
    viewport()->update();
  }
  // The sketch button at a point of the viewport: its row's item and its
  // place in the row's Parts::sketches; -1 on none.
  int sketchButtonAt(const QPoint& at, QTreeWidgetItem** item = nullptr) const {
    QTreeWidgetItem* row = itemAt(at);
    if (item != nullptr) {
      *item = row;
    }
    if (row == nullptr || !m_delegate->sketchButtons() || state() == QAbstractItemView::EditingState) {
      return -1;
    }
    return partsOf(row).sketchAt(at);
  }
  // The sketch whose menu a right click at a point asks for: its button's,
  // or its Show eye's (mitcad#7398), as a right click on the eye of the
  // sketch's own row gives that row's menu; -1 on neither.
  int sketchMenuAt(const QPoint& at) const {
    const int button = sketchButtonAt(at);
    if (button >= 0 || !m_delegate->sketchEyes() || state() == QAbstractItemView::EditingState) {
      return button;
    }
    QTreeWidgetItem* const row = itemAt(at);
    return row != nullptr ? partsOf(row).sketchEyeAt(at) : -1;
  }
  // The pointer at `at` (outside the viewport: none): the sketch button
  // under it on its faint box.
  void setSketchHover(const QPoint& at) {
    QTreeWidgetItem* row = nullptr;
    const int button = viewport()->rect().contains(at) ? sketchButtonAt(at, &row) : -1;
    const QModelIndex index = button >= 0 ? indexFromItem(row, kName) : QModelIndex();
    if (m_delegate->sketchHovered(index, button)) {
      return;
    }
    if (m_sketchHover.isValid()) {
      viewport()->update(visualRect(m_sketchHover));
    }
    m_delegate->setSketchHover(index, button);
    m_sketchHover = index;
    if (index.isValid()) {
      viewport()->update(visualRect(index));
    }
  }

  // The Rows background (mitcad#419): each row on a box of its own.
  void setRows(bool rows) {
    m_rows = rows;
    if (m_sidebar != nullptr) {
      m_sidebar->setRows(rows);
    }
    // The pointer's row is followed without a button (setHover).
    if (rows) {
      m_tracking = viewport()->hasMouseTracking();
      viewport()->setMouseTracking(true);
    } else {
      viewport()->setMouseTracking(m_tracking);
    }
    setHover(QModelIndex());
    viewport()->update();
  }

  // The row under the pointer, whose box is tinted (the Rows background)
  // and whose gear shows (a configurable component's, mitcad#2778).
  void setHover(const QModelIndex& index) {
    if (m_hover == index) {
      return;
    }
    const QModelIndex before = m_hover;
    m_hover = index;
    m_delegate->setHovered(index);
    if (m_rows) {
      viewport()->update();
      return;
    }
    for (const QModelIndex& row : {before, index}) {
      if (row.isValid() && row.data(kOptionsRole).toBool()) {
        viewport()->update(visualRect(row));
      }
    }
  }

  // A row's box with the Rows background, in the viewport's coordinates:
  // from its arrow's place before it to the end of its name or radio
  // button, a little shorter than the row so that the view shows between
  // rows. With the radio button or the eye in the right column
  // (mitcad#2223) every row's box reaches the column's edge at the card's
  // right. Empty for a row not laid out.
  QRect rowBox(const QModelIndex& index) const {
    const QRect cell = visualRect(index);
    if (cell.isEmpty()) {
      return QRect();
    }
    const int left = cell.left() - indentation() + 2;
    const int edge = viewport()->width() - 1;
    const int right = m_delegate->anyRight() ? edge : std::min(boxEnd(index, cell, false), edge);
    return QRect(QPoint(left, cell.top() + 2), QPoint(std::max(left, right), cell.bottom() - 2));
  }

  // The gap between a row's box and the box of the row below it
  // (mitcad#2414), in the viewport's coordinates: as wide as both boxes
  // have in common. It shows the view, but belongs to the row stack: the
  // wheel there scrolls the rows rather than the camera (rowsRegion). Empty
  // when either row is not laid out or the boxes have nothing in common.
  QRect gapBelow(const QModelIndex& index) const {
    const QRect above = rowBox(index);
    const QRect below = rowBox(indexBelow(index));
    if (above.isEmpty() || below.isEmpty() || below.top() <= above.bottom() + 1) {
      return QRect();
    }
    const int left = std::max(above.left(), below.left());
    const int right = std::min(above.right(), below.right());
    if (right < left) {
      return QRect();
    }
    return QRect(QPoint(left, above.bottom() + 1), QPoint(right, below.top() - 1));
  }

  // Where a row's box would end with its whole name (mitcad#1932: the bare
  // card widens to it), in the viewport's coordinates, the right column
  // (mitcad#2223) right after it; -1 for a row not laid out.
  int fullBoxEnd(const QModelIndex& index) const {
    QRect cell = visualRect(index);
    if (cell.height() <= 0) {
      return -1;
    }
    // Room for any name. The column may be narrower than the row's
    // indentation in a panel not laid out yet (mitcad#7577).
    cell.setWidth(kUnboundedWidth);
    return boxEnd(index, cell, true);
  }

  // Whether a row has a fold control (mitcad#3257): a row with a child in
  // the tree, as the view draws its arrow; a leaf row has none.
  static bool hasBranch(const QTreeWidgetItem* item) {
    if (item == nullptr) {
      return false;
    }
    for (int i = 0; i < item->childCount(); ++i) {
      if (!item->child(i)->isHidden()) {
        return true;
      }
    }
    return item->childIndicatorPolicy() == QTreeWidgetItem::ShowIndicator;
  }

  // A row's fold control (mitcad#3257), in the viewport's coordinates: the
  // indentation step before the row's icon, where the style centres the
  // row's arrow (the click area the view had alone), and the half step
  // before it, blank on this row (its parent's level), as high as the row:
  // a wider target without a wider indentation. Clipped at the viewport's
  // edge (the top row's has no room before its step). Empty for a leaf row
  // or a row not laid out. A press there folds or opens the row
  // (mousePressEvent); the pointer on the row shows it (paintFold).
  QRect foldRect(const QModelIndex& index) const {
    const QRect cell = visualRect(index);
    QTreeWidgetItem* const item = itemFromIndex(index);
    if (cell.isEmpty() || !itemsExpandable() || !hasBranch(item) ||
        (item->parent() == nullptr && !rootIsDecorated())) {
      return QRect();
    }
    const int step = indentation();
    const int width = step + step / 2;
    QRect fold = isRightToLeft() ? QRect(cell.right() + 1, cell.top(), width, cell.height())
                                 : QRect(cell.left() - width, cell.top(), width, cell.height());
    fold.setLeft(std::max(fold.left(), 0));
    fold.setRight(std::min(fold.right(), viewport()->width() - 1));
    return fold.width() > 0 ? fold : QRect();
  }
  QRect foldRectOf(QTreeWidgetItem* item) const { return foldRect(indexFromItem(item, kName)); }

  // The row whose fold control the pointer at `at` is on (mitcad#3257), or
  // none: its control shows (paintFold). Logged with the rect it is painted
  // in, the click area's ("Browser fold hover Root/Bodies: 8,40 24 x 22",
  // "Browser fold hover none"), in the viewport's logical pixels.
  void setFoldHover(const QPoint& at) {
    QModelIndex index = indexAt(at);
    if (index.isValid()) {
      index = index.siblingAtColumn(kName);
    }
    const QModelIndex on = index.isValid() && foldRect(index).contains(at) ? index : QModelIndex();
    if (m_foldHover == on) {
      return;
    }
    const QModelIndex before = m_foldHover;
    m_foldHover = on;
    for (const QModelIndex& row : {before, on}) {
      const QRect fold = row.isValid() ? foldRect(row) : QRect();
      if (!fold.isEmpty()) {
        viewport()->update(fold.adjusted(-1, -1, 1, 1));
      }
    }
    if (!on.isValid()) {
      qDebug().noquote() << QStringLiteral("Browser fold hover none");
      return;
    }
    const QRect fold = foldRect(on);
    qDebug().noquote() << QStringLiteral("Browser fold hover %1: %2,%3 %4 x %5")
                              .arg(m_panel.nodeOf(itemFromIndex(on)).path)
                              .arg(fold.left())
                              .arg(fold.top())
                              .arg(fold.width())
                              .arg(fold.height());
  }
  void clearFoldHover() { setFoldHover(QPoint(-1, -1)); }

  // Opens (`open`) or folds a row with children (mitcad#3257): its fold
  // control, its context menu's Expand and Collapse, the + and - keys.
  // Nothing for a leaf row or one already so. The tree logs the change
  // (BrowserPanel's itemExpanded and itemCollapsed).
  void foldRow(QTreeWidgetItem* item, bool open) {
    if (!hasBranch(item) || item->isExpanded() == open) {
      return;
    }
    item->setExpanded(open);
  }

protected:
  // Where dragged rows would go (mitcad#2103): a line before or after the
  // row, or a frame around the row they would go into, in the color of a
  // drop taken (DropAllowed) or refused (DropRefused); a parent change
  // refused with the model's reason in a note under the row (mitcad#3194).
  void paintEvent(QPaintEvent* event) override {
    QTreeWidget::paintEvent(event);
    QTreeWidgetItem* const dropItem = itemFromIndex(m_dropIndex);
    if (dropItem == nullptr) {
      return;
    }
    const QRect row = visualItemRect(dropItem);
    if (row.isEmpty()) {
      return;
    }
    QPainter painter(viewport());
    painter.setRenderHint(QPainter::Antialiasing);
    const QColor color = themeColor(m_dropAllowed ? ColorRole::DropAllowed : ColorRole::DropRefused, palette());
    const double left = std::max(0, row.left() - indentation());
    const double right = viewport()->width() - 2.0;
    if (m_dropPlace == BrowserDrop::Onto || m_dropPlace == BrowserDrop::Into) {
      painter.setPen(QPen(color, 2.0));
      painter.setBrush(Qt::NoBrush);
      painter.drawRoundedRect(QRectF(QPointF(left + 1.0, row.top() + 1.0), QPointF(right, row.bottom())), 3.0, 3.0);
      if (!m_dropNote.isEmpty()) {
        paintDropNote(painter, dropItem, row, color);
      }
      return;
    }
    const double y = m_dropPlace == BrowserDrop::Before ? row.top() + 1.0 : row.bottom();
    painter.setPen(QPen(color, 3.0, Qt::SolidLine, Qt::RoundCap));
    painter.drawLine(QPointF(left + 2.0, y), QPointF(right - 1.0, y));
  }

  // Why the rows cannot go into the parent under the pointer (mitcad#3194):
  // the model's reasons in a box under its row (over it at the view's
  // bottom), from its name to the view's right edge, wrapped, framed in
  // the refusal's `color`.
  void paintDropNote(QPainter& painter, QTreeWidgetItem* item, const QRect& row, const QColor& color) {
    const QRect view = viewport()->rect();
    constexpr int kPad = 6;
    constexpr int kMargin = 4;
    const int widest = std::max(120, view.width() - 2 * kMargin);
    const int width = std::min(widest, std::max(200, view.right() - kMargin - partsOf(item).name.left()));
    const int left = std::clamp(partsOf(item).name.left() - kPad, view.left() + kMargin,
                                std::max(view.left() + kMargin, view.right() - kMargin - width));
    const QFontMetrics metrics(font());
    const QRect text = metrics.boundingRect(QRect(0, 0, width - 2 * kPad, 100000), Qt::TextWordWrap, m_dropNote);
    const int height = text.height() + 2 * kPad;
    int top = row.bottom() + 3;
    if (top + height > view.bottom() && row.top() - 3 - height >= view.top()) {
      top = row.top() - 3 - height;
    }
    const QRectF box(left + 0.5, top + 0.5, width - 1.0, height - 1.0);
    painter.setPen(QPen(color, 1.0));
    painter.setBrush(themeColor(ColorRole::Raised, palette()));
    painter.drawRoundedRect(box, 4.0, 4.0);
    painter.setPen(themeColor(ColorRole::Text, palette()));
    painter.setFont(font());
    painter.drawText(QRect(left + kPad, top + kPad, width - 2 * kPad, height - 2 * kPad), Qt::TextWordWrap,
                     m_dropNote);
  }

  void drawRow(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    if (m_rows) {
      paintRowBox(painter, option, index);
    } else if (isViewPointed(index) && !shownSelected(index)) {
      // The drawn joint under the 3D view's pointer (mitcad#4351): the
      // row hover's HoverFill across the row, of the row band's radius.
      const QRectF band(panel::kRowInset, option.rect.top() + 1,
                        std::max(0, viewport()->width() - 2 * panel::kRowInset), option.rect.height() - 2);
      painter->save();
      painter->setRenderHint(QPainter::Antialiasing);
      painter->setPen(Qt::NoPen);
      painter->setBrush(themeColor(ColorRole::HoverFill, palette()));
      painter->drawRoundedRect(band, panel::kRowRadius, panel::kRowRadius);
      painter->restore();
    }
    QTreeWidget::drawRow(painter, option, index);
    paintFold(painter, index);
    paintComponentBar(painter, index);
  }

  // The keys + and - (mitcad#3257) are the focused Browser's own while no
  // name is edited: they open and fold the current row before any shortcut
  // of the window takes them (a rename's editor has the keyboard then, and
  // the 3D view's keys never come here).
  // Copy or Paste on a CAM folder, setup or operation row.
  bool camClipboardKey(QKeyEvent* key) const {
    QTreeWidgetItem* item = currentItem();
    if (item == nullptr || !(key->matches(QKeySequence::Copy) || key->matches(QKeySequence::Paste))) {
      return false;
    }
    const BrowserNode::Type type = m_panel.nodeOf(item).type;
    return type == BrowserNode::Type::CamFolder || type == BrowserNode::Type::CamSetup ||
           type == BrowserNode::Type::CamOperation;
  }

  bool event(QEvent* event) override {
    if (event->type() == QEvent::ShortcutOverride && state() != QAbstractItemView::EditingState &&
        isFoldKey(static_cast<QKeyEvent*>(event))) {
      event->accept();
      return true;
    }
    // Ctrl+C and Ctrl+V on a CAM row are the Browser's, not sketch Copy's.
    if (event->type() == QEvent::ShortcutOverride && state() != QAbstractItemView::EditingState &&
        camClipboardKey(static_cast<QKeyEvent*>(event))) {
      event->accept();
      return true;
    }
    return QTreeWidget::event(event);
  }

  // A row's fx badge has its bindings card (mitcad#862,
  // BrowserPanel::hoverBindings), not the row's tooltip.
  bool viewportEvent(QEvent* event) override {
    if (event->type() == QEvent::ToolTip) {
      const QPoint at = static_cast<QHelpEvent*>(event)->pos();
      if (QTreeWidgetItem* item = itemAt(at); item != nullptr) {
        const BrowserDelegate::Parts parts = partsOf(item);
        if (!parts.fx.isEmpty() && parts.fx.contains(at)) {
          QToolTip::hideText();
          return true;
        }
      }
    }
    return QTreeWidget::viewportEvent(event);
  }

  void mousePressEvent(QMouseEvent* event) override {
    cancelSlowClick();
    m_viewPress = QPersistentModelIndex();
    const QPoint at = event->position().toPoint();
    m_partPress = false;
    m_pressedBinding = QPersistentModelIndex();
    endSwipe(false); // a release that never came (mitcad#5167)
    m_eyePress = BrowserNode();
    // A right click on a selection set's row keeps the selection
    // (mitcad#2192): its menu's Add Selection and Replace with Selection
    // take it; selecting the row would select the set's members instead.
    // The row shows as selected while its menu is open (setMenuRow,
    // mitcad#3262). So do the Notebook's rows whose menu takes it.
    if (event->button() == Qt::RightButton) {
      QTreeWidgetItem* pressed = itemAt(at);
      if (pressed != nullptr && keepsSelection(m_panel.nodeOf(pressed).type)) {
        event->accept();
        return;
      }
      // A sketch button's menu is its sketch's (mitcad#3199): the feature's
      // row is not selected for it.
      if (sketchMenuAt(at) >= 0) {
        event->accept();
        return;
      }
    }
    if (event->button() == Qt::LeftButton && (clickFold(at) || clickPart(at, false))) {
      // The press is consumed here, so its moves and its release must not
      // reach the view either: its pressed index would still be an earlier
      // row, and a small move or the release would select a range from it
      // (mitcad#344).
      m_partPress = true;
      event->accept();
      return;
    }
    // A press on the name of the row already selected and current, without
    // modifiers: perhaps the slow second click that renames it. Not on a
    // named view's row (mitcad#5677): a click there shows the view again,
    // F2 and the menu's Rename rename it.
    QTreeWidgetItem* item = itemAt(at);
    const bool plainLeft = event->button() == Qt::LeftButton && event->modifiers() == Qt::NoModifier;
    const bool namedView = item != nullptr && m_panel.nodeOf(item).type == BrowserNode::Type::NamedView;
    m_renamePress = plainLeft && item != nullptr && !namedView && item == currentItem() && item->isSelected() &&
                    (item->flags() & Qt::ItemIsEditable) && state() != QAbstractItemView::EditingState &&
                    partsOf(item).name.contains(at);
    // A plain left press on a named view's row: perhaps the click that
    // shows the view (mitcad#5677), decided at the release.
    m_viewPress = plainLeft && namedView && state() != QAbstractItemView::EditingState
                      ? QPersistentModelIndex(indexFromItem(item))
                      : QPersistentModelIndex();
    m_pressAt = at;
    // A CAM operation's row may be dragged onto another (mitcad#1013), body
    // and component rows onto folders and their parents' rows (mitcad#2103):
    // with the rows selected with them (a press on a selected row keeps the
    // selection), taken before the press changes it.
    m_camDragging = false;
    m_camPress = event->button() == Qt::LeftButton && item != nullptr ? m_panel.nodeOf(item) : BrowserNode();
    m_dragSources.clear();
    m_parentVerdicts.reset();
    // Any row a selection set takes (mitcad#3261: a body's, a component's,
    // a sketch's, a datum's, a joint's or a feature's, not a set's link)
    // may be dragged onto a set's row, with the rows selected with it.
    m_setSources = setRowsDraggedWith(item, m_camPress);
    if (m_camPress.type == BrowserNode::Type::Body ||
        (m_camPress.type == BrowserNode::Type::Component && !m_camPress.occurrence.isEmpty())) {
      m_dragSources = draggedWith(item, m_camPress);
    } else if (BrowserPanel::movesToComponent(m_camPress)) {
      // A sketch's or a construction feature's row (mitcad#3413), with the
      // selected rows of its kind in its occurrence: onto a component's row
      // to move there (dropFor).
      for (const BrowserNode& row : draggedWith(item, m_camPress)) {
        if (BrowserPanel::movesToComponent(row) && row.component == m_camPress.component &&
            row.occurrence == m_camPress.occurrence &&
            std::none_of(m_dragSources.cbegin(), m_dragSources.cend(),
                         [&row](const BrowserNode& taken) { return taken.uid == row.uid; })) {
          m_dragSources.append(row);
        }
      }
    } else if (!BrowserPanel::folderList(m_camPress).isEmpty()) {
      // A folder's row (mitcad#8211), with the selected ones of its list:
      // before or after another folder of it.
      for (const BrowserNode& row : draggedWith(item, m_camPress)) {
        if (BrowserPanel::sameFolderList(row, m_camPress)) {
          m_dragSources.append(row);
        }
      }
    } else if (m_camPress.type == BrowserNode::Type::CamManualCode) {
      // A lathe setup's block of manual G-code (mitcad#2532): itself alone,
      // with the drop's line or frame (dropFor).
      m_dragSources = {m_camPress};
    } else if (m_camPress.type != BrowserNode::Type::CamOperation && m_setSources.isEmpty()) {
      m_camPress = BrowserNode();
    }
    QTreeWidget::mousePressEvent(event);
  }

  void mouseMoveEvent(QMouseEvent* event) override {
    if (m_partPress) {
      // A press on an eye moved past the drag distance: the eye swipe
      // (mitcad#5167) over the rows the pointer passes.
      if (m_eyePress.isValid() && (event->buttons() & Qt::LeftButton)) {
        const QPoint at = event->position().toPoint();
        if (!m_swiping && (at - m_eyePressAt).manhattanLength() >= QApplication::startDragDistance()) {
          startSwipe();
        }
        if (m_swiping) {
          swipeTo(at);
        }
      }
      event->accept();
      return;
    }
    if (m_camPress.isValid() && (event->buttons() & Qt::LeftButton)) {
      if (!m_camDragging &&
          (event->position().toPoint() - m_pressAt).manhattanLength() >= QApplication::startDragDistance()) {
        m_camDragging = true;
        m_renamePress = false;
        viewport()->setCursor(Qt::ClosedHandCursor);
      }
      if (m_camDragging) {
        if (!m_dragSources.isEmpty() || !m_setSources.isEmpty()) {
          aimDrop(event->position().toPoint());
        }
        event->accept();
        return;
      }
    }
    QTreeWidget::mouseMoveEvent(event);
  }

  void mouseReleaseEvent(QMouseEvent* event) override {
    if (m_partPress) {
      if (event->button() == Qt::LeftButton) {
        m_partPress = false;
        if (m_swiping) {
          swipeTo(event->position().toPoint());
          endSwipe(false);
        }
        m_eyePress = BrowserNode();
        const QPersistentModelIndex pressed = std::exchange(m_pressedBinding, QPersistentModelIndex());
        const QPoint at = event->position().toPoint();
        if (QTreeWidgetItem* item = itemFromIndex(pressed); item != nullptr && item == itemAt(at)) {
          const QRect badge = partsOf(item).fx;
          if (badge.contains(at)) {
            const BrowserNode node = m_panel.nodeOf(item);
            qDebug().noquote() << QStringLiteral("Browser fx click %1").arg(node.path);
            emit m_panel.bindingsRequested(node, globalRect(badge), true);
          }
        }
      }
      event->accept();
      return;
    }
    if (m_camDragging && event->button() == Qt::LeftButton &&
        (!m_dragSources.isEmpty() || !m_setSources.isEmpty())) {
      // Body or component rows let go (mitcad#2103): where dropFor takes
      // them, else nothing changes. Rows let go on a selection set's row
      // (mitcad#3261): the set takes those it does not have yet.
      m_camDragging = false;
      m_camPress = BrowserNode();
      viewport()->unsetCursor();
      aimDrop(event->position().toPoint());
      QTreeWidgetItem* const dropItem = itemFromIndex(m_dropIndex);
      const BrowserNode target = dropItem != nullptr ? m_panel.nodeOf(dropItem) : BrowserNode();
      const bool onSet = target.type == BrowserNode::Type::SelectionSet;
      const QVector<BrowserNode> setSources = std::exchange(m_setSources, {});
      const QVector<BrowserNode> dragged = std::exchange(m_dragSources, {});
      const QVector<BrowserNode> sources = onSet || dragged.isEmpty() ? setSources : dragged;
      const bool allowed = m_dropAllowed;
      const BrowserDrop place = m_dropPlace;
      clearDrop();
      m_parentVerdicts.reset();
      QStringList names;
      for (const BrowserNode& source : sources) {
        names << source.name;
      }
      const QString where = target.isValid() ? target.path : QStringLiteral("nowhere");
      if (allowed) {
        qDebug().noquote() << QStringLiteral("Browser drop: %1 %2 %3")
                                  .arg(names.join(QStringLiteral(", ")), dropWords(place), where);
        if (onSet) {
          emit m_panel.rowsDroppedOnSet(sources, target.uid);
        } else {
          emit m_panel.rowsDropped(sources, target, place);
        }
      } else {
        qDebug().noquote() << QStringLiteral("Browser drop refused: %1 %2 %3")
                                  .arg(names.join(QStringLiteral(", ")), dropWords(place), where);
      }
      event->accept();
      return;
    }
    if (m_camDragging && event->button() == Qt::LeftButton) {
      // A CAM operation let go on another operation's or a setup's row.
      m_camDragging = false;
      viewport()->unsetCursor();
      const BrowserNode source = m_camPress;
      m_camPress = BrowserNode();
      QTreeWidgetItem* onto = itemAt(event->position().toPoint());
      const BrowserNode target = onto != nullptr ? m_panel.nodeOf(onto) : BrowserNode();
      if ((target.type == BrowserNode::Type::CamOperation || target.type == BrowserNode::Type::CamSetup) &&
          !(target.type == source.type && target.uid == source.uid)) {
        emit m_panel.camOperationDropped(source, target);
      } else {
        qDebug().noquote() << QStringLiteral("Browser CAM drop: %1 nowhere").arg(source.name);
      }
      event->accept();
      return;
    }
    m_camPress = BrowserNode();
    m_dragSources.clear();
    m_setSources.clear();
    const bool slowClick = m_renamePress && event->button() == Qt::LeftButton;
    m_renamePress = false;
    const QPersistentModelIndex viewPress = std::exchange(m_viewPress, QPersistentModelIndex());
    const bool viewClick =
        viewPress.isValid() && event->button() == Qt::LeftButton && event->modifiers() == Qt::NoModifier;
    QTreeWidget::mouseReleaseEvent(event);
    const QPoint at = event->position().toPoint();
    QTreeWidgetItem* item = itemAt(at);
    const bool still = (at - m_pressAt).manhattanLength() < QApplication::startDragDistance();
    if (slowClick && item != nullptr && item == currentItem() && still) {
      // Renamed once the time for a double-click has passed.
      m_renameNode = m_panel.nodeOf(item);
      m_renameTimer.start(QApplication::doubleClickInterval());
    }
    // A plain click on a named view's row shows the view (mitcad#5677), as
    // its menu's Show View and the double-click do: released on the row it
    // pressed, not moved. Ctrl or Shift clicks and the arrow keys only
    // select; the Named Views folder's row and its fold control show none.
    if (viewClick && still && item != nullptr && item == itemFromIndex(viewPress) &&
        state() != QAbstractItemView::EditingState) {
      const BrowserNode node = m_panel.nodeOf(item);
      if (node.type == BrowserNode::Type::NamedView) {
        emit m_panel.namedViewClicked(node);
      }
    }
  }

  void mouseDoubleClickEvent(QMouseEvent* event) override {
    // A double-click keeps its own action: no slow second click, and its
    // second click's release shows no named view again (mitcad#5677: the
    // double-click shows it).
    cancelSlowClick();
    m_viewPress = QPersistentModelIndex();
    endSwipe(false);
    m_eyePress = BrowserNode();
    // A quick second click on a light bulb or a fold control (mitcad#3257:
    // it folds the row again, and runs no row's double-click) is a click of
    // its own.
    if (event->button() == Qt::LeftButton &&
        (clickFold(event->position().toPoint()) || clickPart(event->position().toPoint(), true))) {
      m_partPress = true;
      event->accept();
      return;
    }
    QTreeWidgetItem* item = itemAt(event->position().toPoint());
    if (item != nullptr && event->button() == Qt::LeftButton) {
      const BrowserNode node = m_panel.nodeOf(item);
      // The Annotations folder opens its window (mitcad#702).
      if ((!node.isFolder() || node.type == BrowserNode::Type::Measurements) &&
          node.type != BrowserNode::Type::Settings &&
          node.type != BrowserNode::Type::NamedViews) {
        emit m_panel.doubleClicked(node);
        return;
      }
    }
    QTreeWidget::mouseDoubleClickEvent(event);
  }

  void keyPressEvent(QKeyEvent* event) override {
    cancelSlowClick();
    if (event->matches(QKeySequence::Find) && state() != QAbstractItemView::EditingState) {
      emit m_panel.searchRequested(); // the timeline's search (mitcad#179)
      return;
    }
    QTreeWidgetItem* item = currentItem();
    if (item != nullptr && state() != QAbstractItemView::EditingState) {
      if (event->key() == Qt::Key_F2) {
        m_panel.startRename(m_panel.nodeOf(item));
        return;
      }
      // + opens and - folds the current row (mitcad#3257); a leaf row stays
      // as it is, and the keys start no search for a name.
      if (isFoldKey(event)) {
        foldRow(item, event->key() == Qt::Key_Plus);
        return;
      }
      if (camClipboardKey(event)) {
        emit m_panel.camClipboardRequested(m_panel.nodeOf(item), event->matches(QKeySequence::Paste));
        return;
      }
      if (isDeleteKey(event->key())) {
        // On a selection set's member row its link, not the item
        // (mitcad#2219).
        emit m_panel.deleteRequested(BrowserPanel::rowsToDelete(m_panel.selectedNodes(), m_panel.nodeOf(item)));
        return;
      }
      // Alt+Down on a feature row with sketch buttons (mitcad#3199): the
      // list of its sketches, under its buttons, for the keys to choose
      // from, whatever room the row has.
      if (event->key() == Qt::Key_Down &&
          (event->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers(Qt::AltModifier) &&
          m_delegate->sketchButtons() && item->data(kName, kSketchButtonsRole).toInt() > 0) {
        const BrowserDelegate::Parts parts = partsOf(item);
        const QRect anchor =
            parts.sketches.isEmpty() ? parts.name : parts.sketches.first().united(parts.sketches.last());
        m_panel.queueSketchList(item, globalRect(anchor), false);
        return;
      }
    }
    // Copy and Paste of the design's components and bodies (mitcad#6585),
    // before the list's own Copy of the row's text.
    if (state() != QAbstractItemView::EditingState && m_panel.m_clipboardKeys) {
      const bool paste = matchesByPosition(*event, QKeySequence::Paste);
      if ((paste || matchesByPosition(*event, QKeySequence::Copy)) &&
          m_panel.m_clipboardKeys(paste, event->isAutoRepeat())) {
        return;
      }
    }
    QTreeWidget::keyPressEvent(event);
  }

private:
  // A cell wide enough for any name (fullBoxEnd).
  static constexpr int kUnboundedWidth = 1 << 16;

  // The end of a row's box when the row is laid out in `cell`: after its
  // name, radio button, fx badge (mitcad#862) and Make marker
  // (mitcad#1049), or its part in the right column (mitcad#2223; `natural`:
  // see BrowserDelegate::parts), with the box's padding.
  int boxEnd(const QModelIndex& index, const QRect& cell, bool natural) const {
    QStyleOptionViewItem option;
    initViewItemOption(&option);
    option.rect = cell;
    if (shownSelected(index)) {
      option.state |= QStyle::State_Selected; // its name in semibold is wider
    }
    return m_delegate->parts(option, index, natural).end + kBoxPadding;
  }

  // A row's box (rowBox): the card's material, tinted with the accent colour
  // when the row is selected (less when the window is not active, as the
  // sidebar's band) and lightly when the pointer is on it. Under the
  // row's arrow, which the tree draws after it.
  void paintRowBox(QPainter* painter, const QStyleOptionViewItem& option, const QModelIndex& index) const {
    const QRect box = rowBox(index);
    if (box.isEmpty()) {
      return;
    }
    const QPalette& colors = palette();
    const qreal hairline = 1.0 / devicePixelRatioF();
    const QRectF outline = QRectF(box).adjusted(hairline / 2, hairline / 2, -hairline / 2, -hairline / 2);
    const qreal radius = GlassCard::kBoxRadius;
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);
    painter->setPen(QPen(cardBorderColor(colors), hairline));
    painter->setBrush(cardFillColor(colors));
    painter->drawRoundedRect(outline, radius, radius);
    QColor tint;
    const bool selected = shownSelected(index);
    // The active component's tint (mitcad#2618) on its box, under the
    // owner's mark and the pointer's tint; a selected row's box shows the
    // selection instead.
    paintActiveTint(painter, outline, radius, m_delegate->activeTintOf(index, selected));
    if (selected) {
      tint = accentColor(colors);
      tint.setAlphaF(option.state.testFlag(QStyle::State_Active) ? 0.30f : 0.16f);
    } else if (index.data(kOwnerMarkRole).toBool()) {
      // The owner's mark (mitcad#1704): the box outlined in the accent
      // colour; the pointer's tint over it.
      paintOwnerMark(painter, QRectF(box), radius, accentColor(colors));
      if (m_hover == index || isViewPointed(index)) {
        tint = colors.color(QPalette::Text);
        tint.setAlphaF(0.08f);
      }
    } else if (m_hover == index || isViewPointed(index)) {
      // Also the drawn joint under the 3D view's pointer (mitcad#4351).
      tint = colors.color(QPalette::Text);
      tint.setAlphaF(0.08f);
    }
    if (tint.isValid()) {
      painter->setPen(Qt::NoPen);
      painter->setBrush(tint);
      painter->drawRoundedRect(outline, radius, radius);
    }
    painter->restore();
  }

  // The bar of the row's component (mitcad#1876, kComponentColorRole): at
  // the left of the row's arrow place, over the selection's band and the
  // Rows background's box, in the same colour in either theme and layout,
  // as the timeline's band.
  void paintComponentBar(QPainter* painter, const QModelIndex& index) const {
    const QVariant barColour = index.data(kComponentColorRole);
    // None chosen in Component colors (mitcad#4122): no bars; the role keeps
    // the colour for the active component's tint and for the palette that
    // comes after it.
    if (!barColour.isValid() || !componentColorsShown()) {
      return;
    }
    // One painting for the Browser and the History list (mitcad#2427).
    browserRows::paintComponentBar(painter, visualRect(index), indentation(), barColour.value<QColor>());
  }

  // The rows a press on `item` drags (mitcad#2103): the selected rows of
  // its kind, in the tree's order, when it is selected; else it alone.
  QVector<BrowserNode> draggedWith(QTreeWidgetItem* item, const BrowserNode& pressed) {
    if (item == nullptr || !item->isSelected()) {
      return {pressed};
    }
    QVector<BrowserNode> rows;
    for (QTreeWidgetItemIterator it(this, QTreeWidgetItemIterator::Selected); *it != nullptr; ++it) {
      const BrowserNode selected = m_panel.nodeOf(*it);
      const bool root = selected.type == BrowserNode::Type::Component && selected.occurrence.isEmpty();
      if (selected.type == pressed.type && !root) {
        rows.append(selected);
      }
    }
    return rows.isEmpty() ? QVector<BrowserNode>{pressed} : rows;
  }

  // The rows a press on `item` drags onto a selection set's row
  // (mitcad#3261): the selected rows a set takes, of any kind, in the
  // tree's order, when it is selected; else it alone. Empty when the
  // pressed row is none a set takes, or a set's link (links are not moved).
  QVector<BrowserNode> setRowsDraggedWith(QTreeWidgetItem* item, const BrowserNode& pressed) {
    if (item == nullptr || pressed.isSetMember() || setMemberOf(pressed).isEmpty()) {
      return {};
    }
    if (!item->isSelected()) {
      return {pressed};
    }
    QVector<BrowserNode> rows;
    for (QTreeWidgetItemIterator it(this, QTreeWidgetItemIterator::Selected); *it != nullptr; ++it) {
      const BrowserNode selected = m_panel.nodeOf(*it);
      if (!selected.isSetMember() && !setMemberOf(selected).isEmpty()) {
        rows.append(selected);
      }
    }
    return rows.isEmpty() ? QVector<BrowserNode>{pressed} : rows;
  }

  // The row under the pointer while rows are dragged, where they would go
  // there and whether they may: painted (paintEvent), the cursor a closed
  // hand or a no-entry sign, logged when it changes ("Browser drop aim
  // onto Root/Frame: allowed", "...: refused"). Into a new parent
  // (mitcad#3194) the model decides (BrowserPanel::setParentCheck): the
  // parent's name in DropAllowed or DropRefused, and a refused one's
  // reasons in a note under its row, logged ("Browser drop note: ...").
  void aimDrop(const QPoint& at) {
    QTreeWidgetItem* onto = itemAt(at);
    BrowserDrop place = BrowserDrop::Onto;
    bool allowed = false;
    QString note;
    if (onto != nullptr) {
      const QRect row = visualItemRect(onto);
      const double where = row.height() > 0 ? (at.y() - row.top() + 0.5) / row.height() : 0.5;
      const BrowserNode target = m_panel.nodeOf(onto);
      if (target.type == BrowserNode::Type::SelectionSet) {
        // Onto a selection set's row (mitcad#3261): taken while the set
        // lacks one of their items; else refused, saying why.
        QVector<BrowserNode> inSet;
        for (int index = 0; index < onto->childCount(); ++index) {
          inSet.append(m_panel.nodeOf(onto->child(index)));
        }
        allowed = !setDropMembers(m_setSources, inSet).isEmpty();
        if (!allowed) {
          note = m_setSources.isEmpty()
                     ? BrowserPanel::tr("A selection set takes bodies, components, sketches, construction "
                                        "geometry, joints and features")
                     : BrowserPanel::tr("The set has these items already");
        }
      } else {
        allowed = BrowserPanel::dropFor(m_dragSources, target, where, &place);
        if (!allowed && place == BrowserDrop::Onto && !m_dragSources.isEmpty() &&
            !BrowserPanel::folderList(m_dragSources.first()).isEmpty()) {
          note = BrowserPanel::tr("A folder goes before or after another folder of the same list"); // mitcad#8211
        }
      }
      if (place == BrowserDrop::Into && allowed) {
        const browser_order::ParentVerdict verdict = parentVerdict(target.occurrence);
        allowed = verdict.eligible;
        note = allowed ? QString() : verdict.reasons.join(QLatin1Char('\n'));
      }
    }
    if (onto == itemFromIndex(m_dropIndex) && place == m_dropPlace && allowed == m_dropAllowed && note == m_dropNote) {
      return;
    }
    m_dropIndex = onto != nullptr ? QPersistentModelIndex(indexFromItem(onto, kName)) : QPersistentModelIndex();
    m_dropPlace = place;
    m_dropAllowed = allowed;
    m_dropNote = note;
    const QColor color = themeColor(allowed ? ColorRole::DropAllowed : ColorRole::DropRefused, palette());
    // The name in the drop's colour: a new parent's (mitcad#3194) and a
    // selection set's (mitcad#3261), so a set that takes the rows stands out.
    const bool named = place == BrowserDrop::Into ||
                       (onto != nullptr && m_panel.nodeOf(onto).type == BrowserNode::Type::SelectionSet);
    m_delegate->setDropName(named ? QModelIndex(m_dropIndex) : QModelIndex(), color);
    viewport()->setCursor(onto == nullptr || allowed ? Qt::ClosedHandCursor : Qt::ForbiddenCursor);
    viewport()->update();
    if (onto != nullptr) {
      qDebug().noquote() << QStringLiteral("Browser drop aim %1 %2: %3")
                                .arg(dropWords(place), m_panel.nodeOf(onto).path,
                                     allowed ? QStringLiteral("allowed") : QStringLiteral("refused"));
      if (named) {
        qDebug().noquote() << QStringLiteral("Browser drop name %1: %2 %3")
                                  .arg(m_panel.nodeOf(onto).path,
                                       allowed ? QStringLiteral("DropAllowed") : QStringLiteral("DropRefused"),
                                       color.name());
      }
      if (!note.isEmpty()) {
        qDebug().noquote() << QStringLiteral("Browser drop note: %1")
                                  .arg(note.split(QLatin1Char('\n')).join(QStringLiteral(" | ")));
      }
    }
  }

  // The model's verdict on the parent at `parent` (an occurrence path, ""
  // the root) for the rows dragged now (mitcad#3194): asked once per drag.
  browser_order::ParentVerdict parentVerdict(const QString& parent) {
    // Body, sketch and construction rows (mitcad#3413): Move to
    // Component's destinations for them.
    if (!m_parentVerdicts.has_value() && !m_dragSources.isEmpty() &&
        BrowserPanel::movesToComponent(m_dragSources.first())) {
      m_parentVerdicts =
          m_panel.m_moveCheck ? m_panel.m_moveCheck(m_dragSources) : browser_order::ParentVerdicts();
    }
    if (!m_parentVerdicts.has_value()) {
      QStringList occurrences;
      for (const BrowserNode& source : std::as_const(m_dragSources)) {
        occurrences << source.occurrence;
      }
      m_parentVerdicts = m_panel.m_parentCheck ? m_panel.m_parentCheck(occurrences) : browser_order::ParentVerdicts();
    }
    return m_parentVerdicts->of(parent);
  }

  void clearDrop() {
    m_dropIndex = QPersistentModelIndex();
    m_dropAllowed = false;
    m_dropPlace = BrowserDrop::Onto;
    m_dropNote.clear();
    m_delegate->setDropName(QModelIndex(), QColor());
    viewport()->update();
  }

  static QString dropWords(BrowserDrop place) {
    switch (place) {
    case BrowserDrop::Before:
      return QStringLiteral("before");
    case BrowserDrop::After:
      return QStringLiteral("after");
    case BrowserDrop::Into:
      return QStringLiteral("into");
    case BrowserDrop::Onto:
      break;
    }
    return QStringLiteral("onto");
  }

  // The + and - keys of the main keyboard or the keypad (mitcad#3257), also
  // where + needs Shift; with no other modifier, so that Ctrl+- and the
  // like stay the window's.
  static bool isFoldKey(const QKeyEvent* event) {
    const Qt::KeyboardModifiers others = event->modifiers() & ~(Qt::ShiftModifier | Qt::KeypadModifier);
    return (event->key() == Qt::Key_Plus || event->key() == Qt::Key_Minus) && others == Qt::NoModifier;
  }

  // Opens or folds the row whose fold control is at a point (mitcad#3257),
  // with any modifier; false when there is none.
  bool clickFold(const QPoint& at) {
    QTreeWidgetItem* const item = itemAt(at);
    if (item == nullptr || !foldRect(indexFromItem(item, kName)).contains(at)) {
      return false;
    }
    qDebug().noquote() << QStringLiteral("Browser fold click %1").arg(m_panel.nodeOf(item).path);
    foldRow(item, !item->isExpanded());
    return true;
  }

  // A row's fold control (foldRect) while the pointer is on it: a flat
  // button's hover (docs/ui-conventions.md, States), a tint of the text
  // colour at about 8 % with the control radius, around the arrow and as
  // wide as the click area. Over the selection's band and the Rows
  // background's box, under the component's bar.
  void paintFold(QPainter* painter, const QModelIndex& index) const {
    if (!m_foldHover.isValid() || !(m_foldHover == index)) {
      return;
    }
    const QRect fold = foldRect(index);
    if (fold.isEmpty()) {
      return;
    }
    QColor tint = palette().color(QPalette::Text);
    tint.setAlphaF(0.08f);
    const qreal radius = std::min<qreal>(kControlRadius, fold.height() / 2.0 - 1.0);
    painter->save();
    painter->setRenderHint(QPainter::Antialiasing);
    painter->setPen(Qt::NoPen);
    painter->setBrush(tint);
    painter->drawRoundedRect(QRectF(fold).adjusted(0.5, 1.0, -0.5, -1.0), radius, radius);
    painter->restore();
  }

  // Clicks the light bulb or the radio button at a point; false when there
  // is none.
  bool clickPart(const QPoint& at, bool doubleClick) {
    QTreeWidgetItem* item = itemAt(at);
    if (item == nullptr) {
      return false;
    }
    const BrowserNode node = m_panel.nodeOf(item);
    const BrowserDelegate::Parts parts = partsOf(item);
    // The Assembly Pose marker left of the eye (mitcad#3494) turns it off
    // or on; a double click's second press does nothing more.
    if (node.hasEye && !parts.isolated.isEmpty() && parts.isolated.contains(at) &&
        assemblyPoseMarker(indexFromItem(item, kName))) {
      if (!doubleClick) {
        qDebug().noquote() << QStringLiteral("Browser assembly pose click %1").arg(node.path);
        emit m_panel.assemblyPoseClicked(node);
      }
      return true;
    }
    if (node.hasEye && parts.eye.contains(at)) {
      qDebug().noquote() << QStringLiteral("Eye click %1 (%2)")
                                .arg(node.path.isEmpty() ? node.name : node.path,
                                     doubleClick ? QStringLiteral("double-click") : QStringLiteral("press"));
      // The row's group (mitcad#6255) before the click's change: it may
      // rebuild the rows.
      m_eyeGroup = groupOf(item);
      emit m_panel.eyeClicked(node);
      // Moved past the drag distance, the press becomes an eye swipe
      // (mitcad#5167, mouseMoveEvent), from this row as it was.
      m_eyePress = node;
      m_eyePressAt = at;
      return true;
    }
    if (node.type == BrowserNode::Type::Component && parts.radio.contains(at)) {
      emit m_panel.activateClicked(node);
      return true;
    }
    // The Root row's preset icon (mitcad#3547) opens Design Policy for the
    // root; a double click's second press opens nothing more.
    if (item->parent() == nullptr && node.type == BrowserNode::Type::Component && node.uid == QLatin1String("C0") &&
        node.occurrence.isEmpty() && !parts.icon.isEmpty() && parts.icon.contains(at)) {
      if (!doubleClick) {
        qDebug().noquote() << QStringLiteral("Browser Root preset icon click");
        emit m_panel.rootPresetClicked();
      }
      return true;
    }
    // A bent board's Flat or Bent switches it to the other shape; a double
    // click's second press does nothing more.
    if (!parts.board.isEmpty() && parts.board.contains(at)) {
      if (!doubleClick) {
        qDebug().noquote() << QStringLiteral("Browser board click %1").arg(node.path);
        emit m_panel.boardShapeClicked(node);
      }
      return true;
    }
    // Pin on release so the new popup does not receive the tail of the
    // badge click, which is outside the popup.
    if (!parts.fx.isEmpty() && parts.fx.contains(at)) {
      m_pressedBinding = indexFromItem(item, kName);
      return true;
    }
    // A configurable component's gear opens its options' card (mitcad#2778);
    // a double click's second press opens nothing more.
    if (!parts.gear.isEmpty() && parts.gear.contains(at)) {
      if (!doubleClick) {
        emit m_panel.optionsClicked(node);
      }
      return true;
    }
    // A feature row's sketch button (mitcad#3199) opens its sketch with the
    // click Preferences asks for (a double-click by default: its first
    // press opens nothing); the list's button shows the list at a click.
    // Neither selects a row.
    if (const int button = m_delegate->sketchButtons() ? parts.sketchAt(at) : -1; button >= 0) {
      if (parts.sketchList) {
        if (!doubleClick) {
          m_panel.queueSketchList(item, globalRect(parts.sketches.first()), false);
        }
      } else if (doubleClick == (m_panel.sketchButtonClick() == SketchButtonClick::Double)) {
        m_panel.openSketchButton(item, button);
      }
      return true;
    }
    // The Show eye after a sketch button (mitcad#7398): each press shows or
    // hides the sketch, as one on the eye of the sketch's own row; whatever
    // click opens a sketch. No eye swipe starts from it: the rows a swipe
    // passes are not the sketch's.
    if (const int eye = parts.sketchEyeAt(at); eye >= 0) {
      m_panel.clickSketchEye(item, eye, doubleClick);
      return true;
    }
    return false;
  }

  // The eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700): the press on
  // an eye (m_eyePress) moved past the drag distance. The rows whose eyes
  // the pointer passes, up or down, those of the first row's type under its
  // parent row (m_eyeGroup, mitcad#6255), go to the controller each once
  // (eyeSwipePassed), which sets them to the first row's new state; the
  // release ends it, Esc (anywhere) cancels it. At the rows' top or bottom
  // edge the rows scroll.
  void startSwipe() {
    m_swiping = true;
    const QString key = m_panel.keyOf(m_eyePress);
    m_swipePassed.start(key);
    m_swipeY = m_eyePressAt.y();
    m_swipeAt = m_eyePressAt;
    m_swipeHeading = 0;
    emit m_panel.eyeSwipeStarted(m_eyePress, key);
    QCoreApplication::instance()->installEventFilter(m_swipeKeys);
    m_swipeScroll.start();
  }

  // A row's type and its parent row, by its key: the rows may be rebuilt
  // during a swipe.
  eye_swipe::Group groupOf(const QTreeWidgetItem* item) const {
    return {static_cast<int>(m_panel.nodeOf(item).type), m_panel.keyOf(m_panel.nodeOf(item->parent()))};
  }

  // The rows from the last place to `at`, those with an eye passed; those
  // of another group than the first row's are logged only.
  void swipeTo(const QPoint& at) {
    if (at.y() != m_swipeAt.y()) {
      m_swipeHeading = at.y() < m_swipeAt.y() ? -1 : 1;
    }
    m_swipeAt = at;
    const int bottom = std::max(0, viewport()->height() - 1);
    const int to = std::clamp(at.y(), 0, bottom);
    const int from = std::clamp(m_swipeY, 0, bottom);
    m_swipeY = to;
    // Every few pixels between them: a fast move passes every row.
    QStringList keys;
    QHash<QString, QString> others; // the rows of other groups: their paths by key
    const int steps = std::abs(to - from) / 4 + 1;
    for (int i = 0; i <= steps; ++i) {
      const int y = i == steps ? to : from + (to - from) * i / steps;
      const QModelIndex index = indexAt(QPoint(columnViewportPosition(kName) + 1, y));
      QTreeWidgetItem* const item = index.isValid() ? itemFromIndex(index.siblingAtColumn(kName)) : nullptr;
      if (item == nullptr) {
        continue;
      }
      const BrowserNode node = m_panel.nodeOf(item);
      if (node.hasEye) {
        const QString key = m_panel.keyOf(node);
        if (keys.isEmpty() || keys.last() != key) {
          keys << key;
          if (!eye_swipe::sameGroup(m_eyeGroup, groupOf(item))) {
            others.insert(key, node.path.isEmpty() ? node.name : node.path);
          }
        }
      }
    }
    // Each passed once; the controller reads the row as it is when it
    // comes to it (an earlier row's change may hide it with its parent).
    for (const QString& key : m_swipePassed.take(keys)) {
      if (const auto other = others.constFind(key); other != others.cend()) {
        qDebug().noquote() << eye_swipe::otherGroupLine(other.value());
        continue;
      }
      emit m_panel.eyeSwipePassed(key);
    }
  }

  // The rows scrolled while the pointer is at their top or bottom edge,
  // one step at a time, and the rows coming under it passed.
  void scrollSwipe() {
    if (!m_swiping) {
      m_swipeScroll.stop();
      return;
    }
    const int band = std::max(12, fontMetrics().height());
    const int direction = eye_swipe::scrollDirection(m_swipeAt.y(), viewport()->height(), band);
    // Inside the rows' edge band only the way the pointer last moved (a
    // swipe from a row at the top that goes down does not scroll up);
    // beyond the edge always.
    const bool beyond = m_swipeAt.y() < 0 || m_swipeAt.y() >= viewport()->height();
    if (direction == 0 || (!beyond && direction != m_swipeHeading)) {
      return;
    }
    QScrollBar* const bar = verticalScrollBar();
    const int before = bar->value();
    bar->setValue(before + direction * std::max(1, bar->singleStep()));
    if (bar->value() != before) {
      swipeTo(m_swipeAt);
    }
  }

  // The swipe ended by the release, or cancelled by Esc (the press stays
  // consumed until its release).
  void endSwipe(bool cancelled) {
    if (!m_swiping) {
      return;
    }
    m_swiping = false;
    m_eyePress = BrowserNode();
    m_swipeScroll.stop();
    QCoreApplication::instance()->removeEventFilter(m_swipeKeys);
    emit m_panel.eyeSwipeEnded(cancelled);
  }
  void cancelSwipe() { endSwipe(true); }

  // A rectangle of the viewport in global coordinates.
  QRect globalRect(const QRect& rect) const { return QRect(viewport()->mapToGlobal(rect.topLeft()), rect.size()); }

  BrowserPanel& m_panel;
  BrowserDelegate* m_delegate;
  SidebarDelegate* m_sidebar = nullptr; // the Floating layout's
  // The Rows background (mitcad#419): on, the row under the pointer, and
  // whether the viewport tracked the mouse before.
  bool m_rows = false;
  QPersistentModelIndex m_hover;
  // The row the 3D view's pointer is on (mitcad#4351, setViewPointedRow).
  QPersistentModelIndex m_viewPointed;
  // The row whose fold control the pointer is on (mitcad#3257).
  QPersistentModelIndex m_foldHover;
  bool m_tracking = false;
  QPersistentModelIndex m_sketchHover; // the row of the sketch button under the pointer (mitcad#3199)
  // A press (or double-click) consumed by a light bulb or radio button: its
  // moves and release are consumed too (mitcad#344).
  bool m_partPress = false;
  QPersistentModelIndex m_pressedBinding;
  // The eye swipe (mitcad#5167): the row whose eye was pressed, as it was,
  // its group (mitcad#6255) and where; the swipe, the rows it passed, the
  // last row place taken and the pointer's place, its scrolling at the
  // edges and its Esc.
  BrowserNode m_eyePress;
  eye_swipe::Group m_eyeGroup;
  QPoint m_eyePressAt;
  bool m_swiping = false;
  eye_swipe::Passed m_swipePassed;
  int m_swipeY = 0;
  QPoint m_swipeAt;
  int m_swipeHeading = 0; // the way the pointer last moved: -1 up, 1 down
  QTimer m_swipeScroll;
  QObject* m_swipeKeys = nullptr;
  // A slow second click (mitcad#177): the press that may be one, where it
  // was, and the row it renames when the timer fires.
  bool m_renamePress = false;
  QPoint m_pressAt;
  QTimer m_renameTimer;
  BrowserNode m_renameNode;
  // A named view's row pressed with a plain left click (mitcad#5677): its
  // release on the same row shows the view.
  QPersistentModelIndex m_viewPress;
  // A CAM operation's row pressed (mitcad#1013): dragged past the drag
  // distance it moves onto the row it is let go on.
  BrowserNode m_camPress;
  bool m_camDragging = false;
  // Body or component rows pressed (mitcad#2103): the rows they drag, and
  // where they would go now (aimDrop).
  QVector<BrowserNode> m_dragSources;
  // The rows a selection set's row takes from this drag (mitcad#3261,
  // setRowsDraggedWith); empty when the pressed row is none a set takes.
  QVector<BrowserNode> m_setSources;
  QPersistentModelIndex m_dropIndex; // the row, gone with it
  BrowserDrop m_dropPlace = BrowserDrop::Onto;
  bool m_dropAllowed = false;
  // Into a new parent (mitcad#3194): why it is refused (empty: allowed, or
  // no parent change), and the model's verdicts for this drag.
  QString m_dropNote;
  std::optional<browser_order::ParentVerdicts> m_parentVerdicts;
};

BrowserPanel::BrowserPanel(QWidget* parent) : QWidget(parent), m_tree(new BrowserTree(*this)) {
  m_tree->setObjectName(QStringLiteral("modelBrowserTree"));
  auto* layout = new QVBoxLayout(this);
  layout->setContentsMargins(0, 0, 0, 0);
  layout->addWidget(m_tree);
  m_tree->setColumnCount(1);
  m_tree->setHeaderHidden(true);
  m_tree->setSelectionMode(QAbstractItemView::ExtendedSelection);
  m_tree->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_tree->setContextMenuPolicy(Qt::CustomContextMenu);
  m_tree->setUniformRowHeights(true);
  m_tree->setIconSize(uiIconSize(18, 18));
  panel::setCompactIndentation(m_tree, panel::Indent::Tree);
  m_tree->setExpandsOnDoubleClick(false);
  // Only a click gives the tree the keyboard, so that the view keeps the
  // single-letter shortcuts.
  m_tree->setFocusPolicy(Qt::ClickFocus);
  setMinimumWidth(160);
  if (chromeStyle() == ChromeStyle::Floating) {
    // Inside a card: the card's material shows through, rows as a sidebar's
    // (SidebarDelegate).
    m_tree->setFrameShape(QFrame::NoFrame);
    m_tree->setAttribute(Qt::WA_MacShowFocusRect, false);
    QPalette palette = m_tree->palette();
    for (const QPalette::ColorRole role : {QPalette::Base, QPalette::AlternateBase, QPalette::Highlight}) {
      palette.setColor(role, Qt::transparent);
    }
    m_tree->setPalette(palette);
    m_tree->viewport()->setAutoFillBackground(false);
  } else {
    // On the Docked panel's surface, rows as PanelDelegate paints them
    // (mitcad#251).
    stylePanelTree(m_tree);
  }

  connect(m_tree, &QTreeWidget::itemSelectionChanged, this, &BrowserPanel::selectionChanged);
  connect(m_tree, &QTreeWidget::itemChanged, this, &BrowserPanel::itemEdited);
  connect(m_tree, &QTreeWidget::customContextMenuRequested, this, [this](const QPoint& at) {
    QTreeWidgetItem* item = m_tree->itemAt(at);
    if (item == nullptr) {
      return;
    }
    // A sketch button (mitcad#3199): its sketch row's own menu; the list's
    // button the list, whose choice shows its sketch's menu. No row is
    // selected for either. A button's Show eye (mitcad#7398): the same menu.
    if (const int button = m_tree->sketchMenuAt(at); button >= 0) {
      const BrowserDelegate::Parts parts = m_tree->partsOf(item);
      const QRect place = parts.sketches.at(button);
      if (parts.sketchList) {
        queueSketchList(item, QRect(m_tree->viewport()->mapToGlobal(place.topLeft()), place.size()), true);
      } else {
        sketchButtonMenu(item, button, m_tree->viewport()->mapToGlobal(at));
      }
      return;
    }
    // A right click on a row that is not selected selects it; a selection
    // set's row keeps the selection (mitcad#2192, mousePressEvent), and so do
    // the Notebook's.
    if (!item->isSelected() && !keepsSelection(nodeOf(item).type)) {
      m_tree->clearSelection();
      item->setSelected(true);
    }
    emit contextMenuRequested(nodeOf(item), m_tree->viewport()->mapToGlobal(at));
  });
  const auto remember = [this](QTreeWidgetItem* item, bool expanded) {
    if (!m_building) {
      // By the fold control, the arrow keys, + and -, the context menu or
      // a reveal (mitcad#3257): one line per change of one row.
      const BrowserNode node = nodeOf(item);
      qDebug().noquote() << QStringLiteral("Browser row %1: %2")
                                .arg(expanded ? QStringLiteral("expanded") : QStringLiteral("collapsed"),
                                     node.path.isEmpty() ? node.name : node.path);
      noteFold(keyOf(nodeOf(item)), expanded, true);
      updateDatumUnderPointer();
      emit contentHeightChanged();
      QTimer::singleShot(0, this, &BrowserPanel::logLayout);
    }
  };
  // The places are logged again when the rows scroll (they scroll to a
  // selected row, with the wheel, with the keys), and when the panel moves in
  // the window (a banner or another panel makes room above or beside it).
  connect(m_tree->verticalScrollBar(), &QScrollBar::valueChanged, this,
          [this] { TestSync::singleShot(0, this, [this] { logLayout(); }); });
  new PlaceWatcher(this, [this] { logLayout(); });
  connect(m_tree, &QTreeWidget::itemExpanded, this,
          [remember](QTreeWidgetItem* item) { remember(item, true); });
  connect(m_tree, &QTreeWidget::itemCollapsed, this,
          [remember](QTreeWidgetItem* item) { remember(item, false); });

  // With the Rows background (mitcad#419), where the rows' boxes are
  // follows every change of the rows in sight.
  const auto rowsMoved = [this] { queueRowsRegion(); };
  for (QScrollBar* bar : {m_tree->verticalScrollBar(), m_tree->horizontalScrollBar()}) {
    connect(bar, &QScrollBar::valueChanged, this, rowsMoved);
    connect(bar, &QScrollBar::valueChanged, this, &BrowserPanel::updateDatumUnderPointer);
    connect(bar, &QScrollBar::rangeChanged, this, rowsMoved);
    bar->installEventFilter(this); // shown and hidden
  }
  connect(m_tree, &QTreeWidget::itemExpanded, this, rowsMoved);
  connect(m_tree, &QTreeWidget::itemCollapsed, this, rowsMoved);
  connect(m_tree, &QTreeWidget::itemSelectionChanged, this, rowsMoved);
  QAbstractItemModel* model = m_tree->model();
  connect(model, &QAbstractItemModel::rowsInserted, this, rowsMoved);
  connect(model, &QAbstractItemModel::rowsRemoved, this, rowsMoved);
  connect(model, &QAbstractItemModel::modelReset, this, rowsMoved);
  connect(model, &QAbstractItemModel::layoutChanged, this, rowsMoved);
  connect(model, &QAbstractItemModel::dataChanged, this, rowsMoved);
  // Its size, a rename editor opened and closed, and the pointer's row
  // (followed without a button: the joint rows' preview, mitcad#523).
  m_tree->viewport()->installEventFilter(this);
  m_tree->viewport()->setMouseTracking(true);
  // The pointer resting on an fx badge shows its card (mitcad#862).
  m_bindingsTimer = new QTimer(this);
  m_bindingsTimer->setSingleShot(true);
  m_bindingsTimer->setInterval(450);
  connect(m_bindingsTimer, &QTimer::timeout, this, &BrowserPanel::bindingsRested);
  TestSync::watch(m_bindingsTimer); // UI tests wait for the card
}

void BrowserPanel::hoverBindings(QTreeWidgetItem* item, const QPoint& at) {
  QString key;
  if (item != nullptr) {
    const BrowserDelegate::Parts parts = m_tree->partsOf(item);
    if (!parts.fx.isEmpty() && parts.fx.contains(at)) {
      key = keyOf(nodeOf(item));
    }
  }
  if (key == m_bindingsHover) {
    return;
  }
  m_bindingsHover = key;
  if (key.isEmpty()) {
    m_bindingsTimer->stop();
  } else {
    m_bindingsTimer->start();
  }
}

void BrowserPanel::bindingsRested() {
  const QPoint at = m_tree->viewport()->mapFromGlobal(QCursor::pos());
  QTreeWidgetItem* item = m_tree->itemAt(at);
  if (item == nullptr || m_bindingsHover.isEmpty() || keyOf(nodeOf(item)) != m_bindingsHover) {
    return;
  }
  const BrowserDelegate::Parts parts = m_tree->partsOf(item);
  if (parts.fx.isEmpty() || !parts.fx.contains(at)) {
    return;
  }
  emit bindingsRequested(nodeOf(item), QRect(m_tree->viewport()->mapToGlobal(parts.fx.topLeft()), parts.fx.size()),
                         false);
}

void BrowserPanel::setRowsBackground(bool rows) {
  if (rows == m_rows) {
    return;
  }
  m_rows = rows;
  m_tree->setRows(rows);
  if (m_topBar != nullptr) {
    // No card behind it: a box of the window's colour.
    m_topBar->setAutoFillBackground(rows);
  }
  queueRowsRegion();
  // The place beside the rows is logged, or logged out of sight.
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void BrowserPanel::setControlPlaces(BrowserControlPlace activate, BrowserControlPlace eye) {
  if (activate == m_activatePlace && eye == m_eyePlace) {
    return;
  }
  m_activatePlace = activate;
  m_eyePlace = eye;
  m_tree->setPlaces(activate == BrowserControlPlace::Right, eye == BrowserControlPlace::Right);
  // The Rows background's boxes and the card's width follow, and the
  // places are logged again.
  queueRowsRegion();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void BrowserPanel::setRowSpacing(BrowserRowSpacing spacing) {
  if (spacing == m_rowSpacing) {
    return;
  }
  m_rowSpacing = spacing;
  m_tree->setSpacing(spacing);
  // The card's height, the Rows background's boxes and the logged places
  // follow the rows' new height.
  emit contentHeightChanged();
  queueRowsRegion();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void BrowserPanel::markLinkedControl(QTreeWidgetItem* item, const QString& component) {
  // A linked component's row (mitcad#3617): the control in its Activate
  // radio button's place, from what the controller says of its component.
  if (item == nullptr || !m_linkedRows) {
    return;
  }
  const LinkedRowControl linked = m_linkedRows(component);
  if (linked.control == LinkedControl::None) {
    return;
  }
  item->setData(kName, kLinkedControlRole, static_cast<int>(linked.control));
  item->setData(kName, kLinkedTipRole, linked.tooltip);
  item->setData(kName, Qt::AccessibleDescriptionRole, linked.tooltip);
  // A log line for the UI tests, when a row's control changes.
  const QString path = m_nodes.value(item).path;
  const QString state =
      linked.control == LinkedControl::EditInPlace ? QStringLiteral("Edit in Place") : QStringLiteral("unavailable");
  if (m_loggedLinkedControls.value(path) != state) {
    m_loggedLinkedControls.insert(path, state);
    qDebug().noquote() << QStringLiteral("Browser linked control %1: %2").arg(path, state);
  }
}

void BrowserPanel::setHighlightActive(bool on) {
  if (on == m_highlightActive) {
    return;
  }
  m_highlightActive = on;
  m_tree->setActiveTint(on);
  qDebug().noquote() << QStringLiteral("Browser active highlight %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
}

void BrowserPanel::setShowDesignPolicy(bool on) {
  if (on == m_showDesignPolicy) {
    return;
  }
  m_showDesignPolicy = on;
  m_tree->setShowPolicy(on);
  qDebug().noquote() << QStringLiteral("Browser design policy %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  // The Rows background's boxes and the card's width follow, and the
  // places are logged again.
  queueRowsRegion();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

QString BrowserPanel::policyBadge(const QString& path) const {
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (nodeOf(*it).path == path) {
      return m_showDesignPolicy ? browserPolicyText((*it)->data(kName, kPolicyRole).toString()) : QString();
    }
  }
  return QString();
}

QString BrowserPanel::policyTip(const QString& path) const {
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (nodeOf(*it).path == path) {
      return (*it)->data(kName, kPolicyTipRole).toString();
    }
  }
  return QString();
}

void BrowserPanel::setSketchButtons(bool on, SketchButtonClick click) {
  if (on == m_sketchButtons && click == m_sketchButtonClick) {
    return;
  }
  m_sketchButtons = on;
  m_sketchButtonClick = click;
  m_tree->setSketchButtons(on);
  // (The words of the settings' values, without BrowserPreferences.cpp,
  // which the panel's unit tests do not link.)
  qDebug().noquote() << QStringLiteral("Browser sketch buttons %1, open with %2")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"),
                                 click == SketchButtonClick::Single ? QStringLiteral("a single click")
                                                                    : QStringLiteral("a double-click"));
  // The Rows background's boxes and the card's width follow, and the
  // places are logged again.
  queueRowsRegion();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void BrowserPanel::setSketchEyes(bool on) {
  if (on == m_sketchEyes) {
    return;
  }
  m_sketchEyes = on;
  m_tree->setSketchEyes(on);
  qDebug().noquote() << QStringLiteral("Browser sketch eyes %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  // As for the buttons: the boxes, the card's width and the logged places.
  queueRowsRegion();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

void BrowserPanel::clickSketchEye(QTreeWidgetItem* feature, int button, bool doubleClick) {
  const BrowserNode sketch = sketchButtonNode(feature, button);
  if (!sketch.isValid()) {
    return;
  }
  // As a press on the eye of the sketch's own row (mitcad#7398).
  qDebug().noquote() << QStringLiteral("Browser sketch eye click %1 (%2)")
                            .arg(sketch.path, doubleClick ? QStringLiteral("double-click") : QStringLiteral("press"));
  emit eyeClicked(sketch);
}

BrowserNode BrowserPanel::sketchButtonNode(QTreeWidgetItem* feature, int button) const {
  if (feature == nullptr || button < 0 || button >= feature->data(kName, kSketchButtonsRole).toInt() ||
      button >= feature->childCount()) {
    return BrowserNode();
  }
  const BrowserNode node = nodeOf(feature->child(button));
  return node.type == BrowserNode::Type::Sketch ? node : BrowserNode();
}

void BrowserPanel::openSketchButton(QTreeWidgetItem* feature, int button) {
  const BrowserNode sketch = sketchButtonNode(feature, button);
  if (!sketch.isValid()) {
    return;
  }
  // As a double-click on the sketch's row: Edit Sketch.
  qDebug().noquote() << QStringLiteral("Browser sketch button open %1").arg(sketch.path);
  emit doubleClicked(sketch);
}

void BrowserPanel::sketchButtonMenu(QTreeWidgetItem* feature, int button, const QPoint& globalPosition) {
  const BrowserNode sketch = sketchButtonNode(feature, button);
  if (!sketch.isValid()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Browser sketch button menu %1").arg(sketch.path);
  emit contextMenuRequested(sketch, globalPosition);
}

namespace {

// The list of a feature row's sketches (mitcad#3199): the sketch buttons'
// list where the row has no room for a button each, and what Alt+Down on
// the row shows. An entry chosen (a click, Return) opens its sketch, or
// with `menus` shows its sketch row's context menu; a right click on an
// entry, the Menu key or Shift+F10 shows that menu either way. What was
// chosen is read once the list has closed.
class SketchList : public QMenu {
public:
  explicit SketchList(QWidget* parent) : QMenu(parent) { setObjectName(QStringLiteral("browserSketchList")); }

  void addSketch(const QIcon& icon, const QString& name) {
    QAction* action = addAction(icon, name);
    const int entry = static_cast<int>(actions().size()) - 1;
    QObject::connect(action, &QAction::triggered, this, [this, entry] { choose(entry, false, QPoint()); });
  }

  int chosen() const { return m_chosen; }
  bool menuChosen() const { return m_menu; }
  QPoint menuAt() const { return m_at; }

protected:
  void keyPressEvent(QKeyEvent* event) override {
    const bool menuKey =
        event->key() == Qt::Key_Menu || (event->key() == Qt::Key_F10 && event->modifiers() == Qt::ShiftModifier);
    if (menuKey && activeAction() != nullptr) {
      choose(static_cast<int>(actions().indexOf(activeAction())), true,
             mapToGlobal(actionGeometry(activeAction()).center()));
      return;
    }
    QMenu::keyPressEvent(event);
  }

  void contextMenuEvent(QContextMenuEvent* event) override {
    QAction* action = event->reason() == QContextMenuEvent::Keyboard ? activeAction() : actionAt(event->pos());
    if (action != nullptr) {
      choose(static_cast<int>(actions().indexOf(action)), true,
             event->reason() == QContextMenuEvent::Keyboard ? mapToGlobal(actionGeometry(action).center())
                                                            : event->globalPos());
    }
    event->accept();
  }

  // A right button's release on an entry shows its menu, not opens it.
  void mouseReleaseEvent(QMouseEvent* event) override {
    if (event->button() == Qt::RightButton) {
      if (QAction* action = actionAt(event->position().toPoint()); action != nullptr) {
        choose(static_cast<int>(actions().indexOf(action)), true, event->globalPosition().toPoint());
      }
      event->accept();
      return;
    }
    QMenu::mouseReleaseEvent(event);
  }

private:
  void choose(int entry, bool menu, const QPoint& at) {
    if (m_chosen >= 0 || entry < 0) {
      return;
    }
    m_chosen = entry;
    m_menu = menu;
    m_at = at;
    hide();
  }

  int m_chosen = -1;
  bool m_menu = false;
  QPoint m_at;
};

} // namespace

void BrowserPanel::queueSketchList(QTreeWidgetItem* feature, const QRect& anchor, bool menus) {
  if (feature == nullptr) {
    return;
  }
  // Once the press or the key that asks for it is done with.
  const QString key = keyOf(nodeOf(feature));
  TestSync::singleShot(0, this, [this, key, anchor, menus] { showSketchList(key, anchor, menus); });
}

void BrowserPanel::showSketchList(const QString& featureKey, const QRect& anchor, bool menus) {
  // The feature's row now (the rows may be rebuilt before the list shows
  // and while it is open).
  const auto rowNow = [this, &featureKey]() -> QTreeWidgetItem* {
    for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
      if (it.value().type == BrowserNode::Type::Feature && keyOf(it.value()) == featureKey) {
        return it.key();
      }
    }
    return nullptr;
  };
  QTreeWidgetItem* feature = rowNow();
  const int count = feature != nullptr ? feature->data(kName, kSketchButtonsRole).toInt() : 0;
  if (count <= 0 || !m_sketchButtons) {
    return; // rebuilt without it meanwhile
  }
  SketchList list(this);
  QStringList names;
  for (int i = 0; i < count && i < feature->childCount(); ++i) {
    QTreeWidgetItem* sketch = feature->child(i);
    list.addSketch(sketch->icon(kName), sketch->text(kName));
    names << sketch->text(kName);
  }
  qDebug().noquote() << QStringLiteral("Browser sketch list %1%2: %3")
                            .arg(nodeOf(feature).path, menus ? QStringLiteral(" (menus)") : QString(),
                                 names.join(QStringLiteral(" | ")));
  execMenu(&list, anchor.bottomLeft());
  const int chosen = list.chosen();
  feature = chosen >= 0 ? rowNow() : nullptr;
  if (feature == nullptr) {
    return;
  }
  if (menus || list.menuChosen()) {
    sketchButtonMenu(feature, chosen, list.menuChosen() ? list.menuAt() : anchor.bottomLeft());
  } else {
    openSketchButton(feature, chosen);
  }
}

QColor BrowserPanel::activeTint(const QString& path) const {
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (nodeOf(*it).path == path) {
      return m_tree->activeTintOf(*it);
    }
  }
  return QColor();
}

void BrowserPanel::setMenuRow(const BrowserNode& node) {
  QTreeWidgetItem* row = nullptr;
  if (node.isValid()) {
    const QString key = keyOf(node);
    for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
      if (keyOf(it.value()) == key) {
        row = it.key();
        break;
      }
    }
  }
  m_tree->setMenuRow(row);
  const QString logged = row != nullptr ? nodeOf(row).path : QString();
  if (logged != m_loggedMenuRow) {
    m_loggedMenuRow = logged;
    qDebug().noquote() << QStringLiteral("Browser menu row: %1")
                              .arg(logged.isEmpty() ? QStringLiteral("none") : logged);
  }
}

void BrowserPanel::pointFromView(const QString& uid, const QString& occurrence) {
  m_viewPointedJoint = uid;
  m_viewPointedOccurrence = occurrence;
  QTreeWidgetItem* row = nullptr;
  if (!uid.isEmpty()) {
    for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
      const BrowserNode& node = it.value();
      if (node.type == BrowserNode::Type::Joint && node.uid == uid && node.occurrence == occurrence &&
          !node.isSetMember()) {
        row = it.key();
        break;
      }
    }
  }
  m_tree->setViewPointedRow(row);
  const QString logged = row != nullptr ? nodeOf(row).path : QString();
  if (logged != m_loggedViewPointed) {
    m_loggedViewPointed = logged;
    qDebug().noquote() << QStringLiteral("Browser row pointed from the view: %1")
                              .arg(logged.isEmpty() ? QStringLiteral("none") : logged);
  }
}

bool BrowserPanel::rowShownSelected(const QString& path) const {
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (nodeOf(*it).path == path) {
      return m_tree->shownSelected(*it);
    }
  }
  return false;
}

BrowserPanel::RowPlaces BrowserPanel::rowPlaces(const QString& path) const {
  RowPlaces found;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (nodeOf(*it).path != path) {
      continue;
    }
    if (m_tree->visualItemRect(*it).isEmpty()) {
      break;
    }
    const BrowserDelegate::Parts parts = m_tree->partsOf(*it);
    found.name = parts.name;
    found.eye = parts.eye;
    found.radio = parts.radio;
    found.elided = parts.elided;
    found.sketches = parts.sketches; // mitcad#3199
    found.sketchList = parts.sketchList;
    found.sketchEyes = parts.sketchEyes; // mitcad#7398
    found.policy = parts.policy; // mitcad#4042
    found.board = parts.board;
    break;
  }
  return found;
}

bool BrowserPanel::eyeAt(QTreeWidgetItem* row, const QPoint& at) const {
  if (row == nullptr || m_tree->visualItemRect(row).isEmpty() || m_tree->itemAt(at) != row) {
    return false;
  }
  return nodeOf(row).hasEye && m_tree->partsOf(row).eye.contains(at);
}

QRegion BrowserPanel::rowsRegion() const {
  QRegion region;
  const QWidget* viewport = m_tree->viewport();
  const QRect inside = viewport->rect();
  const QPoint origin = viewport->mapTo(this, QPoint(0, 0));
  for (QModelIndex index = m_tree->indexAt(QPoint(0, 0)); index.isValid(); index = m_tree->indexBelow(index)) {
    const QRect row = m_tree->visualRect(index);
    if (row.top() > inside.bottom()) {
      break;
    }
    region += m_tree->rowBox(index).intersected(inside).translated(origin);
    // A row's fold control (mitcad#3257) reaches before its box: a click
    // there folds the row, not the view behind it.
    region += m_tree->foldRect(index).intersected(inside).translated(origin);
    // The gap to the next row's box too (mitcad#2414): it still shows the
    // view, but the wheel there scrolls the rows (at either end the card
    // takes it, GlassCard::wheelEvent), not the camera.
    region += m_tree->gapBelow(index).intersected(inside).translated(origin);
  }
  for (const QScrollBar* bar : {m_tree->verticalScrollBar(), m_tree->horizontalScrollBar(), m_leftBar}) {
    if (bar != nullptr && bar->isVisible()) {
      region += QRect(bar->mapTo(this, QPoint(0, 0)), bar->size());
    }
  }
  // A rename editor, as wide as the row.
  for (const QWidget* child : viewport->findChildren<QWidget*>(Qt::FindDirectChildrenOnly)) {
    if (child->isVisible()) {
      region += child->geometry().translated(origin);
    }
  }
  // The bar above the rows (mitcad#807), on its own box.
  if (m_topBar != nullptr && m_topBar->isVisible()) {
    region += m_topBar->geometry();
  }
  return region;
}

int BrowserPanel::rowsWidth(int height) const {
  // Nothing here reads where the panel or the rows' viewport are now: a
  // panel hidden in its collapsed card keeps a size of its own, or was never
  // laid out (mitcad#7577).
  const int room = height - topBarHeight() - 2 * m_tree->frameWidth();
  const QModelIndex first = m_tree->model()->index(0, 0);
  if (room <= 0 || !first.isValid()) {
    return 0;
  }
  const QRect firstRow = m_tree->visualRect(first); // lays the rows out when they changed
  const int step = firstRow.height() > 0 ? firstRow.height() : rowHeight();
  int rows = shownRows();
  int end = -1;
  if (m_fitPending && rows * rowHeight() > room + topBarHeight()) {
    // A design opened whose rows do not fit is folded once the panel shows
    // (fitOpenedDesign): the top rows and those right under them are left.
    rows = 0;
    const auto take = [this, &rows, &end, step, room](const QTreeWidgetItem* item) {
      if (rows * step < room) {
        end = std::max(end, m_tree->fullBoxEnd(m_tree->indexFromItem(item)));
      }
      ++rows;
    };
    for (int top = 0; top < m_tree->topLevelItemCount(); ++top) {
      const QTreeWidgetItem* item = m_tree->topLevelItem(top);
      if (item->isHidden()) {
        continue;
      }
      take(item);
      for (int child = 0; child < item->childCount(); ++child) {
        if (!item->child(child)->isHidden()) {
          take(item->child(child));
        }
      }
    }
  } else {
    // The rows from the first in sight. In more room than the rows were
    // scrolled in, the scroll bar comes back as far as they fill it, by
    // whole rows where the view scrolls by rows.
    int back = std::max(0, -firstRow.top() - std::max(0, rows * step - room));
    if (m_tree->verticalScrollMode() == QAbstractItemView::ScrollPerItem) {
      back -= back % step;
    }
    QModelIndex index = m_tree->indexAt(QPoint(0, 0));
    while (index.isValid() && m_tree->visualRect(index).top() + back > 0) {
      const QModelIndex above = m_tree->indexAbove(index);
      if (!above.isValid()) {
        break;
      }
      index = above;
    }
    for (; index.isValid() && m_tree->visualRect(index).top() + back < room; index = m_tree->indexBelow(index)) {
      end = std::max(end, m_tree->fullBoxEnd(index));
    }
  }
  if (end < 0) {
    return 0;
  }
  // Around the rows: the tree's frame, and the scroll bar while they
  // overflow (the Rows background's at the left).
  int whole = 2 * m_tree->frameWidth() + end + 1;
  if (rows * step > room) {
    const QScrollBar* bar = m_scrollBarLeft && m_leftBar != nullptr ? m_leftBar : m_tree->verticalScrollBar();
    whole += bar->sizeHint().width();
  }
  if (m_topBar != nullptr && !m_topBar->isHidden()) {
    whole = std::max(whole, m_topBar->sizeHint().width());
  }
  return whole;
}

void BrowserPanel::setTopBar(QWidget* bar) {
  m_topBar = bar;
  static_cast<QVBoxLayout*>(layout())->insertWidget(0, bar);
  // Shown, hidden or resized: the card's height and the Rows background's
  // boxes follow it.
  bar->installEventFilter(this);
  bar->setAutoFillBackground(m_rows);
}

void BrowserPanel::queueRowsRegion() {
  if (!m_rows || m_rowsQueued) {
    return;
  }
  m_rowsQueued = true;
  // After the tree has laid out the change (its rows' layout is delayed).
  TestSync::singleShot(0, this, [this] {
    m_rowsQueued = false;
    if (m_rows) {
      emit rowsRegionChanged();
      logLayout(); // the place beside the rows may have moved
    }
  });
}

void BrowserPanel::settleRows() {
  if (!m_rows) {
    return;
  }
  m_tree->indexAt(QPoint(0, 0)); // lays the changed rows out, and with them the scroll bar's range
  layout()->activate();          // the tree beside the left scroll bar, or back in its place without it
  emit rowsRegionChanged();
}

bool BrowserPanel::eventFilter(QObject* watched, QEvent* event) {
  if (m_topBar != nullptr && watched == m_topBar) {
    switch (event->type()) {
    case QEvent::Show:
    case QEvent::Hide:
    case QEvent::LayoutRequest: // its height changes (a notice shown)
      emit contentHeightChanged();
      queueRowsRegion();
      TestSync::singleShot(0, this, [this] { logLayout(); }); // the rows moved
      break;
    case QEvent::Resize:
      queueRowsRegion();
      break;
    default:
      break;
    }
    return QWidget::eventFilter(watched, event);
  }
  if (watched == m_tree->viewport()) {
    switch (event->type()) {
    case QEvent::Resize:
      queueFit(); // a design opened before the panel had its size fits now
      queueRowsRegion();
      break;
    case QEvent::Show:
      queueFit();
      break;
    case QEvent::ChildAdded:
    case QEvent::ChildRemoved:
      queueRowsRegion();
      break;
    case QEvent::MouseMove: {
      const QPoint at = static_cast<QMouseEvent*>(event)->position().toPoint();
      // Followed in every layout: the Rows background's box and a
      // configurable component's gear (mitcad#2778) show it.
      m_tree->setHover(m_tree->indexAt(at));
      m_tree->setFoldHover(at); // mitcad#3257
      m_tree->setSketchHover(at); // mitcad#3199
      hoverNode(nodeOf(m_tree->itemAt(at)));
      hoverBindings(m_tree->itemAt(at), at); // mitcad#862
      break;
    }
    case QEvent::Leave:
      m_tree->setHover(QModelIndex());
      m_tree->clearFoldHover();
      m_tree->setSketchHover(QPoint(-1, -1));
      hoverNode(BrowserNode());
      hoverBindings(nullptr, QPoint());
      break;
    case QEvent::Hide:
      hoverDatum(BrowserNode());
      break;
    case QEvent::MouseButtonPress:
      // A click on the badge pins the card instead (mitcad#862).
      m_bindingsTimer->stop();
      m_bindingsHover.clear();
      break;
    default:
      break;
    }
  } else if (event->type() == QEvent::Show || event->type() == QEvent::Hide) {
    queueRowsRegion(); // a scroll bar
  }
  return QWidget::eventFilter(watched, event);
}

QSize BrowserPanel::sizeHint() const { return QSize(kDefaultWidth, QWidget::sizeHint().height()); }

BrowserNode BrowserPanel::nodeOf(const QTreeWidgetItem* item) const {
  return m_nodes.value(const_cast<QTreeWidgetItem*>(item));
}

bool BrowserPanel::dropFor(const QVector<BrowserNode>& sources, const BrowserNode& target, double where,
                           BrowserDrop* place) {
  *place = BrowserDrop::Onto;
  const bool lowerHalf = where > 0.5;
  if (sources.isEmpty() || !target.isValid()) {
    return false;
  }
  // A selection set's member rows (mitcad#2192) are links: they are not
  // moved, and nothing is dropped among them.
  if (target.isSetMember() ||
      std::any_of(sources.begin(), sources.end(), [](const BrowserNode& source) { return source.isSetMember(); })) {
    return false;
  }
  const BrowserNode::Type kind = sources.first().type;
  if (kind == BrowserNode::Type::CamManualCode) {
    // A lathe setup's block of manual G-code (mitcad#2532), one at a time,
    // within its own setup: on the setup's row, below it (the program's
    // start); on one of the setup's operations or other blocks, before it,
    // or after it with `lowerHalf`. Another setup's rows refuse it.
    const BrowserNode& source = sources.first();
    if (sources.size() != 1) {
      return false;
    }
    if (target.type == BrowserNode::Type::CamSetup) {
      *place = BrowserDrop::After;
      return target.uid == source.camSetup;
    }
    if (target.type == BrowserNode::Type::CamOperation || target.type == BrowserNode::Type::CamManualCode) {
      *place = lowerHalf ? BrowserDrop::After : BrowserDrop::Before;
      return target.camSetup == source.camSetup && !(target.type == source.type && target.uid == source.uid);
    }
    return false;
  }
  // Folders' rows (mitcad#8211) among the folders of their list: before
  // another one, or after it with `lowerHalf` (folders do not nest).
  if (!folderList(sources.first()).isEmpty()) {
    const BrowserNode& first = sources.first();
    if (!sameFolderList(first, target) ||
        !std::all_of(sources.begin(), sources.end(),
                     [&first](const BrowserNode& source) { return sameFolderList(first, source); })) {
      return false;
    }
    *place = lowerHalf ? BrowserDrop::After : BrowserDrop::Before;
    return std::none_of(sources.begin(), sources.end(),
                        [&target](const BrowserNode& source) { return source.uid == target.uid; });
  }
  // The occurrence path of the occurrence a component's row is placed in
  // ("O1/O4": "O1"; "O1": the root's, "").
  const auto parentOf = [](const QString& path) {
    const qsizetype slash = path.lastIndexOf(QLatin1Char('/'));
    return slash < 0 ? QString() : path.left(slash);
  };
  // Body, sketch and construction rows of one occurrence onto a
  // component's row or the root's (mitcad#3413): their features moved
  // there by Move to Component, the model's to decide (setMoveCheck), also
  // for their own component's row.
  if (target.type == BrowserNode::Type::Component && movesToComponent(sources.first())) {
    const BrowserNode& first = sources.first();
    for (const BrowserNode& source : sources) {
      if (source.type != kind || !movesToComponent(source) || source.component != first.component ||
          source.occurrence != first.occurrence) {
        return false;
      }
    }
    *place = BrowserDrop::Into;
    return true;
  }
  const bool component = kind == BrowserNode::Type::Component;
  if (kind == BrowserNode::Type::Sketch || kind == BrowserNode::Type::Datum) {
    return dropsIntoFeatureFolder(sources, target);
  }
  if (!component && kind != BrowserNode::Type::Body) {
    return false;
  }
  // Rows of one parent: the occurrences of one occurrence's component, or
  // the bodies of one component.
  const QString parent = component ? parentOf(sources.first().occurrence) : sources.first().component;
  bool foldered = false;
  for (const BrowserNode& source : sources) {
    if (source.type != kind || (component ? source.occurrence.isEmpty() || parentOf(source.occurrence) != parent
                                          : source.component != parent)) {
      return false;
    }
    foldered = foldered || !source.folder.isEmpty();
  }
  const auto anyOutside = [&sources](const QString& folder) {
    return std::any_of(sources.begin(), sources.end(),
                       [&folder](const BrowserNode& source) { return source.folder != folder; });
  };
  if (component) {
    // Into a folder of their parent's occurrences; out of their folders
    // onto their parent's row.
    if (target.type == BrowserNode::Type::ComponentFolder && target.occurrence == parent) {
      return anyOutside(target.uid);
    }
    if (target.type == BrowserNode::Type::Component && target.occurrence == parent && foldered) {
      return true;
    }
    if (target.type != BrowserNode::Type::Component) {
      return false;
    }
    const bool own = std::any_of(sources.begin(), sources.end(), [&target](const BrowserNode& source) {
      return source.occurrence == target.occurrence;
    });
    // Before or after a sibling's row (mitcad#2104), in its group: into its
    // folder, or out of theirs, at that place; its middle is a parent
    // change (mitcad#3194).
    const bool sibling = !target.occurrence.isEmpty() && parentOf(target.occurrence) == parent;
    if (sibling && (where < kDropEdge || where > 1.0 - kDropEdge || own)) {
      *place = where > 0.5 ? BrowserDrop::After : BrowserDrop::Before;
      return !own;
    }
    // Into another component's row or the root's as their new parent
    // (mitcad#3194), anywhere on it: the model decides (setParentCheck),
    // also for their own parent's row (where they already are).
    *place = BrowserDrop::Into;
    return true;
  }
  // Into a folder of their Bodies folder; out of their folders onto the
  // Bodies folder.
  if (target.type == BrowserNode::Type::BodyFolder && target.component == parent) {
    return anyOutside(target.uid);
  }
  if (target.type == BrowserNode::Type::Bodies && target.component == parent) {
    return foldered;
  }
  return false;
}

QString BrowserPanel::folderList(const BrowserNode& node) {
  switch (node.type) {
  case BrowserNode::Type::ComponentFolder:
    return QStringLiteral("components");
  case BrowserNode::Type::BodyFolder:
    return QStringLiteral("bodies");
  case BrowserNode::Type::SketchFolder:
    return QStringLiteral("sketches");
  case BrowserNode::Type::ConstructionFolder:
    return QStringLiteral("construction");
  default:
    return QString();
  }
}

bool BrowserPanel::sameFolderList(const BrowserNode& a, const BrowserNode& b) {
  return a.type == b.type && a.component == b.component && a.occurrence == b.occurrence;
}

QStringList BrowserPanel::foldersBeside(const BrowserNode& folder) const {
  QStringList names;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode row = nodeOf(*it);
    if (sameFolderList(row, folder)) {
      names << row.uid;
    }
  }
  return names;
}

bool BrowserPanel::dropsIntoFeatureFolder(const QVector<BrowserNode>& sources, const BrowserNode& target) {
  // Rows of one kind and one component, each listed in its Sketches or
  // Construction folder: not one in a construction set, one under the
  // feature that uses it, or a joint origin.
  const BrowserNode& first = sources.first();
  bool foldered = false;
  bool outside = false;
  for (const BrowserNode& source : sources) {
    if (source.type != first.type || source.component != first.component || !movesToComponent(source) ||
        !source.constructionSet.isEmpty() || !source.feature.isEmpty()) {
      return false;
    }
    foldered = foldered || !source.folder.isEmpty();
    outside = outside || source.folder != target.uid;
  }
  if (target.component != first.component) {
    return false;
  }
  // Into a folder of their own Sketches or Construction folder; out of
  // their folders onto that folder.
  const bool sketches = first.type == BrowserNode::Type::Sketch;
  if (target.type == (sketches ? BrowserNode::Type::SketchFolder : BrowserNode::Type::ConstructionFolder)) {
    return outside;
  }
  return target.type == (sketches ? BrowserNode::Type::Sketches : BrowserNode::Type::Construction) && foldered;
}

bool BrowserPanel::movesToComponent(const BrowserNode& node) {
  if (node.isSetMember()) {
    return false;
  }
  switch (node.type) {
  case BrowserNode::Type::Body:
  case BrowserNode::Type::Sketch:
    return true;
  case BrowserNode::Type::Datum:
    return node.featureType != QStringLiteral("joint_origin");
  default:
    return false;
  }
}

void BrowserPanel::hoverNode(const BrowserNode& node) {
  hoverJoint(node);
  hoverBodies(node);
  hoverFeature(node);
  hoverCurve(node);
  hoverDatum(node);
}

void BrowserPanel::hoverDatum(const BrowserNode& node) {
  const bool datum = node.type == BrowserNode::Type::OriginDatum ||
                     (node.type == BrowserNode::Type::Datum &&
                      (node.featureType == QLatin1String("construction_plane") ||
                       node.featureType == QLatin1String("construction_axis") ||
                       node.featureType == QLatin1String("construction_point")));
  const QString key = datum ? keyOf(node) : QString();
  if (key != m_hoveredDatum) {
    m_hoveredDatum = key;
    emit datumHovered(datum ? node : BrowserNode());
  }
}

void BrowserPanel::updateDatumUnderPointer() {
  if (m_building || !m_tree->viewport()->underMouse()) {
    return;
  }
  hoverDatum(nodeOf(m_tree->itemAt(m_tree->viewport()->mapFromGlobal(QCursor::pos()))));
}

void BrowserPanel::hoverCurve(const BrowserNode& node) {
  // A sketch curve's row (mitcad#1978): the view paints the curve.
  const bool curve = node.type == BrowserNode::Type::SketchCurve;
  const QString key = curve ? keyOf(node) : QString();
  if (key == m_hoveredCurve) {
    return;
  }
  m_hoveredCurve = key;
  emit curveHovered(curve ? node : BrowserNode());
}

void BrowserPanel::setSketchCurves(const QHash<QString, QVector<BrowserSketchCurve>>& curves) {
  if (curves == m_sketchCurves) {
    return;
  }
  m_sketchCurves = curves;
  // In place, without a rebuild: each sketch row's curve rows taken away
  // and added again as the map has them now.
  QVector<QTreeWidgetItem*> sketchRows;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (it.value().type == BrowserNode::Type::Sketch) {
      sketchRows.append(it.key());
    }
  }
  const bool wasBuilding = m_building;
  m_building = true; // no selection or rename signals while the rows change
  {
    const QSignalBlocker blocker(m_tree);
    for (QTreeWidgetItem* row : std::as_const(sketchRows)) {
      deleteRows(row, [this](QTreeWidgetItem* child) {
        const auto node = m_nodes.constFind(child);
        if (node == m_nodes.cend() || node.value().type != BrowserNode::Type::SketchCurve) {
          return false;
        }
        m_nodes.erase(node);
        return true;
      });
      addCurveRows(row);
    }
  }
  m_building = wasBuilding;
  // A hovered curve row that went: its paint goes too.
  if (!m_hoveredCurve.isEmpty()) {
    bool there = false;
    for (auto it = m_nodes.cbegin(); it != m_nodes.cend() && !there; ++it) {
      there = it.value().type == BrowserNode::Type::SketchCurve && keyOf(it.value()) == m_hoveredCurve;
    }
    if (!there) {
      hoverCurve(BrowserNode());
    }
  }
  int count = 0;
  for (const QVector<BrowserSketchCurve>& listed : curves) {
    count += static_cast<int>(listed.size());
  }
  const QString line = curves.isEmpty() ? QStringLiteral("none")
                                        : QStringLiteral("%1 sketches, %2 curves").arg(curves.size()).arg(count);
  if (line != m_loggedSketchCurves) {
    m_loggedSketchCurves = line;
    qDebug().noquote() << QStringLiteral("Browser sketch curves: %1").arg(line);
  }
  emit contentHeightChanged();
  emit rowsRestyled(); // another presentation reads the rows again
  queueRowsRegion();
  QTimer::singleShot(0, this, &BrowserPanel::logLayout);
}

void BrowserPanel::addCurveRows(QTreeWidgetItem* sketchRow) {
  const BrowserNode sketch = m_nodes.value(sketchRow);
  const auto listed = m_sketchCurves.constFind(sketch.uid);
  if (listed == m_sketchCurves.cend()) {
    return;
  }
  const QVariant sketchRole = sketchRow->data(kName, kTextRole);
  const bool dimmed = sketchRole.isValid() && sketchRole.toInt() == static_cast<int>(ColorRole::TextHidden);
  for (const BrowserSketchCurve& curve : listed.value()) {
    BrowserNode node;
    node.type = BrowserNode::Type::SketchCurve;
    node.uid = sketch.uid;
    node.occurrence = sketch.occurrence;
    node.component = sketch.component;
    node.feature = sketch.feature;
    node.curve = curve.id;
    node.featureType = curve.geometry;
    node.name = curve.name;
    // Named in words, never by its id (docs/ui-conventions.md).
    const QString tip = curve.construction ? tr("%1 of %2, construction: click to pick it").arg(curve.name, sketch.name)
                                           : tr("%1 of %2: click to pick it").arg(curve.name, sketch.name);
    QTreeWidgetItem* row = addRow(sketchRow, node, curve.icon, tip);
    // Gray as its sketch's row is (hidden, failed), or as construction;
    // only the hidden one's icon faded (mitcad#4126).
    if (dimmed || curve.construction) {
      setNameRole(row, ColorRole::TextHidden);
    }
    if (!dimmed && curve.construction) {
      row->setData(kName, kConstructionGrayRole, true);
    }
  }
}

void BrowserPanel::hoverFeature(const BrowserNode& node) {
  // A feature's or a construction feature's row: the places its notices
  // name (mitcad#1327). A sketch's row (mitcad#4947): the sketch itself
  // with its notices' places, one row at a time (the same sketch under
  // another feature or in another occurrence is another row).
  const bool sketch = node.type == BrowserNode::Type::Sketch;
  const bool feature = node.type == BrowserNode::Type::Feature || node.type == BrowserNode::Type::Datum;
  static const QString kSketchRow = QStringLiteral("sketch-row:");
  const QString key = sketch ? kSketchRow + keyOf(node) : feature ? node.uid : QString();
  if (key == m_hoveredFeature) {
    return;
  }
  const bool wasSketch = m_hoveredFeature.startsWith(kSketchRow);
  m_hoveredFeature = key;
  if (sketch) {
    emit sketchHovered(node);
    return;
  }
  if (wasSketch) {
    emit sketchHovered(BrowserNode());
    if (!feature) {
      return; // left: nothing more to clear
    }
  }
  emit featureHovered(feature ? node.uid : QString());
}

void BrowserPanel::hoverJoint(const BrowserNode& node) {
  QString uid;
  QString occurrence;
  // Joints, as-built joints and constraint sets: what the view highlights.
  if (node.type == BrowserNode::Type::Joint &&
      (node.featureType == QStringLiteral("joint") || node.featureType == QStringLiteral("as_built_joint") ||
       node.featureType == QStringLiteral("constraint_set"))) {
    uid = node.uid;
    occurrence = node.occurrence;
  }
  const QString key = uid.isEmpty() ? QString() : uid + QLatin1Char('@') + occurrence;
  if (key == m_hoveredJoint) {
    return;
  }
  m_hoveredJoint = key;
  emit jointHovered(uid, occurrence);
}

void BrowserPanel::hoverBodies(const BrowserNode& row) {
  BrowserNode node;
  // A body, or an occurrence (a component's row below the root) with all
  // the bodies in it.
  if (row.type == BrowserNode::Type::Body ||
      (row.type == BrowserNode::Type::Component && !row.occurrence.isEmpty())) {
    node = row;
  }
  const QString key = node.isValid() ? keyOf(node) : QString();
  if (key == m_hoveredBodies) {
    return;
  }
  m_hoveredBodies = key;
  emit bodiesHovered(node);
}

QVector<BrowserPanel::PresentationRow> BrowserPanel::presentationRows() const {
  QVector<PresentationRow> rows;
  const auto append = [this, &rows](const auto& self, const QTreeWidgetItem* item,
                                  const QString& parent) -> void {
    const BrowserNode node = nodeOf(item);
    const QString key = keyOf(node);
    // A bound row's icon keeps the fx mark there (mitcad#862: the Qt rows
    // draw the fx badge after the name).
    const QIcon icon = item->data(kName, kBindingsRole).toInt() > 0 ? boundIcon(item->icon(0)) : item->icon(0);
    rows.append({key, parent, node, item->toolTip(0), icon, item->isExpanded(),
                 item->data(kName, kRadioRole).isValid(), item->data(kName, kRadioRole).toBool(),
                 item->data(kName, kBindingsRole).toInt(), rowTone(item),
                 item->data(kName, kEyeIsolatedRole).toBool()  ? tr("Hidden by Isolate: click to show it too")
                 : item->data(kName, kEyeParentRole).isValid() ? hiddenWithTip(item->data(kName, kEyeParentRole).toString())
                                                               : item->data(kName, kEyeTipRole).toString(),
                 item->data(kName, kEyeBoundRole).toBool(), item->data(kName, kMakeRole).toString(),
                 item->data(kName, kEyeRole).toBool() && item->data(kName, kEyeTransparentRole).toBool(),
                 item->data(kName, kEyeRole).toBool(),
                 item->data(kName, kGeometryLinksRole).toString()}); // mitcad#3288
    for (int index = 0; index < item->childCount(); ++index) {
      self(self, item->child(index), key);
    }
  };
  for (int index = 0; index < m_tree->topLevelItemCount(); ++index) {
    append(append, m_tree->topLevelItem(index), QString());
  }
  return rows;
}

void BrowserPanel::setPresentationExpanded(const QString& key, bool expanded) {
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (keyOf(nodeOf(*it)) != key) continue;
    if ((*it)->isExpanded() != expanded) {
      (*it)->setExpanded(expanded);
      emit contentHeightChanged();
    }
    return;
  }
}

QString BrowserPanel::keyOf(const BrowserNode& node) const {
  // A member's row of a selection set (mitcad#2192): under its set, apart
  // from its item's own row.
  if (node.isSetMember()) {
    BrowserNode own = node;
    own.selectionSet.clear();
    return QStringLiteral("set-member:%1>").arg(node.selectionSet) + keyOf(own);
  }
  const QString at = QLatin1Char('@') + node.occurrence;
  switch (node.type) {
  case BrowserNode::Type::Settings:
    return QStringLiteral("settings");
  case BrowserNode::Type::Units:
    return QStringLiteral("units");
  case BrowserNode::Type::ExportOnSave:
    return QStringLiteral("export-on-save");
  case BrowserNode::Type::NamedViews:
    return QStringLiteral("views");
  case BrowserNode::Type::NamedView:
    return QStringLiteral("view:") + node.uid;
  // A component's own Origin folder (mitcad#3322) by its occurrence; the
  // root's as before.
  case BrowserNode::Type::Origin:
    return node.occurrence.isEmpty() ? QStringLiteral("origin") : QStringLiteral("origin") + at;
  case BrowserNode::Type::OriginDatum:
    return node.occurrence.isEmpty() ? QStringLiteral("origin:") + node.uid : QStringLiteral("origin:") + node.uid + at;
  case BrowserNode::Type::Component:
    return QStringLiteral("component") + at;
  case BrowserNode::Type::Bodies:
    return QStringLiteral("bodies") + at;
  case BrowserNode::Type::Sketches:
    return QStringLiteral("sketches") + at;
  case BrowserNode::Type::Construction:
    return QStringLiteral("construction") + at;
  case BrowserNode::Type::Body:
    return QStringLiteral("body:") + node.uid + at;
  case BrowserNode::Type::Sketch:
    // Under a feature's row (mitcad#1699): one under each feature using it.
    return node.feature.isEmpty() ? QStringLiteral("sketch:") + node.uid + at
                                  : QStringLiteral("sketch:%1>%2").arg(node.uid, node.feature) + at;
  case BrowserNode::Type::Datum:
    return QStringLiteral("datum:") + node.uid + at;
  case BrowserNode::Type::Analyses:
    return QStringLiteral("analyses");
  case BrowserNode::Type::Analysis:
    return QStringLiteral("analysis:") + node.uid;
  case BrowserNode::Type::Joints:
    return QStringLiteral("joints") + at;
  case BrowserNode::Type::Joint:
    return QStringLiteral("joint:") + node.uid + at;
  case BrowserNode::Type::Feature:
    // One row under each sketch it uses.
    return QStringLiteral("feature:%1<%2").arg(node.uid, node.sketch) + at;
  case BrowserNode::Type::SheetRules:
    return QStringLiteral("sheetrules:%1<%2").arg(node.uid, node.sketch) + at;
  case BrowserNode::Type::FlatPattern:
    return QStringLiteral("flat:") + node.uid + at;
  case BrowserNode::Type::MotionStudies:
    return QStringLiteral("studies");
  case BrowserNode::Type::MotionStudy:
    return QStringLiteral("study:") + node.uid;
  case BrowserNode::Type::ContactSets:
    return QStringLiteral("contacts");
  case BrowserNode::Type::ContactSet:
    return QStringLiteral("contact:") + node.uid;
  case BrowserNode::Type::MotionLinks:
    return QStringLiteral("links") + at;
  case BrowserNode::Type::Measurements:
    return QStringLiteral("measurements");
  case BrowserNode::Type::Annotation: // mitcad#8137
    return QStringLiteral("annotation:") + node.uid;
  case BrowserNode::Type::Notebook:
    return QStringLiteral("notebook:") + node.component + at;
  case BrowserNode::Type::OpenTodos:
    return QStringLiteral("notebook-todos");
  case BrowserNode::Type::InstructionsPage:
    return QStringLiteral("notebook-instructions");
  case BrowserNode::Type::PageFolder:
    return QStringLiteral("page-folder:%1:%2").arg(node.component, node.uid) + at;
  case BrowserNode::Type::Page:
    return QStringLiteral("page:") + node.uid + at;
  case BrowserNode::Type::NamedPlaces:
    return QStringLiteral("named-places:") + node.component + at;
  case BrowserNode::Type::NamedPlace:
    return QStringLiteral("named-place:") + node.uid + at;
  case BrowserNode::Type::Drawings:
    return QStringLiteral("drawings") + at;
  case BrowserNode::Type::Drawing:
    return QStringLiteral("drawing:") + node.uid + at;
  case BrowserNode::Type::ImageReferences:
    return QStringLiteral("images");
  case BrowserNode::Type::ImageReference:
    return QStringLiteral("image:") + node.uid;
  case BrowserNode::Type::PointClouds: // mitcad#2240
    return QStringLiteral("point-clouds");
  case BrowserNode::Type::PointCloud:
    return QStringLiteral("point-cloud:") + node.uid;
  case BrowserNode::Type::Decals: // mitcad#2244
    return QStringLiteral("decals");
  case BrowserNode::Type::Decal:
    return QStringLiteral("decal:") + node.uid;
  case BrowserNode::Type::ExplodeViews: // mitcad#2113
    return QStringLiteral("explode-views") + at;
  case BrowserNode::Type::ExplodeView:
    return QStringLiteral("explode-view:") + node.uid;
  case BrowserNode::Type::CenterOfMass:
    return QStringLiteral("center-of-mass");
  case BrowserNode::Type::Features:
    return QStringLiteral("features") + at;
  case BrowserNode::Type::CamFolder: // mitcad#1013
    return QStringLiteral("cam");
  case BrowserNode::Type::CamSetup:
    return QStringLiteral("cam-setup:") + node.uid;
  case BrowserNode::Type::CamOperation:
    return QStringLiteral("cam-operation:") + node.uid;
  case BrowserNode::Type::CamManualCode: // mitcad#2506
    return QStringLiteral("cam-manual:") + node.uid;
  case BrowserNode::Type::CamPointsProfile: // mitcad#2767
    return QStringLiteral("cam-profile:") + node.uid;
  case BrowserNode::Type::CamPattern: // PT2: by its place in its setup's patterns
    return QStringLiteral("cam-pattern:") + node.uid;
  case BrowserNode::Type::CamOperationTool: // 2026-12-12: by its operation
    return QStringLiteral("cam-op-tool:") + node.uid;
  case BrowserNode::Type::BodyFolder: // mitcad#1802
    return QStringLiteral("body-folder:") + node.uid + at;
  case BrowserNode::Type::SketchFolder: // mitcad#7754
    return QStringLiteral("sketch-folder:") + node.uid + at;
  case BrowserNode::Type::ConstructionFolder:
    return QStringLiteral("construction-folder:") + node.uid + at;
  case BrowserNode::Type::SketchCurve: // mitcad#1978: under each of its sketch's rows
    return QStringLiteral("curve:%1/%2>%3").arg(node.uid, node.curve, node.feature) + at;
  case BrowserNode::Type::SketchBlocks: // mitcad#2110
    return QStringLiteral("sketch-blocks");
  case BrowserNode::Type::SketchBlock:
    return QStringLiteral("sketch-block:") + node.uid;
  case BrowserNode::Type::ComponentFolder: // mitcad#2103
    return QStringLiteral("component-folder:") + node.uid + at;
  case BrowserNode::Type::SelectionSets: // mitcad#2192
    return QStringLiteral("selection-sets");
  case BrowserNode::Type::SelectionSet:
    return QStringLiteral("selection-set:") + node.uid;
  case BrowserNode::Type::ConstructionSet: // mitcad#2514
    return QStringLiteral("construction-set:") + node.uid + at;
  case BrowserNode::Type::SimulationStudies: // mitcad#1335
    return QStringLiteral("simulation");
  case BrowserNode::Type::SimulationStudy:
    return QStringLiteral("simulation-study:") + node.uid;
  case BrowserNode::Type::SimulationItem:
    return QStringLiteral("simulation-%1:%2/%3").arg(node.featureType, node.feature, node.uid);
  case BrowserNode::Type::ComponentVariants: // mitcad#2691
    return QStringLiteral("component-variants:") + node.uid + at;
  case BrowserNode::Type::Positions: // mitcad#3705
    return QStringLiteral("positions");
  case BrowserNode::Type::Position:
    return QStringLiteral("position:") + node.uid;
  case BrowserNode::Type::PurchasedItems: // mitcad#5005
    return QStringLiteral("purchased-items");
  case BrowserNode::Type::PurchasedItem:
    return QStringLiteral("purchased-item:") + node.uid;
  case BrowserNode::Type::DisplayStates: // mitcad#5530
    return QStringLiteral("display-states");
  case BrowserNode::Type::DisplayState:
    return QStringLiteral("display-state:") + node.uid;
  case BrowserNode::Type::None:
    break;
  }
  return QString();
}

namespace {

// A row whose item follows expressions (mitcad#809, mitcad#862): the fx
// badge after its name with the count of its bound properties (`fx 3`),
// whose card says what they follow, and log lines for the UI tests
// ("Browser fx Root/Bodies/Body1: Appearance = switch(...)", "Browser fx
// badge Root/Bodies/Body1: fx 3").
void markBound(QTreeWidgetItem* row, const QString& path, const QStringList& lines, int count) {
  if (lines.isEmpty() || count <= 0) {
    return;
  }
  row->setData(kName, kBindingsRole, count);
  const QString tip = row->toolTip(kName);
  row->setToolTip(kName, (tip.isEmpty() ? QString() : tip + QLatin1Char('\n')) +
                             BrowserPanel::tr("Follows expressions: point at fx %1 to see what").arg(count));
  qDebug().noquote() << QStringLiteral("Browser fx %1: %2").arg(path, lines.join(QStringLiteral("; ")));
  qDebug().noquote() << QStringLiteral("Browser fx badge %1: %2").arg(path, bindingsText(count));
}

// The light bulb of a row that follows a condition (`bound`: drawn with the
// fx corner badge), with a tooltip that says what a click does, and a log
// line for the UI tests ("Browser fx bulb Root/Bodies/Body2 off: Shown
// when …"). A Bodies folder's eye is its own since mitcad#1771 and changes
// no body, so it has the plain bulb without such a tooltip.
void markConditionBulb(QTreeWidgetItem* row, const QString& path, bool visible, const QString& tip,
                       bool bound) {
  row->setData(kName, kEyeTipRole, tip);
  if (bound) {
    row->setData(kName, kEyeBoundRole, true);
  }
  qDebug().noquote() << QStringLiteral("Browser %1 %2 %3: %4")
                            .arg(bound ? QStringLiteral("fx bulb") : QStringLiteral("bulb"), path,
                                 visible ? QStringLiteral("on") : QStringLiteral("off"), tip);
}

// The tooltip of a conditioned row's light bulb: the condition, what it
// gives now with the values of its parameters, and that a click sets the
// visibility by hand ("Shown when Holes == 'Yes'. Hidden now (Holes is
// 'No'). Clicking the light bulb shows Body2 and removes its condition.").
QString conditionBulbTip(const QString& name, bool visible, const QString& condition, const QStringList& parts) {
  QString now = visible ? BrowserPanel::tr("Shown now") : BrowserPanel::tr("Hidden now");
  if (!parts.isEmpty()) {
    now += QStringLiteral(" (%1)").arg(parts.join(QStringLiteral(", ")));
  }
  const QString click = visible ? BrowserPanel::tr("Clicking the light bulb hides %1 and removes its condition.")
                                : BrowserPanel::tr("Clicking the light bulb shows %1 and removes its condition.");
  return BrowserPanel::tr("Shown when %1. %2. %3").arg(condition, now, click.arg(name));
}

} // namespace

bool BrowserPanel::markLevel(QTreeWidgetItem* row, const DocumentSnapshot::Feature& feature) {
  // An acknowledged warning is shown as ok (mitcad#1935): its tooltip still
  // tells it, marked acknowledged.
  const FeatureState state = featureState(feature.shownStatus());
  const QString path = m_nodes.value(row).path;
  QString level;
  if (state != FeatureState::Ok) {
    level = noticeLevelName(featureStateLevel(state));
  } else if (feature.warningAcknowledged()) {
    level = QStringLiteral("acknowledged");
  }
  if (feature.warningAcknowledged()) {
    row->setToolTip(kName,
                    QStringLiteral("%1: %2").arg(feature.shownName(), acknowledgedWarningText(feature.error)));
  }
  if (m_loggedLevels.value(path) != level) {
    m_loggedLevels.insert(path, level);
    qDebug().noquote() << QStringLiteral("Browser level %1: %2")
                              .arg(path, level.isEmpty() ? QStringLiteral("none") : level);
  }
  if (state == FeatureState::Ok) {
    return false;
  }
  // As the timeline shows it: the badge, the colour, the word (mitcad#1040).
  const NoticeLevel notice = featureStateLevel(state);
  setNameRole(row, noticeTextRole(notice));
  row->setIcon(kName, QIcon(new LinkedIconEngine(row->icon(kName), noticeIcon(notice))));
  // A warning Auto Fix can fix says where it is (mitcad#1677).
  QString tip = QStringLiteral("%1: %2").arg(feature.shownName(), noticeLevelText(notice, feature.error));
  if (feature.autoFix > 0) {
    tip += QLatin1Char('\n') + autoFixHint(feature.autoFix);
  }
  row->setToolTip(kName, tip);
  return true;
}

void BrowserPanel::markLostSheet(QTreeWidgetItem* row, bool lost) {
  // A log line for the UI tests ("Browser level Root/Bodies/Body1: warning").
  const QString path = m_nodes.value(row).path;
  const QString level = lost ? noticeLevelName(NoticeLevel::Warning) : QString();
  if (m_loggedLevels.value(path) != level) {
    m_loggedLevels.insert(path, level);
    qDebug().noquote() << QStringLiteral("Browser level %1: %2")
                              .arg(path, level.isEmpty() ? QStringLiteral("none") : level);
  }
  if (lost) {
    setNameRole(row, noticeTextRole(NoticeLevel::Warning));
    row->setIcon(kName, QIcon(new LinkedIconEngine(row->icon(kName), noticeIcon(NoticeLevel::Warning))));
  }
}

void BrowserPanel::markSourceFailures(QTreeWidgetItem* row, const DocumentSnapshot::Component& component,
                                      const DocumentSnapshot::Feature* warning) {
  // The feature warns while it is built and before the marker.
  const bool acknowledged = warning != nullptr && warning->warningAcknowledged();
  const bool warned = warning != nullptr && warning->warned();
  // A log line for the UI tests ("Browser level Root/Knob:1: warning").
  const QString path = m_nodes.value(row).path;
  const QString level = warned         ? noticeLevelName(NoticeLevel::Warning)
                        : acknowledged ? QStringLiteral("acknowledged")
                                       : QString();
  if (m_loggedLevels.value(path) != level) {
    m_loggedLevels.insert(path, level);
    qDebug().noquote() << QStringLiteral("Browser level %1: %2")
                              .arg(path, level.isEmpty() ? QStringLiteral("none") : level);
  }
  if (!warned && !acknowledged) {
    return;
  }
  // The first few; the feature's warning in the timeline has them all.
  constexpr qsizetype kListed = 5;
  QString text = tr("These features in %1 could not be built:").arg(component.failedSource);
  for (const QString& failure : component.sourceFailures.first(std::min(kListed, component.sourceFailures.size()))) {
    text += QLatin1Char('\n') + failure;
  }
  if (const qsizetype more = component.sourceFailures.size() - kListed; more > 0) {
    text += QLatin1Char('\n') +
            tr("and %n more, listed in the warning of its feature in the timeline", nullptr, static_cast<int>(more));
  }
  row->setToolTip(kName, row->toolTip(kName) + QLatin1Char('\n') +
                             (warned ? noticeLevelText(NoticeLevel::Warning, text) : acknowledgedWarningText(text)));
  if (warned) {
    setNameRole(row, noticeTextRole(NoticeLevel::Warning));
    row->setIcon(kName, QIcon(new LinkedIconEngine(row->icon(kName), noticeIcon(NoticeLevel::Warning))));
  }
}

void BrowserPanel::markMissingLink(QTreeWidgetItem* row, const QString& file, bool marked) {
  // A log line for the UI tests ("Browser linked file of Root/Pin:1:
  // missing", "found" once it is there).
  const QString path = m_nodes.value(row).path;
  if (m_loggedMissing.contains(path) == file.isEmpty()) {
    if (file.isEmpty()) {
      m_loggedMissing.remove(path);
    } else {
      m_loggedMissing.insert(path);
    }
    qDebug().noquote() << QStringLiteral("Browser linked file of %1: %2")
                              .arg(path, file.isEmpty() ? QStringLiteral("found") : QStringLiteral("missing"));
  }
  if (file.isEmpty()) {
    return;
  }
  const QString text = tr("The linked file was not found: %1").arg(QDir::toNativeSeparators(file)) +
                       QLatin1Char('\n') +
                       tr("The bodies shown are those saved with this design, not the file's current ones.");
  row->setToolTip(kName, row->toolTip(kName) + QLatin1Char('\n') + noticeLevelText(NoticeLevel::Warning, text) +
                             QLatin1Char('\n') + tr("Right-click it and choose Locate Missing File…"));
  if (marked) {
    return;
  }
  setNameRole(row, noticeTextRole(NoticeLevel::Warning));
  row->setIcon(kName, QIcon(new LinkedIconEngine(row->icon(kName), noticeIcon(NoticeLevel::Warning))));
}

void BrowserPanel::markChangedLink(QTreeWidgetItem* row, const DocumentSnapshot::Component& component,
                                   const QString& linkedIn, bool marked) {
  // A log line for the UI tests ("Browser linked file of Root/Pin:1:
  // changed", "up to date" once it is taken).
  const QString path = m_nodes.value(row).path;
  const QString& file = component.changedLinkFile;
  if (m_loggedChangedLinks.contains(path) == file.isEmpty()) {
    if (file.isEmpty()) {
      m_loggedChangedLinks.remove(path);
    } else {
      m_loggedChangedLinks.insert(path);
    }
    qDebug().noquote() << QStringLiteral("Browser linked file of %1: %2")
                              .arg(path, file.isEmpty() ? QStringLiteral("up to date") : QStringLiteral("changed"));
  }
  if (file.isEmpty()) {
    return;
  }
  const QString text = tr("The linked file changed: %1").arg(QDir::toNativeSeparators(file));
  // One inside a linked design comes with that design: Update All Links takes
  // it through that design, whose file need not have it (mitcad#8165).
  const QString way = component.changedLinkIn.isEmpty()
                          ? tr("Right-click it and choose Update Link")
                          : tr("It is linked in %1. Right-click %1 and choose Update All Links").arg(linkedIn);
  row->setToolTip(kName, row->toolTip(kName) + QLatin1Char('\n') + noticeLevelText(NoticeLevel::Warning, text) +
                             QLatin1Char('\n') + way);
  if (marked) {
    return;
  }
  setNameRole(row, noticeTextRole(NoticeLevel::Warning));
  row->setIcon(kName, QIcon(new LinkedIconEngine(row->icon(kName), noticeIcon(NoticeLevel::Warning))));
}

QTreeWidgetItem* BrowserPanel::addRow(QTreeWidgetItem* parent, const BrowserNode& node,
                                      const QString& icon, const QString& tooltip) {
  auto* item = parent != nullptr     ? new QTreeWidgetItem(parent)
               : m_beside != nullptr ? new QTreeWidgetItem(m_beside)
                                     : new QTreeWidgetItem(m_tree);
  BrowserNode stored = node;
  stored.path = parent != nullptr ? m_nodes.value(parent).path + QLatin1Char('/') + node.name : node.name;
  const QString shownText = node.shownName();
  if (shownText != node.name && stored.editName.isEmpty()) {
    stored.editName = node.name; // a rename starts with the stored name (mitcad#7050)
  }
  item->setText(kName, shownText);
  item->setIcon(kName, themeIcon(icon));
  if (node.hasEye) {
    // What the view shows (mitcad#1700): off while Isolate leaves the row
    // out, dimmed when its own light bulb is on.
    // Hidden with an occurrence above it (mitcad#1995): off too, dimmed
    // when its own light bulb is on.
    const bool parentHides = !m_hiddenWith.isEmpty() && !node.isolatedOut;
    item->setData(kName, kEyeRole, node.visible && !node.isolatedOut && !parentHides);
    if (node.isolatedOut && node.visible) {
      item->setData(kName, kEyeIsolatedRole, true);
    }
    if (parentHides && node.visible) {
      item->setData(kName, kEyeParentRole, m_hiddenWith);
      stored.hiddenWith = m_hiddenWith;
      stored.hiddenParents = m_hiddenParents;
    }
    // Logged when it comes and goes, for the UI tests ("Browser eye
    // Root/Fairlead:1/Post:1: hidden with Fairlead:1", "...: not hidden with a
    // parent").
    const bool hiddenWith = parentHides && node.visible;
    if (hiddenWith != m_loggedHiddenWith.contains(stored.path)) {
      if (hiddenWith) {
        m_loggedHiddenWith.insert(stored.path);
      } else {
        m_loggedHiddenWith.remove(stored.path);
      }
      qDebug().noquote() << (hiddenWith ? QStringLiteral("Browser eye %1: hidden with %2").arg(stored.path, m_hiddenWith)
                                        : QStringLiteral("Browser eye %1: not hidden with a parent").arg(stored.path));
    }
  }
  // An occurrence isolated itself (mitcad#3243), or a body (mitcad#3604):
  // the isolated marker left of its eye, whatever the eye shows, its
  // tooltip naming which; logged when it comes and goes, for the UI tests
  // ("Browser isolated marker Root/Bolt:1: shown", "...: hidden").
  if (node.hasEye && node.isolatedTarget) {
    item->setData(kName, kIsolatedTargetRole,
                  node.type == BrowserNode::Type::Body ? tr("Isolated body") : tr("Isolated component"));
  }
  // A placed component's Assembly Pose when not its default (mitcad#3494):
  // its marker; logged when it changes ("Browser assembly pose marker
  // Root/Arm:1: on", "...: as_built", "...: none").
  if (node.type == BrowserNode::Type::Component && !node.occurrence.isEmpty()) {
    if (node.hasEye && !node.assemblyPose.isEmpty()) {
      item->setData(kName, kAssemblyPoseRole, node.assemblyPose);
    }
    const QString logged = m_loggedAssemblyPoses.value(stored.path);
    if (node.assemblyPose != logged) {
      if (node.assemblyPose.isEmpty()) {
        m_loggedAssemblyPoses.remove(stored.path);
      } else {
        m_loggedAssemblyPoses.insert(stored.path, node.assemblyPose);
      }
      qDebug().noquote() << QStringLiteral("Browser assembly pose marker %1: %2")
                                .arg(stored.path, node.assemblyPose.isEmpty() ? QStringLiteral("none")
                                                                              : node.assemblyPose);
    }
  }
  // A bent board's shape: its badge, and the row's description for a screen
  // reader; logged when it changes ("Browser board Root/Bodies/Body1:
  // Bent", "...: Flat", "...: none").
  if (node.type == BrowserNode::Type::Body) {
    if (!node.boardShape.isEmpty()) {
      item->setData(kName, kBoardRole, node.boardShape);
      item->setData(kName, Qt::AccessibleDescriptionRole, browserBoardText(node.boardShape));
    }
    if (node.boardShape != m_loggedBoards.value(stored.path)) {
      if (node.boardShape.isEmpty()) {
        m_loggedBoards.remove(stored.path);
      } else {
        m_loggedBoards.insert(stored.path, node.boardShape);
      }
      qDebug().noquote() << QStringLiteral("Browser board %1: %2")
                                .arg(stored.path, node.boardShape.isEmpty() ? QStringLiteral("none")
                                                  : node.boardShape == QLatin1String("flat")
                                                      ? QStringLiteral("Flat")
                                                      : QStringLiteral("Bent"));
    }
  }
  // A body or a sketch the view does not pick in this occurrence
  // (mitcad#3244): the unselectable marker in the same place; logged when
  // it comes and goes ("Browser unselectable marker Root/Bodies/Body1:
  // shown", "...: hidden").
  // A placed component's row whose whole occurrence is left out
  // (mitcad#3292) has the same marker, and so has one with anything inside
  // it left out (mitcad#5140: a body, a sketch or an occurrence in it), also
  // collapsed; the role says which (kUnselectableInside) for the tooltip.
  const bool placedComponent = node.type == BrowserNode::Type::Component && !node.occurrence.isEmpty();
  if (node.type == BrowserNode::Type::Body || node.type == BrowserNode::Type::Sketch || placedComponent) {
    const bool own = placedComponent ? DocumentSnapshot::unselectableOccurrence(m_unselectable, node.occurrence)
                                     : DocumentSnapshot::unselectableHas(m_unselectable, node.uid, node.occurrence);
    stored.unselectable =
        own || (placedComponent && DocumentSnapshot::unselectableInside(m_unselectable, node.occurrence));
    if (node.hasEye && stored.unselectable) {
      item->setData(kName, kUnselectableRole, own ? kUnselectableOwn : kUnselectableInside);
    }
    if (stored.unselectable != m_loggedUnselectable.contains(stored.path)) {
      if (stored.unselectable) {
        m_loggedUnselectable.insert(stored.path);
      } else {
        m_loggedUnselectable.remove(stored.path);
      }
      qDebug().noquote() << QStringLiteral("Browser unselectable marker %1: %2")
                                .arg(stored.path, stored.unselectable ? QStringLiteral("shown")
                                                                      : QStringLiteral("hidden"));
    }
  }
  if (node.isolatedTarget != m_loggedIsolatedTargets.contains(stored.path)) {
    if (node.isolatedTarget) {
      m_loggedIsolatedTargets.insert(stored.path);
    } else {
      m_loggedIsolatedTargets.remove(stored.path);
    }
    qDebug().noquote() << QStringLiteral("Browser isolated marker %1: %2")
                              .arg(stored.path, node.isolatedTarget ? QStringLiteral("shown") : QStringLiteral("hidden"));
  }
  // Logged when Isolate starts and stops leaving a body or component row
  // out, for the UI tests ("Browser eye Root/Part:2: isolated out", "...:
  // isolated in").
  if (node.isolatedOut != m_loggedIsolatedOut.contains(stored.path)) {
    if (node.isolatedOut) {
      m_loggedIsolatedOut.insert(stored.path);
    } else {
      m_loggedIsolatedOut.remove(stored.path);
    }
    qDebug().noquote() << QStringLiteral("Browser eye %1: %2")
                              .arg(stored.path, node.isolatedOut ? QStringLiteral("isolated out")
                                                                 : QStringLiteral("isolated in"));
  }
  // A transparent body or component (mitcad#1093): the half-open eye while
  // shown; logged when it comes and goes for the UI tests ("Browser eye
  // Root/Bodies/Body2: transparent", "...: opaque").
  if (node.hasEye && node.transparent) {
    item->setData(kName, kEyeTransparentRole, true);
  }
  if (node.type == BrowserNode::Type::Body || node.type == BrowserNode::Type::Component) {
    if (node.transparent != m_loggedTransparent.contains(stored.path)) {
      if (node.transparent) {
        m_loggedTransparent.insert(stored.path);
      } else {
        m_loggedTransparent.remove(stored.path);
      }
      qDebug().noquote() << QStringLiteral("Browser eye %1: %2")
                                .arg(stored.path, node.transparent ? QStringLiteral("transparent")
                                                                   : QStringLiteral("opaque"));
    }
  }
  if (!tooltip.isEmpty()) {
    item->setToolTip(kName, tooltip);
  }
  // Its component's bar (mitcad#1876): every row of a component (folders,
  // bodies, sketches, joints, the occurrences in it) takes its component's;
  // the design's own rows (Design Settings, Named Views) have none.
  const bool designRow = node.type == BrowserNode::Type::Settings || node.type == BrowserNode::Type::Units ||
                         node.type == BrowserNode::Type::ExportOnSave ||
                         node.type == BrowserNode::Type::NamedViews || node.type == BrowserNode::Type::NamedView ||
                         node.type == BrowserNode::Type::SelectionSets || node.type == BrowserNode::Type::SelectionSet ||
                         node.type == BrowserNode::Type::DisplayStates || node.type == BrowserNode::Type::DisplayState;
  if (const QColor bar = designRow ? QColor() : m_componentColors.value(node.component); bar.isValid()) {
    item->setData(kName, kComponentColorRole, QVariant::fromValue(bar));
  }
  const bool renamable = node.type == BrowserNode::Type::Component ||
                         node.type == BrowserNode::Type::Body ||
                         node.type == BrowserNode::Type::Sketch ||
                         node.type == BrowserNode::Type::Datum ||
                         node.type == BrowserNode::Type::Analysis || node.type == BrowserNode::Type::Joint ||
                         node.type == BrowserNode::Type::Feature ||
                         node.type == BrowserNode::Type::MotionStudy ||
                         node.type == BrowserNode::Type::ContactSet ||
                         node.type == BrowserNode::Type::Drawing ||
                         node.type == BrowserNode::Type::ImageReference ||
                         node.type == BrowserNode::Type::Decal || // mitcad#2244
                         node.type == BrowserNode::Type::SketchBlock ||
                         node.type == BrowserNode::Type::CamSetup || node.type == BrowserNode::Type::CamOperation ||
                         node.type == BrowserNode::Type::CamPattern || // PT2
                         // A folder of bodies or of components (mitcad#2103).
                         node.type == BrowserNode::Type::BodyFolder ||
                         node.type == BrowserNode::Type::ComponentFolder ||
                         node.type == BrowserNode::Type::SketchFolder || // mitcad#7754
                         node.type == BrowserNode::Type::ConstructionFolder ||
                         node.type == BrowserNode::Type::SelectionSet || // mitcad#2192
                         node.type == BrowserNode::Type::PointCloud ||   // mitcad#2240
                         node.type == BrowserNode::Type::ExplodeView ||  // mitcad#2113
                         node.type == BrowserNode::Type::ConstructionSet || // mitcad#2514
                         node.type == BrowserNode::Type::Position ||        // mitcad#3705
                         node.type == BrowserNode::Type::DisplayState ||    // mitcad#5530
                         node.type == BrowserNode::Type::Annotation || // mitcad#8137
                         node.type == BrowserNode::Type::PageFolder || node.type == BrowserNode::Type::Page ||
                         node.type == BrowserNode::Type::NamedPlace ||
                         (node.type == BrowserNode::Type::NamedView &&
                          node.uid.startsWith(QStringLiteral("named:")));
  if (renamable) {
    item->setFlags(item->flags() | Qt::ItemIsEditable);
    // What the rename editor starts with (mitcad#2692, BrowserDelegate::setEditorData).
    if (!stored.editName.isEmpty()) {
      item->setData(kName, kEditNameRole, stored.editName);
    }
    // Rename's fx on a component's or a body's row (mitcad#3861): the
    // row's name formula, if it has one.
    const QString formulaKey = node.type == BrowserNode::Type::Component ? QStringLiteral("component:") + node.uid
                               : node.type == BrowserNode::Type::Body    ? QStringLiteral("body:") + node.uid
                                                                         : QString();
    if (const auto found = m_nameFormulas.constFind(formulaKey); found != m_nameFormulas.cend()) {
      item->setData(kName, kNameFormulaRole, found.value());
    }
  }
  m_nodes.insert(item, stored);
  const QString key = keyOf(node);
  const bool open = node.type == BrowserNode::Type::Component || node.type == BrowserNode::Type::Bodies ||
                    node.type == BrowserNode::Type::Sketches ||
                    node.type == BrowserNode::Type::Construction || node.type == BrowserNode::Type::Analyses ||
                    node.type == BrowserNode::Type::Joints || node.type == BrowserNode::Type::MotionStudies ||
                    node.type == BrowserNode::Type::ContactSets || node.type == BrowserNode::Type::MotionLinks ||
                    node.type == BrowserNode::Type::Drawings ||
                    node.type == BrowserNode::Type::PageFolder || // mitcad#8137
                    node.type == BrowserNode::Type::ImageReferences || node.type == BrowserNode::Type::Features ||
                    node.type == BrowserNode::Type::CamFolder || node.type == BrowserNode::Type::CamSetup ||
                    node.type == BrowserNode::Type::CamPattern || // PT2: its operations in sight
                    node.type == BrowserNode::Type::SelectionSets || node.type == BrowserNode::Type::PointClouds ||
                    node.type == BrowserNode::Type::Decals || node.type == BrowserNode::Type::ExplodeViews ||
                    node.type == BrowserNode::Type::ConstructionSet || // mitcad#2514: its new items in sight
                    node.type == BrowserNode::Type::SimulationStudies ||
                    node.type == BrowserNode::Type::SimulationStudy ||
                    node.type == BrowserNode::Type::ComponentVariants || // mitcad#2691: its occurrences' values
                    node.type == BrowserNode::Type::Positions ||         // mitcad#3705
                    node.type == BrowserNode::Type::PurchasedItems ||    // mitcad#5005
                    node.type == BrowserNode::Type::DisplayStates;       // mitcad#5530
  openRow(item, m_expanded.value(key, open));
  return item;
}

void BrowserPanel::openRow(QTreeWidgetItem* item, bool open) {
  if (m_beside != nullptr) {
    m_openBeside.insert(item, open); // no tree yet that could open it
  } else {
    item->setExpanded(open);
  }
}

// The Notebook of a component (mitcad#8137): the root's begins with Open
// To-dos and the Design Instructions; then the page folders, each with its
// own folders and pages, the pages in none, and the Named Places.
void BrowserPanel::addNotebookRows(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot,
                                   const QString& component, const QString& occurrence, bool shown) {
  const QJsonObject& notebook = snapshot.notebook;
  BrowserNode folder;
  folder.type = BrowserNode::Type::Notebook;
  folder.occurrence = occurrence;
  folder.component = component;
  folder.name = tr("Notebook");
  folder.hasEye = true;
  folder.visible = notebookPinsShown(notebook, component);
  const int pages = static_cast<int>(notebookPagesOf(notebook, component).size());
  QTreeWidgetItem* book = addRow(parent, folder, QStringLiteral("notebook"), tr("%n page(s)", nullptr, pages));
  // Folded until it has something of the user's own.
  openRow(book, m_expanded.value(keyOf(folder), pages > 0));
  if (!folder.visible || !shown) {
    setNameRole(book, ColorRole::TextHidden);
  }
  BrowserNode row;
  row.occurrence = occurrence;
  row.component = component;
  if (occurrence.isEmpty()) {
    const int open = openTodoCount(notebook);
    const int check = todosToCheck(notebook);
    row.type = BrowserNode::Type::OpenTodos;
    row.name = tr("Open To-dos");
    addRow(book, row, QStringLiteral("todos"),
           tr("%1, %2").arg(tr("%n open", nullptr, open), tr("%n to check", nullptr, check)));
    row.type = BrowserNode::Type::InstructionsPage;
    row.name = tr("Design Instructions");
    addRow(book, row, QStringLiteral("notebook-page"), tr("How AI assistants should work in this design"));
  }
  const std::function<void(QTreeWidgetItem*, const QString&)> fill = [&](QTreeWidgetItem* into, const QString& path) {
    for (const QString& inside : notebookFoldersIn(notebook, component, path)) {
      BrowserNode node = row;
      node.type = BrowserNode::Type::PageFolder;
      node.uid = inside;
      node.name = inside.section(QLatin1Char('/'), -1);
      fill(addRow(into, node, QStringLiteral("folder")), inside);
    }
    for (const QJsonValue& value : notebookPagesOf(notebook, component, path)) {
      const QJsonObject page = value.toObject();
      BrowserNode node = row;
      node.type = BrowserNode::Type::Page;
      node.uid = page.value(QStringLiteral("id")).toString();
      node.name = page.value(QStringLiteral("name")).toString();
      node.folder = path;
      QStringList about{node.name};
      if (const int open = page.value(QStringLiteral("open")).toInt(); open > 0) {
        about << tr("%n open to-do(s)", nullptr, open);
      }
      if (const int check = page.value(QStringLiteral("to_check")).toInt(); check > 0) {
        about << tr("%n to-do(s) to check", nullptr, check);
      }
      if (page.value(QStringLiteral("pin")).toObject().value(QStringLiteral("lost")).toBool()) {
        about << tr("its pin's place is gone");
      }
      addRow(into, node, QStringLiteral("notebook-page"), about.join(QStringLiteral(", ")));
    }
  };
  fill(book, QStringLiteral(""));
  const QJsonArray places = namedPlacesOf(notebook, component);
  if (!places.isEmpty()) {
    BrowserNode node = row;
    node.type = BrowserNode::Type::NamedPlaces;
    node.name = tr("Named Places");
    QTreeWidgetItem* list = addRow(book, node, QStringLiteral("folder"));
    for (const QJsonValue& value : places) {
      const QJsonObject place = value.toObject();
      BrowserNode named = row;
      named.type = BrowserNode::Type::NamedPlace;
      named.uid = place.value(QStringLiteral("id")).toString();
      named.name = place.value(QStringLiteral("name")).toString();
      named.hasEye = true;
      named.visible = place.value(QStringLiteral("visible")).toBool(true);
      const bool lost = place.value(QStringLiteral("lost")).toBool();
      QTreeWidgetItem* item = addRow(list, named, QStringLiteral("named-place"),
                                     lost ? tr("%1: its place is no longer in the design").arg(named.name) : named.name);
      if (lost) {
        item->setIcon(kName, QIcon(new LinkedIconEngine(item->icon(kName), noticeIcon(NoticeLevel::Warning))));
      }
      if (!named.visible || !shown) {
        setNameRole(item, ColorRole::TextHidden);
      }
    }
  }
}

void BrowserPanel::addComponentRows(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot,
                                    const QString& component, const QString& occurrence,
                                    bool shown, const SketchUses& uses, const QString& envelope) {
  const auto gray = [](QTreeWidgetItem* item, bool visible) {
    if (!visible) {
      setNameRole(item, ColorRole::TextHidden);
    }
  };
  const DocumentSnapshot::Component* def = snapshot.component(component);
  BrowserNode folder;
  folder.occurrence = occurrence;
  folder.component = component;
  folder.hasEye = true;

  // Construction sets (mitcad#2514): the set each item of the component
  // that is in one is in, by its uid (a sketch's, a construction
  // feature's, a body's). Their rows leave their usual folders for their
  // sets' rows. An occurrence shown as its envelope lists only that body.
  const QJsonArray sets = envelope.isEmpty() ? snapshot.constructionSetsOf(component) : QJsonArray{};
  QHash<QString, QString> setOf;
  for (const QJsonValue& value : sets) {
    const QJsonObject set = value.toObject();
    const QString name = set.value(QStringLiteral("name")).toString();
    for (const QJsonValue& member : set.value(QStringLiteral("members")).toArray()) {
      const QJsonObject m = member.toObject();
      setOf.insert(m.contains(QStringLiteral("body")) ? m.value(QStringLiteral("body")).toString()
                                                      : m.value(QStringLiteral("feature")).toString(),
                   name);
    }
  }
  // The Bodies folder's eye is its own (mitcad#1771): off, it hides every
  // body of the component, their own light bulbs (and Show When
  // conditions, mitcad#863) as they are, also those listed in a
  // construction set; on, each body follows its own.
  const bool bodiesOn = snapshot.folderShown(component, DocumentSnapshot::Folder::Bodies);
  // A body's row, in the Bodies folder, a folder of it or a construction
  // set.
  const auto addBodyRow = [&](QTreeWidgetItem* into, const QString& uid) {
    const DocumentSnapshot::Body body = snapshot.bodies.value(uid);
    BrowserNode node;
    node.type = BrowserNode::Type::Body;
    node.uid = uid;
    node.occurrence = occurrence;
    node.component = component;
    node.name = uid == envelope ? tr("Envelope") : (body.name.isEmpty() ? uid : body.name);
    node.visible = body.visible;
    node.hasEye = true;
    node.transparent = body.transparent;
    node.folder = body.folder; // mitcad#2103: dragged out of it
    node.constructionSet = setOf.value(uid); // mitcad#2514
    node.mesh = body.mesh;
    node.boardShape = snapshot.boardShape(uid);
    // Left out by Isolate (mitcad#1700): its eye off, its name greyed.
    node.isolatedOut = !DocumentSnapshot::isolationShows(snapshot.isolation, uid, occurrence);
    // Isolated itself, by its uid in this occurrence (mitcad#3604): the
    // isolated marker; not a body shown through an isolated occurrence.
    node.isolatedTarget = DocumentSnapshot::isolationTargetsBody(snapshot.isolation, uid, occurrence);
    // Its folder hidden (mitcad#1771): greyed, its own eye as it is.
    const bool drawn = shown && bodiesOn && body.visible && !node.isolatedOut;
    const QString feature = uid.section(QLatin1Char('.'), 0, 0);
    const DocumentSnapshot::Feature* made = snapshot.feature(feature);
    // In words (mitcad#1741): the body's uid is for agents and logs.
    // A surface or mesh body says so (mitcad#4534), as its icon shows it.
    QString tip;
    if (body.isMesh()) {
      tip = made != nullptr ? tr("%1, a mesh body, made by %2").arg(node.name, made->name)
                            : tr("%1, a mesh body").arg(node.name);
    } else if (body.isSurface()) {
      tip = made != nullptr ? tr("%1, a surface body, made by %2").arg(node.name, made->name)
                            : tr("%1, a surface body").arg(node.name);
    } else {
      tip = made != nullptr ? tr("%1, made by %2").arg(node.name, made->name) : node.name;
    }
    // The face that lies on the print bed (mitcad#731).
    if (!body.printBedFace.isEmpty()) {
      tip += QLatin1Char('\n') + tr("Print bed face: %1").arg(printBedText(snapshot, body));
    } else if (!body.printDown.isEmpty()) {
      // Its print orientation as a direction (mitcad#2910).
      tip += QLatin1Char('\n') + (body.printBedError.isEmpty()
                                      ? tr("Printed with a chosen side down")
                                      : tr("Print orientation: %1").arg(printBedText(snapshot, body)));
    }
    // Its wood grain along a direction of its own (mitcad#4366).
    if (body.ownGrain) {
      tip += QLatin1Char('\n') + tr("Grain along a chosen direction");
    }
    // The shape of a board that Bend Board bent, also where its badge has
    // no room.
    if (!node.boardShape.isEmpty()) {
      tip += QLatin1Char('\n') + tr("Board: %1").arg(browserBoardText(node.boardShape));
    }
    // Sheet metal until a feature took that away: which and why, as a sheet
    // feature on it is refused (mitcad#7363).
    const QString lostSheet = snapshot.sheet(uid).value(QStringLiteral("reason")).toString();
    if (!lostSheet.isEmpty()) {
      tip += QLatin1Char('\n') + noticeLevelText(NoticeLevel::Warning, modelMessage(lostSheet));
    }
    // A solid's cube, a surface body's sheet or a mesh body's triangles
    // (mitcad#4534).
    QTreeWidgetItem* row = addRow(into, node, body.icon(), tip);
    markLostSheet(row, !lostSheet.isEmpty());
    gray(row, drawn);
    // Bindings (mitcad#809).
    if (body.bound()) {
      QStringList lines;
      if (!body.appearanceExpr.isEmpty()) {
        lines << tr("Appearance = %1").arg(body.appearanceExpr);
      }
      if (!body.materialExpr.isEmpty()) {
        lines << tr("Material = %1").arg(body.materialExpr);
      }
      if (!body.visibleWhen.isEmpty()) {
        lines << tr("Shown when %1").arg(body.visibleWhen);
      }
      for (auto face = body.faceAppearanceExprs.begin(); face != body.faceAppearanceExprs.end(); ++face) {
        lines << tr("Appearance of face %1 = %2").arg(face.key(), face.value().toString());
      }
      const int count = static_cast<int>(lines.size()); // one line per bound property
      lines << body.warnings;
      markBound(row, m_nodes.value(row).path, lines, count);
    }
    // Its light bulb follows the condition (mitcad#863).
    if (!body.visibleWhen.isEmpty()) {
      markConditionBulb(row, m_nodes.value(row).path, body.visible,
                        conditionBulbTip(node.name, body.visible, body.visibleWhen,
                                         snapshot.conditionParts(body.visibleWhen)),
                        true);
    }
    addSheetRows(row, snapshot, node, drawn);
    addInfillRows(row, snapshot, node, drawn);
  };
  // View › Show greys a hidden kind's rows, their light bulbs as they are
  // (mitcad#1287; each kind apart and in this occurrence, mitcad#5530); so
  // does its folder's own eye (mitcad#1771), also for the rows listed in a
  // construction set (kindHidden).
  // The component's own origin (mitcad#3322): an Origin folder with its
  // point, axes and planes, first under each of its occurrences' rows,
  // whose rows pick that component's origin at that occurrence. The view
  // draws a component's origin while the component is active, at its
  // first occurrence (the root's Origin folder's light bulb and View ›
  // Show › Origins on), and, by the folder's own eye (mitcad#6001, off by
  // default, display state the design keeps), pale where this occurrence
  // places it while the component is not active; greyed otherwise.
  if (!occurrence.isEmpty()) {
    BrowserNode originFolder;
    originFolder.type = BrowserNode::Type::Origin;
    originFolder.component = component;
    originFolder.occurrence = occurrence;
    originFolder.name = tr("Origin");
    originFolder.hasEye = true;
    originFolder.visible = snapshot.occurrenceOrigins.contains(occurrence);
    const QString owner = snapshot.componentName(component);
    QTreeWidgetItem* originRow =
        addRow(parent, originFolder, QStringLiteral("origin"), tr("The origin of %1").arg(owner));
    const bool drawn =
        (component_origin::drawnFor(snapshot, component, occurrence) && m_originShown && snapshot.showOrigins) ||
        component_origin::drawnByEye(snapshot, component, occurrence);
    gray(originRow, drawn);
    for (const OriginDatum& datum : kOriginDatums) {
      BrowserNode row;
      row.type = BrowserNode::Type::OriginDatum;
      row.component = component;
      row.occurrence = occurrence;
      row.uid = QString::fromLatin1(datum.uid);
      row.name = originDatumName(datum);
      gray(addRow(originRow, row, QString::fromLatin1(datum.icon), tr("%1 of %2's origin").arg(row.name, owner)),
           drawn);
    }
  }

  // The sets' rows, before the Bodies folder, in the order they were made:
  // each with its items' own rows in the order they joined it; the active
  // set's name in bold.
  QStringList loggedSets;
  for (const QJsonValue& value : sets) {
    const QJsonObject set = value.toObject();
    BrowserNode node;
    node.type = BrowserNode::Type::ConstructionSet;
    node.uid = set.value(QStringLiteral("name")).toString();
    node.name = node.uid;
    node.occurrence = occurrence;
    node.component = component;
    node.active = set.value(QStringLiteral("active")).toBool();
    const QJsonArray members = set.value(QStringLiteral("members")).toArray();
    const QString tip =
        node.active
            ? tr("%1: the active construction set. New sketches, construction geometry and surfaces go here.")
                  .arg(node.name)
            : tr("%1: %n item(s)", nullptr, static_cast<int>(members.size())).arg(node.name);
    QTreeWidgetItem* row = addRow(parent, node, QStringLiteral("construction-set"), tip);
    if (node.active) {
      QFont font = row->font(kName);
      font.setBold(true);
      row->setFont(kName, font);
    }
    gray(row, shown);
    QStringList names;
    for (const QJsonValue& member : members) {
      const QJsonObject m = member.toObject();
      if (m.contains(QStringLiteral("body"))) {
        const QString uid = m.value(QStringLiteral("body")).toString();
        if (def != nullptr && def->bodies.contains(uid)) {
          addBodyRow(row, uid);
          names << m.value(QStringLiteral("name")).toString();
        }
        continue;
      }
      const DocumentSnapshot::Feature* feature = snapshot.feature(m.value(QStringLiteral("feature")).toString());
      if (feature == nullptr || feature->component != component || !feature->isActive()) {
        continue;
      }
      const bool sketch = feature->isAnySketch();
      QTreeWidgetItem* itemRow = addSketchRow(row, snapshot, *feature, occurrence, component, sketch, shown,
                                              !snapshot.kindHidden(*feature, occurrence));
      m_nodes[itemRow].constructionSet = node.uid;
      if (sketch) {
        addFeatureRows(itemRow, snapshot, *feature, occurrence, shown, uses);
      }
      names << feature->name;
    }
    loggedSets << QStringLiteral("%1 [%2%3]").arg(node.name, node.active ? QStringLiteral("active: ") : QString(),
                                                  names.join(QStringLiteral(", ")));
  }
  // For UI tests: a component's sets, which is active and what each lists,
  // when they change.
  const QString setsLine = loggedSets.isEmpty() ? QString()
                                                : QStringLiteral("Browser Construction Sets of %1: %2")
                                                      .arg(def != nullptr && !def->name.isEmpty() ? def->name : component,
                                                           loggedSets.join(QStringLiteral(", ")));
  if (setsLine != m_loggedConstructionSets.value(component)) {
    m_loggedConstructionSets.insert(component, setsLine);
    if (!setsLine.isEmpty()) {
      qDebug().noquote() << setsLine;
    }
  }

  // Bodies: those in no construction set (an envelope occurrence's: its
  // envelope body only).
  const QStringList bodyIds = !envelope.isEmpty() ? QStringList{envelope}
                                                : (def != nullptr ? def->bodies : QStringList{});
  QStringList looseBodies;
  bool bodiesHeld = false;
  for (const QString& uid : bodyIds) {
    if (setOf.contains(uid)) {
      bodiesHeld = true;
    } else {
      looseBodies << uid;
    }
  }
  // Every body in a set: the folder stays while its eye is off, so that it
  // can be turned on again.
  if (!looseBodies.isEmpty() || (bodiesHeld && !bodiesOn)) {
    folder.type = BrowserNode::Type::Bodies;
    folder.name = tr("Bodies");
    // Greyed while the view shows none of its bodies.
    const bool folderOn = bodiesOn;
    // Isolate (mitcad#1700): the folder is left out when the isolation
    // leaves out every body in it.
    bool anyIsolated = false;
    bool anyShown = false;
    for (const QString& uid : bodyIds) {
      const DocumentSnapshot::Body body = snapshot.bodies.value(uid);
      const bool isolated = DocumentSnapshot::isolationShows(snapshot.isolation, uid, occurrence);
      anyIsolated = anyIsolated || isolated;
      anyShown = anyShown || (body.visible && isolated);
    }
    folder.visible = folderOn;
    folder.isolatedOut = !anyIsolated;
    QTreeWidgetItem* bodies = addRow(parent, folder, QStringLiteral("folder"));
    folder.isolatedOut = false; // the other folders follow no isolation
    gray(bodies, shown && anyShown && folderOn);
    // The folders of the Bodies folder (mitcad#1802: an imported design's),
    // in the order their first bodies come or the one given to them
    // (mitcad#8211), each before the bodies in no folder; its eye shows
    // whether a body in it is shown and shows or hides them all.
    QHash<QString, QTreeWidgetItem*> bodyFolders;
    QStringList bodyFolderNames;
    for (const QString& uid : std::as_const(looseBodies)) {
      const QString name = snapshot.bodies.value(uid).folder;
      if (!name.isEmpty() && !bodyFolderNames.contains(name)) {
        bodyFolderNames << name;
      }
    }
    bodyFolderNames = browser_order::orderedFolders(
        bodyFolderNames, snapshot.folderOrderOf(component, QStringLiteral("bodies")));
    for (const QString& folderName : std::as_const(bodyFolderNames)) {
      BrowserNode bodyFolder;
      bodyFolder.type = BrowserNode::Type::BodyFolder;
      bodyFolder.uid = folderName;
      bodyFolder.name = folderName;
      bodyFolder.occurrence = occurrence;
      bodyFolder.component = component;
      bodyFolder.hasEye = true;
      bool inShown = false;
      bool inIsolated = false;
      for (const QString& other : bodyIds) {
        const DocumentSnapshot::Body b = snapshot.bodies.value(other);
        if (b.folder == folderName) {
          inShown = inShown || b.visible;
          inIsolated = inIsolated || DocumentSnapshot::isolationShows(snapshot.isolation, other, occurrence);
        }
      }
      bodyFolder.visible = inShown;
      bodyFolder.isolatedOut = !inIsolated;
      QTreeWidgetItem* row = addRow(bodies, bodyFolder, QStringLiteral("folder"));
      gray(row, shown && folderOn && inShown && inIsolated);
      bodyFolders.insert(folderName, row);
    }
    for (const QString& uid : std::as_const(looseBodies)) {
      addBodyRow(bodyFolders.value(snapshot.bodies.value(uid).folder, bodies), uid);
    }
  }
  if (!envelope.isEmpty()) {
    return;
  }

  // The features with the sketches they use (mitcad#1699), while Show used
  // sketches under their features is on; those sketches leave the Sketches
  // folder.
  const QHash<QString, int> users = m_consumeSketches ? sketchUsers(snapshot, component) : QHash<QString, int>();
  if (m_consumeSketches) {
    addFeaturesFolder(parent, snapshot, component, occurrence, shown, uses, users);
  }

  // Sketches and construction geometry: features of the component before
  // the marker, but those in a construction set (mitcad#2514).
  const QVector<const DocumentSnapshot::Feature*> own = snapshot.featuresOf(component);
  for (const bool sketches : {true, false}) {
    QVector<const DocumentSnapshot::Feature*> features;
    bool held = false;
    for (const DocumentSnapshot::Feature* feature : own) {
      if (feature->isActive() &&
          (sketches ? feature->isAnySketch() && !users.contains(feature->uid) : feature->isConstruction())) {
        if (setOf.contains(feature->uid)) {
          held = true;
        } else {
          features.append(feature);
        }
      }
    }
    // The folder's eye is its own (mitcad#1771): off, it hides everything
    // of its kind, the rows' own light bulbs as they are.
    const bool folderOn = snapshot.folderShown(
        component, sketches ? DocumentSnapshot::Folder::Sketches : DocumentSnapshot::Folder::Construction);
    // Everything in sets: the folder stays while its eye is off, so that
    // it can be turned on again.
    if (features.isEmpty() && !(held && !folderOn)) {
      continue;
    }
    folder.type = sketches ? BrowserNode::Type::Sketches : BrowserNode::Type::Construction;
    folder.name = sketches ? tr("Sketches") : tr("Construction");
    folder.visible = folderOn;
    bool anyShown = false;
    for (const DocumentSnapshot::Feature* feature : features) {
      anyShown = anyShown || snapshot.isShown(feature->uid);
    }
    QTreeWidgetItem* rows = addRow(parent, folder, QStringLiteral("folder"));
    // View › Show greys a hidden kind's folder and rows, their light bulbs
    // as they are (mitcad#1287); so does the folder's own eye. The folder
    // while every kind of it is hidden here, each row by its own kind
    // (mitcad#5530).
    const bool kindShown =
        snapshot.kindShownAt(sketches ? QStringLiteral("sketches") : QStringLiteral("construction"), occurrence) &&
        folderOn;
    gray(rows, shown && anyShown && kindShown);
    // The folders in it (mitcad#7754), in the order their first rows come
    // or the one given to them (mitcad#8211), each before the rows in no
    // folder; its eye shows whether something in it is shown and shows or
    // hides it all.
    QHash<QString, QTreeWidgetItem*> featureFolders;
    QStringList featureFolderNames;
    for (const DocumentSnapshot::Feature* feature : std::as_const(features)) {
      if (!feature->folder.isEmpty() && !featureFolderNames.contains(feature->folder)) {
        featureFolderNames << feature->folder;
      }
    }
    featureFolderNames = browser_order::orderedFolders(
        featureFolderNames,
        snapshot.folderOrderOf(component, sketches ? QStringLiteral("sketches") : QStringLiteral("construction")));
    for (const QString& folderName : std::as_const(featureFolderNames)) {
      BrowserNode featureFolder;
      featureFolder.type = sketches ? BrowserNode::Type::SketchFolder : BrowserNode::Type::ConstructionFolder;
      featureFolder.uid = folderName;
      featureFolder.name = folderName;
      featureFolder.occurrence = occurrence;
      featureFolder.component = component;
      featureFolder.hasEye = true;
      featureFolder.visible =
          std::any_of(features.cbegin(), features.cend(), [&](const DocumentSnapshot::Feature* other) {
            return other->folder == folderName && snapshot.isShown(other->uid);
          });
      QTreeWidgetItem* row = addRow(rows, featureFolder, QStringLiteral("folder"));
      gray(row, shown && featureFolder.visible && kindShown);
      featureFolders.insert(folderName, row);
    }
    for (const DocumentSnapshot::Feature* feature : features) {
      QTreeWidgetItem* row =
          addSketchRow(featureFolders.value(feature->folder, rows), snapshot, *feature, occurrence, component,
                       sketches, shown, !snapshot.kindHidden(*feature, occurrence));
      if (sketches) {
        addFeatureRows(row, snapshot, *feature, occurrence, shown, uses);
      }
    }
  }

  // Exploded views (mitcad#2113): the component's; a double-click shows the
  // design exploded by one (the row in bold while it is), or assembled.
  const QJsonArray explodeViews = snapshot.explodeViewsOf(component);
  if (!explodeViews.isEmpty()) {
    BrowserNode explodeFolder;
    explodeFolder.type = BrowserNode::Type::ExplodeViews;
    explodeFolder.occurrence = occurrence;
    explodeFolder.component = component;
    explodeFolder.name = tr("Exploded Views");
    QTreeWidgetItem* explodeRows = addRow(parent, explodeFolder, QStringLiteral("folder"));
    gray(explodeRows, shown);
    QStringList logged;
    for (const QJsonValue& value : explodeViews) {
      const QJsonObject view = value.toObject();
      BrowserNode node;
      node.type = BrowserNode::Type::ExplodeView;
      node.uid = view.value(QStringLiteral("name")).toString();
      node.occurrence = occurrence;
      node.component = component;
      node.name = node.uid;
      const int steps = static_cast<int>(view.value(QStringLiteral("steps")).toArray().size());
      const bool active = !m_shownExplodeView.isEmpty() && m_shownExplodeView == node.uid;
      QTreeWidgetItem* row =
          addRow(explodeRows, node, QStringLiteral("explode-view"),
                 active ? tr("%1: %n step(s), shown exploded", nullptr, steps).arg(node.name)
                        : tr("%1: %n step(s)", nullptr, steps).arg(node.name));
      if (active) {
        QFont font = row->font(kName);
        font.setBold(true);
        row->setFont(kName, font);
      }
      gray(row, shown);
      logged << QStringLiteral("%1 [%2 steps%3]").arg(node.name).arg(steps).arg(active ? QStringLiteral(", shown")
                                                                                         : QString());
    }
    // For UI tests: the views and which is shown, when they change.
    const QString line = QStringLiteral("Browser Exploded Views: %1").arg(logged.join(QStringLiteral(", ")));
    if (line != m_loggedExplodeViews) {
      m_loggedExplodeViews = line;
      qDebug().noquote() << line;
    }
  }

  // Drawings (mitcad#707): the component's, of it in its own coordinates;
  // a double-click opens one over the view.
  const QJsonArray drawings = snapshot.drawingsOf(component);
  if (!drawings.isEmpty()) {
    BrowserNode drawingsFolder;
    drawingsFolder.type = BrowserNode::Type::Drawings;
    drawingsFolder.occurrence = occurrence;
    drawingsFolder.component = component;
    drawingsFolder.name = tr("Drawings");
    QTreeWidgetItem* drawingRows = addRow(parent, drawingsFolder, QStringLiteral("folder"));
    gray(drawingRows, shown);
    for (const QJsonValue& value : drawings) {
      const QJsonObject drawing = value.toObject();
      BrowserNode node;
      node.type = BrowserNode::Type::Drawing;
      node.uid = drawing.value(QStringLiteral("drawing")).toString();
      node.occurrence = occurrence;
      node.component = component;
      node.name = drawing.value(QStringLiteral("name")).toString();
      const qsizetype sheets = drawing.value(QStringLiteral("sheets")).toArray().size();
      QTreeWidgetItem* row = addRow(drawingRows, node, QStringLiteral("drawing"),
                                    tr("%1: %n sheet(s)", nullptr, static_cast<int>(sheets)).arg(node.name));
      gray(row, shown);
    }
  }

  // The component's Notebook (mitcad#8137); the root's is among the root's
  // own rows (addRows).
  if (!occurrence.isEmpty() && envelope.isEmpty() && hasNotebook(snapshot.notebook, component, false)) {
    addNotebookRows(parent, snapshot, component, occurrence, shown);
  }

  // Joints (mitcad#55): the component's joints, as-built joints, joint
  // origins (datums, with light bulbs) and rigid groups before the marker;
  // the folder's tooltip has the component's degrees of freedom.
  QVector<const DocumentSnapshot::Feature*> joints;
  for (const DocumentSnapshot::Feature* feature : own) {
    if (feature->isActive() && feature->isJoint()) {
      joints.append(feature);
    }
  }
  if (joints.isEmpty()) {
    return;
  }
  BrowserNode jointsFolder;
  jointsFolder.type = BrowserNode::Type::Joints;
  jointsFolder.occurrence = occurrence;
  jointsFolder.component = component;
  jointsFolder.name = tr("Joints");
  // Its eye draws every joint in it in the view (mitcad#4351), off until
  // turned on; only a folder with a joint or an as-built joint has one.
  const bool jointsFolderShown = snapshot.folderShown(component, DocumentSnapshot::Folder::Joints);
  jointsFolder.hasEye = std::any_of(joints.cbegin(), joints.cend(), [](const DocumentSnapshot::Feature* feature) {
    return DocumentSnapshot::hasJointEye(*feature);
  });
  jointsFolder.visible = jointsFolderShown;
  const QJsonObject dof = snapshot.jointDof(component);
  QString folderTip;
  if (!dof.isEmpty()) {
    folderTip = tr("%n degree(s) of freedom", nullptr, dof.value(QStringLiteral("total")).toInt());
    if (dof.value(QStringLiteral("overconstrained")).toBool()) {
      folderTip += tr(", conflicting joints");
    }
  }
  QTreeWidgetItem* jointRows = addRow(parent, jointsFolder, QStringLiteral("folder"), folderTip);
  gray(jointRows, shown);
  if (jointsFolder.hasEye) {
    jointRows->setData(kName, kEyeTipRole,
                       jointsFolderShown ? tr("Hide the joints in the view") : tr("Show every joint in the view"));
  }
  for (const DocumentSnapshot::Feature* feature : joints) {
    BrowserNode node;
    const bool origin = feature->type == QStringLiteral("joint_origin");
    node.type = origin ? BrowserNode::Type::Datum : BrowserNode::Type::Joint;
    node.uid = feature->uid;
    node.occurrence = occurrence;
    node.component = component;
    node.featureType = feature->type;
    node.name = feature->name;
    // A joint origin's eye is off too while its component's origins are
    // hidden for it alone (mitcad#3997: a library component's mount
    // frames); turned on, it shows them (BrowserController::toggleVisibility).
    // A joint's or an as-built joint's eye (mitcad#4351): on while the view
    // draws its frames, by its own eye or its folder's; the row is not
    // grayed while it is off, as the joint is no geometry hidden.
    const bool jointEye = DocumentSnapshot::hasJointEye(*feature);
    node.visible = origin     ? snapshot.isShown(feature->uid) &&
                                snapshot.folderShown(component, DocumentSnapshot::Folder::Origins)
                   : jointEye ? snapshot.jointDrawn(*feature)
                              : true;
    node.hasEye = origin || jointEye;
    const bool failed = feature->status == QStringLiteral("error");
    QTreeWidgetItem* row = addRow(jointRows, node, featureIcon(feature->type),
                                  failed ? feature->noticeLine()
                                         : jointTooltip(snapshot, *feature));
    if (!markLevel(row, *feature)) {
      gray(row, shown && (node.visible || jointEye) && !snapshot.kindHidden(*feature, occurrence)); // View › Show (mitcad#1287)
    }
    if (jointEye) {
      // Drawn by the folder's eye alone: a click hides it, the others stay.
      const bool byFolder = jointsFolderShown && !snapshot.shownJoints.contains(feature->uid);
      row->setData(kName, kEyeTipRole,
                   byFolder ? tr("Shown with the Joints folder: click to hide this joint only")
                   : node.visible ? tr("Hide the joint in the view")
                                  : tr("Show the joint in the view"));
    }
    // A constraint set's rows nested under it (mitcad#148).
    if (feature->type == QStringLiteral("constraint_set")) {
      addConstraintRows(snapshot, *feature, row, shown && !failed);
    }
  }

  // Motion links (mitcad#466): the component's links before the marker,
  // in a folder of their own beside the joints.
  QVector<const DocumentSnapshot::Feature*> links;
  for (const DocumentSnapshot::Feature* feature : own) {
    if (feature->isActive() && feature->isMotionLink()) {
      links.append(feature);
    }
  }
  if (links.isEmpty()) {
    return;
  }
  BrowserNode linksFolder;
  linksFolder.type = BrowserNode::Type::MotionLinks;
  linksFolder.occurrence = occurrence;
  linksFolder.component = component;
  linksFolder.name = tr("Motion Links");
  QTreeWidgetItem* linkRows = addRow(parent, linksFolder, QStringLiteral("folder"));
  gray(linkRows, shown);
  for (const DocumentSnapshot::Feature* feature : links) {
    BrowserNode node;
    node.type = BrowserNode::Type::Joint;
    node.uid = feature->uid;
    node.occurrence = occurrence;
    node.component = component;
    node.featureType = feature->type;
    node.name = feature->name;
    const bool failed = feature->status == QStringLiteral("error");
    QTreeWidgetItem* row = addRow(linkRows, node, featureIcon(feature->type),
                                  failed ? QStringLiteral("%1: %2").arg(feature->name, feature->error)
                                         : jointTooltip(snapshot, *feature));
    if (!markLevel(row, *feature)) {
      gray(row, shown);
    }
  }
}

namespace {

// A feature the Features folder lists (mitcad#1699): one without rows of its
// own (sketches, construction geometry, joints and motion links have theirs).
bool listedAsFeature(const DocumentSnapshot::Feature& feature) {
  return !feature.isAnySketch() && !feature.isConstruction() && !feature.isJoint() && !feature.isMotionLink();
}

} // namespace

void BrowserPanel::setConsumeSketches(bool on) {
  if (on == m_consumeSketches) {
    return;
  }
  m_consumeSketches = on;
  qDebug().noquote() << QStringLiteral("Browser used sketches under their features: %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
}

QHash<QString, int> BrowserPanel::sketchUsers(const DocumentSnapshot& snapshot, const QString& component) {
  QHash<QString, int> users;
  const QVector<const DocumentSnapshot::Feature*> own = snapshot.featuresOf(component);
  for (const DocumentSnapshot::Feature* feature : own) {
    if (!listedAsFeature(*feature)) {
      continue;
    }
    QSet<QString> counted; // a sketch it uses twice (a profile and a path) counts once
    for (const QString& uid : feature->sketches) {
      if (counted.contains(uid)) {
        continue;
      }
      counted.insert(uid);
      const DocumentSnapshot::Feature* sketch = snapshot.feature(uid);
      if (sketch != nullptr && sketch->component == component && sketch->isAnySketch() && sketch->isActive()) {
        ++users[uid];
      }
    }
  }
  return users;
}

QTreeWidgetItem* BrowserPanel::addSketchRow(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot,
                                            const DocumentSnapshot::Feature& feature, const QString& occurrence,
                                            const QString& component, bool sketch, bool shown, bool kindShown,
                                            const QString& under, int users) {
  BrowserNode node;
  node.type = sketch ? BrowserNode::Type::Sketch : BrowserNode::Type::Datum;
  node.uid = feature.uid;
  node.occurrence = occurrence;
  node.component = component;
  node.featureType = feature.type;
  node.feature = under;
  node.name = feature.name;
  node.folder = feature.folder; // mitcad#7754: dragged out of it
  node.visible = snapshot.isShown(feature.uid);
  node.hasEye = true;
  const bool failed = feature.status == QStringLiteral("error");
  // A sketch's degrees of freedom (P9): a fully constrained one has a
  // lock on its icon; the tooltip tells how many remain.
  QString icon = featureIcon(feature.type);
  QString tip = failed ? QStringLiteral("%1: %2").arg(feature.name, feature.error) : QString();
  if (sketch && !failed && feature.dof >= 0) {
    // A 3D sketch's own lock (mitcad#1544), on the sketch features' violet
    // sheet (mitcad#2785, mitcad#2869).
    const QString locked = feature.isSpatialSketch() ? QStringLiteral("sketch-3d-feature-locked")
                                                     : QStringLiteral("sketch-feature-locked");
    icon = feature.dof == 0 ? locked : icon;
    tip = feature.dof == 0 ? tr("%1: fully constrained").arg(feature.name)
                           : tr("%1: %n degree(s) of freedom", nullptr, feature.dof).arg(feature.name);
  }
  QTreeWidgetItem* row = addRow(parent, node, icon, tip);
  if (!markLevel(row, feature) && !(shown && node.visible && kindShown)) {
    setNameRole(row, ColorRole::TextHidden);
  }
  // Shared by several features, under each of them (mitcad#1699): the mark
  // on its icon (drawn by the delegate) and how many in its tooltip.
  if (users > 1) {
    row->setData(kName, kSharedRole, users);
    // Only ever two or more: the plural's own text.
    const QString used = tr("Used by %1 features").arg(users);
    const QString before = row->toolTip(kName);
    row->setToolTip(kName, before.isEmpty() ? used : before + QLatin1Char('\n') + used);
  }
  if (sketch) {
    addCurveRows(row); // while an input takes sketch curves (mitcad#1978)
  }
  return row;
}

QString BrowserPanel::rowTip(const QTreeWidgetItem* item, const QString& own) {
  if (item == nullptr || !m_sketchPlaneText) {
    return own;
  }
  const BrowserNode node = nodeOf(item);
  if (node.type != BrowserNode::Type::Sketch || node.uid.isEmpty()) {
    return own;
  }
  // Read now, as the tooltip shows (mitcad#4296): not for every sketch row
  // as the tree is made.
  const SketchPlaneText plane = m_sketchPlaneText(node.uid);
  if (plane.text.isEmpty()) {
    return own;
  }
  const QString line = QStringLiteral("%1: %2").arg(node.path, plane.text);
  if (line != m_loggedSketchPlane) {
    m_loggedSketchPlane = line;
    qDebug().noquote() << QStringLiteral("Browser sketch plane %1").arg(line);
  }
  if (!plane.lost) {
    return own.isEmpty() ? plane.text : own + QLatin1Char('\n') + plane.text;
  }
  // A plane or face that is gone: in the warning colour, the rest as it
  // reads in plain text.
  QString rich = own.toHtmlEscaped();
  rich.replace(QLatin1Char('\n'), QStringLiteral("<br>"));
  return (rich.isEmpty() ? QString() : rich + QStringLiteral("<br>")) +
         QStringLiteral("<span style='color:%1'>%2</span>")
             .arg(warningColor(m_tree != nullptr ? m_tree->palette() : palette()).name(), plane.text.toHtmlEscaped());
}

void BrowserPanel::markFeatureRow(QTreeWidgetItem* row, const DocumentSnapshot::Feature& feature,
                                  const QStringList& linked, bool off, bool shown) {
  if (!linked.isEmpty()) {
    row->setIcon(kName, QIcon(new LinkedIconEngine(themeIcon(featureIcon(feature.type)),
                                                   themeIcon(QStringLiteral("component")))));
    row->setData(kName, kLinkedRole, linked.join(QStringLiteral(", ")));
  }
  if (!markLevel(row, feature) && (off || !shown)) {
    setNameRole(row, ColorRole::TextHidden);
  }
  // Suppressed when a condition holds (mitcad#809).
  if (!feature.suppressedWhen.isEmpty()) {
    markBound(row, m_nodes.value(row).path, {tr("Suppressed when %1").arg(feature.suppressedWhen)}, 1);
  }
}

void BrowserPanel::addFeaturesFolder(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot,
                                     const QString& component, const QString& occurrence, bool shown,
                                     const SketchUses& uses, const QHash<QString, int>& users) {
  QVector<const DocumentSnapshot::Feature*> features;
  const QVector<const DocumentSnapshot::Feature*> own = snapshot.featuresOf(component);
  for (const DocumentSnapshot::Feature* feature : own) {
    if (listedAsFeature(*feature)) {
      features.append(feature);
    }
  }
  if (features.isEmpty()) {
    return;
  }
  BrowserNode folder;
  folder.type = BrowserNode::Type::Features;
  folder.occurrence = occurrence;
  folder.component = component;
  folder.name = tr("Features");
  QTreeWidgetItem* rows = addRow(parent, folder, QStringLiteral("folder"));
  if (!shown) {
    setNameRole(rows, ColorRole::TextHidden);
  }
  for (const DocumentSnapshot::Feature* feature : features) {
    // The sketches of its component it uses, each once, in its order.
    QVector<const DocumentSnapshot::Feature*> sketches;
    QStringList names;
    for (const QString& uid : feature->sketches) {
      const DocumentSnapshot::Feature* sketch = users.contains(uid) ? snapshot.feature(uid) : nullptr;
      if (sketch != nullptr && !sketches.contains(sketch)) {
        sketches.append(sketch);
        names << sketch->name;
      }
    }
    BrowserNode node;
    node.type = BrowserNode::Type::Feature;
    node.uid = feature->uid;
    node.occurrence = occurrence;
    node.component = component;
    node.featureType = feature->type;
    node.name = feature->name;
    // A result in another component (a new component's bodies) is marked
    // as linked there, as under a sketch (mitcad#177).
    QSet<QString> elsewhere = uses.resultComponents.value(feature->uid);
    elsewhere.remove(component);
    QStringList linked;
    for (const QString& other : std::as_const(elsewhere)) {
      linked << snapshot.componentName(other);
    }
    linked.sort();
    const bool failed = feature->status == QStringLiteral("error");
    // Rolled back or suppressed: grey, as the timeline draws it faint.
    const bool off = feature->suppressed || feature->index >= snapshot.marker;
    QString tip = failed               ? QStringLiteral("%1: %2").arg(feature->name, feature->error)
                  : feature->suppressed ? tr("%1: suppressed").arg(feature->name)
                  : off                 ? tr("%1: rolled back").arg(feature->name)
                  : names.isEmpty()     ? QString()
                                        : tr("%1 uses %2").arg(feature->name, names.join(QStringLiteral(", ")));
    if (!linked.isEmpty()) {
      tip = (tip.isEmpty() ? feature->name : tip) +
            tr("; its result is in %1").arg(linked.join(QStringLiteral(", ")));
    }
    QTreeWidgetItem* row = addRow(rows, node, featureIcon(feature->type), tip);
    markFeatureRow(row, *feature, linked, off, shown);
    for (const DocumentSnapshot::Feature* sketch : std::as_const(sketches)) {
      // View › Show and the Sketches folder's eye (mitcad#1771).
      addSketchRow(row, snapshot, *sketch, occurrence, component, true, shown, !snapshot.kindHidden(*sketch, occurrence), feature->uid,
                   users.value(sketch->uid));
    }
    // Its sketch buttons (mitcad#3199): the sketch rows just added, its
    // first children.
    if (!sketches.isEmpty()) {
      row->setData(kName, kSketchButtonsRole, static_cast<int>(sketches.size()));
    }
  }
}

void BrowserPanel::addFeatureRows(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot,
                                  const DocumentSnapshot::Feature& sketch, const QString& occurrence, bool shown,
                                  const SketchUses& uses) {
  for (const DocumentSnapshot::Feature* feature : uses.features.value(sketch.uid)) {
    BrowserNode node;
    node.type = BrowserNode::Type::Feature;
    node.uid = feature->uid;
    node.sketch = sketch.uid;
    node.occurrence = occurrence;
    node.component = sketch.component;
    node.featureType = feature->type;
    node.name = feature->name;
    // The row follows the sketch it uses; a result in another component (a
    // new component's bodies) is marked as linked there.
    QSet<QString> elsewhere = uses.resultComponents.value(feature->uid);
    elsewhere.insert(feature->component);
    elsewhere.remove(sketch.component);
    QStringList linked;
    for (const QString& component : std::as_const(elsewhere)) {
      linked << snapshot.componentName(component);
    }
    linked.sort();
    const bool failed = feature->status == QStringLiteral("error");
    // Rolled back or suppressed: grey, as the timeline draws it faint.
    const bool off = feature->suppressed || feature->index >= snapshot.marker;
    QString tip = failed               ? QStringLiteral("%1: %2").arg(feature->name, feature->error)
                  : feature->suppressed ? tr("%1: suppressed").arg(feature->name)
                  : off                 ? tr("%1: rolled back").arg(feature->name)
                                        : tr("%1 uses %2").arg(feature->name, sketch.name);
    if (!linked.isEmpty()) {
      tip += tr("; its result is in %1").arg(linked.join(QStringLiteral(", ")));
    }
    QTreeWidgetItem* row = addRow(parent, node, featureIcon(feature->type), tip);
    markFeatureRow(row, *feature, linked, off, shown);
  }
}

void BrowserPanel::addInfillRows(QTreeWidgetItem* bodyRow, const DocumentSnapshot& snapshot, const BrowserNode& body,
                                 bool shown) {
  bool any = false;
  const QVector<const DocumentSnapshot::Feature*> infills = snapshot.infillsOf(body.uid);
  for (const DocumentSnapshot::Feature* infill : infills) {
    const DocumentSnapshot::Feature& feature = *infill;
    any = true;
    BrowserNode node;
    node.type = BrowserNode::Type::Feature;
    node.uid = feature.uid;
    node.sketch = body.uid; // the body it is listed under, for its key
    node.occurrence = body.occurrence;
    node.component = body.component;
    node.featureType = feature.type;
    node.name = feature.name;
    QStringList densities;
    for (const double density : feature.infillDensities) {
      densities << QStringLiteral("%1 %").arg(QString::number(density, 'g', 4));
    }
    const bool off = feature.suppressed || feature.index >= snapshot.marker;
    const QString tip = feature.status == QStringLiteral("error")
                            ? QStringLiteral("%1: %2").arg(feature.name, feature.error)
                        : feature.suppressed ? tr("%1: suppressed").arg(feature.name)
                        : off                ? tr("%1: rolled back").arg(feature.name)
                                             : tr("%1: zones of %2 printed with infill of %3")
                                                   .arg(feature.name, body.name, densities.join(QStringLiteral(", ")));
    QTreeWidgetItem* row = addRow(bodyRow, node, featureIcon(feature.type), tip);
    markFeatureRow(row, feature, {}, off, shown);
  }
  // In sight, as a sheet-metal body's rows, until the user folds the body.
  if (any) {
    openRow(bodyRow, m_expanded.value(keyOf(body), true));
  }
}

void BrowserPanel::addSheetRows(QTreeWidgetItem* bodyRow, const DocumentSnapshot& snapshot, const BrowserNode& body,
                                bool shown) {
  const QJsonObject sheet = snapshot.sheet(body.uid);
  if (sheet.isEmpty()) {
    return;
  }
  const QString rules = sheet.value(QStringLiteral("rules")).toString();
  // The lengths in the design's unit (mitcad#1165), the K-factor as it is.
  const auto length = [&sheet, &snapshot](const char* key) {
    return lengthInUnit(sheet.value(QLatin1String(key)).toDouble(), snapshot.lengthUnit);
  };
  // Another allowance method than a K-factor (mitcad#1939) is named; so
  // are a bend table and an unfold equation (mitcad#3122).
  const QJsonValue k = sheet.value(QStringLiteral("k_factor"));
  const QString allowance = sheet.value(QStringLiteral("allowance")).toString();
  const QString kFactor =
      k.isDouble() ? QStringLiteral("K %1").arg(QString::number(k.toDouble(), 'g', 6))
                   : (allowance == QStringLiteral("crease_table")     ? tr("crease table")
                      : allowance == QStringLiteral("kerf_bend")      ? tr("kerf bend")
                      : allowance == QStringLiteral("bend_deduction") ? tr("bend deduction")
                      : allowance == QStringLiteral("bend_table")     ? tr("bend table")
                      : allowance == QStringLiteral("equation")       ? tr("unfold equation")
                                                                      : tr("bend allowance"));
  BrowserNode node;
  node.type = BrowserNode::Type::SheetRules;
  node.uid = rules;
  node.sketch = body.uid; // the body it is listed under, for its key
  node.occurrence = body.occurrence;
  node.component = body.component;
  node.featureType = QStringLiteral("sheet_rules");
  node.name = QStringLiteral("%1 (%2, R %3, %4)")
                  .arg(sheet.value(QStringLiteral("rules_name")).toString(rules), length("thickness"),
                       length("bend_radius"), kFactor);
  QTreeWidgetItem* row =
      addRow(bodyRow, node, QStringLiteral("sheet-rules"),
             tr("Sheet rules %1: thickness %2, bend radius %3, %4")
                 .arg(sheet.value(QStringLiteral("rules_name")).toString(rules), length("thickness"),
                      length("bend_radius"), kFactor));
  if (!shown) {
    setNameRole(row, ColorRole::TextHidden);
  }
  const QJsonValue flat = sheet.value(QStringLiteral("flat_pattern"));
  if (flat.isObject()) {
    const QJsonObject pattern = flat.toObject();
    BrowserNode item;
    item.type = BrowserNode::Type::FlatPattern;
    item.uid = body.uid;
    item.occurrence = body.occurrence;
    item.component = body.component;
    item.name = tr("Flat Pattern");
    item.hasEye = true;
    item.visible = pattern.value(QStringLiteral("shown")).toBool();
    const bool valid = pattern.value(QStringLiteral("status")).toString() == QStringLiteral("valid");
    // The reasons are the model's messages, in words (mitcad#1636,
    // mitcad#1639), translated as they are shown.
    QStringList reasons;
    for (const QJsonValue& reason : pattern.value(QStringLiteral("diagnostics")).toArray()) {
      reasons << mitcad::modelMessage(reason.toString());
    }
    const QString why = reasons.join(QStringLiteral("; "));
    // One whole message per status (docs/translations.md), never the
    // model's English status word as a value.
    const QString status = pattern.value(QStringLiteral("status")).toString();
    QString notValid;
    if (status == QStringLiteral("blocked")) {
      notValid = tr("Flat Pattern of %1 is blocked: %2").arg(body.name, why);
    } else if (status == QStringLiteral("unavailable")) {
      notValid = tr("Flat Pattern of %1 is unavailable: %2").arg(body.name, why);
    } else {
      notValid = tr("Flat Pattern of %1 is invalid: %2").arg(body.name, why);
    }
    // A pattern laid flat by triangulation says how approximate it is
    // (mitcad#2442).
    const QJsonObject approximation = pattern.value(QStringLiteral("approximation")).toObject();
    // One with a swept flange that turns is an estimate there, which keeps
    // the area (mitcad#6670).
    double stretched = 0.0;
    double shrunk = 0.0;
    const QJsonArray transitions = approximation.value(QStringLiteral("transitions")).toArray();
    for (const QJsonValue transition : transitions) {
      const double strain = transition.toObject().value(QStringLiteral("strain")).toDouble() * 100.0;
      stretched = std::max(stretched, strain);
      shrunk = std::max(shrunk, -strain);
    }
    const QString shownValid =
        !transitions.isEmpty()
            ? tr("Flat Pattern of %1: %2 mm2, an estimate where the swept flange turns: its edge stretched by up to "
                 "%3 % and shrunk by up to %4 %; the light bulb shows it flat")
                  .arg(body.name)
                  .arg(pattern.value(QStringLiteral("area")).toDouble(), 0, 'f', 2)
                  .arg(stretched, 0, 'f', 1)
                  .arg(shrunk, 0, 'f', 1)
        : approximation.isEmpty()
            ? tr("Flat Pattern of %1: %2 mm2, %n bend(s); the light bulb shows it flat", nullptr,
                 pattern.value(QStringLiteral("bends")).toInt())
                  .arg(body.name)
                  .arg(pattern.value(QStringLiteral("area")).toDouble(), 0, 'f', 2)
            : tr("Flat Pattern of %1: %2 mm2, approximate: %n triangle(s), lengths along its edges within %3 mm "
                 "and across it within %4 mm of the faces'; the light bulb shows it flat",
                 nullptr, approximation.value(QStringLiteral("triangles")).toInt())
                  .arg(body.name)
                  .arg(pattern.value(QStringLiteral("area")).toDouble(), 0, 'f', 2)
                  .arg(approximation.value(QStringLiteral("edges")).toDouble(), 0, 'f', 3)
                  .arg(approximation.value(QStringLiteral("across")).toDouble(), 0, 'f', 3);
    QTreeWidgetItem* flatRow =
        addRow(bodyRow, item, QStringLiteral("flat-pattern"), valid ? shownValid : notValid);
    if (!valid) {
      setNameRole(flatRow, ColorRole::ErrorText);
    } else if (!shown) {
      setNameRole(flatRow, ColorRole::TextHidden);
    }
  }
  openRow(bodyRow, m_expanded.value(keyOf(body), true));
}

void BrowserPanel::addConstraintRows(const DocumentSnapshot& snapshot, const DocumentSnapshot::Feature& feature,
                                     QTreeWidgetItem* parent, bool shown) {
  const QJsonArray rows = snapshot.joint(feature.uid).value(QStringLiteral("rows")).toArray();
  for (const QJsonValue& rowValue : rows) {
    const QJsonObject row = rowValue.toObject();
    QString type = row.value(QStringLiteral("type")).toString();
    type = type == QStringLiteral("insert_axis") ? tr("Insert (Axis)") : type.left(1).toUpper() + type.mid(1);
    const auto side = [&row](const char* key) {
      return row.value(QLatin1String(key)).toObject().value(QStringLiteral("occurrence")).toString();
    };
    BrowserNode node;
    node.type = BrowserNode::Type::None;
    node.component = feature.component;
    node.name = tr("%1 (%2, %3)").arg(type, side("a"), side("b"));
    const bool holds = row.value(QStringLiteral("holds")).toBool(true);
    QTreeWidgetItem* item =
        addRow(parent, node, QStringLiteral("constraint"),
               holds ? tr("Row %1 of %2").arg(row.value(QStringLiteral("row")).toInt()).arg(feature.name)
                     : tr("Row %1 of %2: does not hold at the marker")
                           .arg(row.value(QStringLiteral("row")).toInt())
                           .arg(feature.name));
    if (!holds) {
      setNameRole(item, ColorRole::ErrorText);
    } else if (!shown) {
      setNameRole(item, ColorRole::TextHidden);
    }
  }
}

namespace {

// A selection set's member as a row of its item's own type (mitcad#2192),
// from the `selection_sets` query's member: a body, an occurrence's
// component row, or a feature's row (a sketch, construction geometry and a
// joint origin as their rows in their folders, a joint as a joint's, any
// other feature as a Features folder's row); `icon` its item's icon. An
// invalid node for a member the row cannot show.
BrowserNode setMemberNode(const QJsonObject& member, const QString& set, QString* icon) {
  BrowserNode node;
  node.selectionSet = set;
  node.occurrence = member.value(QStringLiteral("occurrence")).toString();
  node.component = member.value(QStringLiteral("component")).toString();
  node.name = member.value(QStringLiteral("name")).toString();
  const QString kind = member.value(QStringLiteral("kind")).toString();
  if (kind == QStringLiteral("body")) {
    node.type = BrowserNode::Type::Body;
    node.uid = member.value(QStringLiteral("body")).toString();
    *icon = QStringLiteral("body");
  } else if (kind == QStringLiteral("component")) {
    if (node.occurrence.isEmpty()) {
      return BrowserNode();
    }
    node.type = BrowserNode::Type::Component;
    node.uid = node.component;
    *icon = QStringLiteral("component");
  } else if (kind == QStringLiteral("feature")) {
    DocumentSnapshot::Feature feature;
    feature.type = member.value(QStringLiteral("type")).toString();
    node.uid = member.value(QStringLiteral("feature")).toString();
    node.featureType = feature.type;
    if (feature.isAnySketch()) {
      node.type = BrowserNode::Type::Sketch;
    } else if (feature.isConstruction() || feature.type == QStringLiteral("joint_origin")) {
      node.type = BrowserNode::Type::Datum;
    } else if (feature.isJoint()) {
      node.type = BrowserNode::Type::Joint;
    } else {
      node.type = BrowserNode::Type::Feature;
    }
    *icon = featureIcon(feature.type);
  } else {
    return BrowserNode();
  }
  if (node.name.isEmpty()) {
    node.name = node.uid;
  }
  return node;
}

} // namespace

QByteArray BrowserPanel::itemsOf(const DocumentSnapshot& snapshot) {
  QByteArray items;
  const auto add = [&items](const QString& text) { items.append(text.toUtf8()).append('\n'); };
  const auto count = [&items](qsizetype size) { items.append(QByteArray::number(size)).append('\n'); };
  for (const DocumentSnapshot::Component& component : snapshot.components) {
    add(component.uid);
    add(component.bodies.join(QLatin1Char(' ')));
  }
  const std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> place =
      [&](const QVector<DocumentSnapshot::Occurrence>& level) {
        for (const DocumentSnapshot::Occurrence& occurrence : level) {
          add(occurrence.path);
          add(occurrence.component);
          add(occurrence.folder);
          place(occurrence.children);
        }
      };
  place(snapshot.occurrences);
  for (const DocumentSnapshot::Feature& feature : snapshot.features) {
    add(feature.uid);
    add(feature.folder);
    count(feature.isActive() ? 1 : 0);
  }
  for (const QJsonArray* list : {&snapshot.namedViews, &snapshot.analyses, &snapshot.motionStudies,
                                 &snapshot.contactSets, &snapshot.assemblyPositions, &snapshot.measurements,
                                 &snapshot.drawings, &snapshot.imageReferences, &snapshot.sketchBlocks,
                                 &snapshot.selectionSets, &snapshot.pointClouds, &snapshot.decals,
                                 &snapshot.explodeViews, &snapshot.constructionSets, &snapshot.camSetups,
                                 &snapshot.simulationStudies, &snapshot.unavailableStudies,
                                 &snapshot.displayStates, &snapshot.purchasedItems}) {
    count(list->size());
  }
  // The Notebook's (mitcad#8137): its pages, folders and Named Places.
  for (const char* list : {"pages", "folders", "places"}) {
    count(snapshot.notebook.value(QLatin1String(list)).toArray().size());
  }
  return items;
}

bool BrowserPanel::takeRows(QTreeWidgetItem& beside, const QHash<QTreeWidgetItem*, BrowserNode>& shown) {
  // The same rows in the same order, each by its key.
  QVector<QPair<QTreeWidgetItem*, QTreeWidgetItem*>> rows; // the tree's and the new one
  const std::function<bool(QTreeWidgetItem*, QTreeWidgetItem*)> pair = [&](QTreeWidgetItem* row, QTreeWidgetItem* made) {
    const BrowserNode was = shown.value(row);
    const BrowserNode now = m_nodes.value(made);
    if (was.type != now.type || keyOf(was) != keyOf(now) || row->childCount() != made->childCount()) {
      return false;
    }
    rows.append(qMakePair(row, made));
    for (int i = 0; i < row->childCount(); ++i) {
      if (!pair(row->child(i), made->child(i))) {
        return false;
      }
    }
    return true;
  };
  if (m_tree->topLevelItemCount() != beside.childCount()) {
    return false;
  }
  for (int i = 0; i < beside.childCount(); ++i) {
    if (!pair(m_tree->topLevelItem(i), beside.child(i))) {
      return false;
    }
  }
  int changed = 0;
  QHash<QTreeWidgetItem*, BrowserNode> nodes;
  nodes.reserve(rows.size());
  for (const auto& [row, made] : std::as_const(rows)) {
    nodes.insert(row, m_nodes.value(made));
    bool touched = false;
    {
      const QSignalBlocker blocker(m_tree); // not a rename
      if (row->flags() != made->flags()) {
        row->setFlags(made->flags());
        touched = true;
      }
      const auto take = [&touched, row = row, made = made](int role) {
        const QVariant now = made->data(kName, role);
        const QVariant was = row->data(kName, role);
        const bool same = role == Qt::DecorationRole
                              ? was.value<QIcon>().cacheKey() == now.value<QIcon>().cacheKey()
                              : was.isValid() == now.isValid() && was == now;
        if (!same) {
          row->setData(kName, role, now);
          touched = true;
        }
      };
      for (const int role : {static_cast<int>(Qt::DisplayRole), static_cast<int>(Qt::DecorationRole),
                             static_cast<int>(Qt::ToolTipRole), static_cast<int>(Qt::FontRole),
                             static_cast<int>(Qt::AccessibleTextRole),
                             static_cast<int>(Qt::AccessibleDescriptionRole)}) {
        take(role);
      }
      for (const int role : kRowRoles) {
        if (!addedLater(role)) {
          take(role);
        }
      }
    }
    if (const bool open = m_openBeside.value(made); row->isExpanded() != open) {
      row->setExpanded(open);
    }
    changed += touched ? 1 : 0;
  }
  m_nodes = std::move(nodes);
  // A study's mark as being solved (mitcad#6426), made on the row beside, is
  // the tree row's now.
  QHash<QTreeWidgetItem*, std::pair<QIcon, QString>> working;
  for (const auto& [row, made] : std::as_const(rows)) {
    const auto base = m_workingRowBase.constFind(made);
    if (base != m_workingRowBase.cend()) {
      working.insert(row, base.value());
    }
  }
  m_workingRowBase = std::move(working);
  m_rowsTaken = changed;
  return true;
}

void BrowserPanel::rebuild(const DocumentSnapshot& snapshot, bool originShown) {
  // What to keep: the selected rows and the scroll position.
  QSet<QString> selected;
  for (QTreeWidgetItem* item : m_tree->selectedItems()) {
    selected.insert(keyOf(nodeOf(item)));
  }
  // And the keyboard's current row (mitcad#2687): without it the first Up
  // or Down after a rename went to the root, not to the next row.
  const QString current = m_tree->currentItem() != nullptr ? keyOf(nodeOf(m_tree->currentItem())) : QString();
  const int scroll = m_tree->verticalScrollBar()->value();

  m_building = true;
  // The name formulas Rename's fx offers (mitcad#3861).
  m_nameFormulas.clear();
  for (const DocumentSnapshot::Component& component : snapshot.components) {
    m_nameFormulas.insert(QStringLiteral("component:") + component.uid,
                          {component.nameFormula, component.nameProblem});
  }
  for (const DocumentSnapshot::Body& body : snapshot.bodies) {
    m_nameFormulas.insert(QStringLiteral("body:") + body.uid, {body.nameFormula, body.nameProblem});
  }
  // Occurrences moved to another parent since the last rebuild (Move to
  // Component…, a drag, their Undo and Redo) keep their rows' fold states
  // and their rows' rows' (mitcad#3632): the states move to their new paths
  // before the rows are made.
  {
    QVector<QPair<QString, QString>> occurrences;
    const std::function<void(const QVector<DocumentSnapshot::Occurrence>&)> collect =
        [&](const QVector<DocumentSnapshot::Occurrence>& level) {
          for (const DocumentSnapshot::Occurrence& placed : level) {
            occurrences.append(qMakePair(placed.path, placed.uid + QLatin1Char('|') + placed.component));
            collect(placed.children);
          }
        };
    collect(snapshot.occurrences);
    const QHash<QString, QString> moved = movedOccurrences(m_occurrenceIds, occurrences);
    if (!moved.isEmpty()) {
      moveFoldKeys(m_expanded, moved);
      moveFoldKeys(m_userFolds, moved);
      QStringList paths;
      for (const QPair<QString, QString>& occurrence : std::as_const(m_occurrenceIds)) {
        if (moved.contains(occurrence.first)) {
          paths << QStringLiteral("%1 -> %2").arg(occurrence.first, moved.value(occurrence.first));
        }
      }
      qDebug().noquote() << QStringLiteral("Browser folds moved with %1 occurrence(s): %2")
                                .arg(paths.size())
                                .arg(paths.join(QStringLiteral(", ")));
    }
    // The occurrences made since the last rebuild (mitcad#3665): a pasted
    // copy among them takes its source's states (carryFoldFrom). None on a
    // first rebuild, where every occurrence is new.
    // The added ones also on that first rebuild (mitcad#5418): the first
    // component inserted into a design without any.
    m_newOccurrences.clear();
    m_addedOccurrences.clear();
    {
      QSet<QString> known;
      for (const QPair<QString, QString>& occurrence : std::as_const(m_occurrenceIds)) {
        known.insert(occurrence.first);
      }
      for (const QString& path : moved) {
        known.insert(path);
      }
      for (const QPair<QString, QString>& occurrence : std::as_const(occurrences)) {
        if (!known.contains(occurrence.first)) {
          m_addedOccurrences << occurrence.first;
        }
      }
    }
    if (!m_occurrenceIds.isEmpty()) {
      m_newOccurrences = m_addedOccurrences;
    }
    m_occurrenceIds = occurrences;
    // The copy a template waits for: the pasted occurrence's path, else the
    // first new occurrence that is not inside another new one. A state left
    // at its path (a paste taken back by Undo had the same uid) is not the
    // copy's.
    if (m_carryFold && m_carriedFoldTarget.isEmpty()) {
      for (const QString& path : std::as_const(m_newOccurrences)) {
        const QString parent = path.section(QLatin1Char('/'), 0, -2);
        if (parent.isEmpty() || !m_newOccurrences.contains(parent)) {
          m_carriedFoldTarget = path;
          break;
        }
      }
    }
    if (m_carryFold && m_newOccurrences.contains(m_carriedFoldTarget)) {
      for (auto it = m_expanded.begin(); it != m_expanded.end();) {
        const qsizetype at = it.key().lastIndexOf(QLatin1Char('@'));
        const QString occurrence = at >= 0 ? it.key().mid(at + 1) : QString();
        if (at >= 0 && (occurrence == m_carriedFoldTarget ||
                        occurrence.startsWith(m_carriedFoldTarget + QLatin1Char('/')))) {
          m_userFolds.remove(it.key());
          it = m_expanded.erase(it);
        } else {
          ++it;
        }
      }
    }
  }
  // The isolated marker's slot before every Classic eye while anything is
  // isolated (mitcad#3243), and while a body or a sketch is unselectable
  // (mitcad#3244), whose marker takes the same slot; a second slot while an
  // isolated item is also unselectable, whose row has both (mitcad#3604).
  m_unselectable = snapshot.unselectable;
  // And while a component's Assembly Pose is not its default (mitcad#3494),
  // whose marker takes the first slot too (only on a row without the other
  // markers), so that the eyes line up.
  std::function<bool(const QVector<DocumentSnapshot::Occurrence>&)> anyPoseMarker =
      [&anyPoseMarker](const QVector<DocumentSnapshot::Occurrence>& level) {
        return std::any_of(level.begin(), level.end(), [&anyPoseMarker](const DocumentSnapshot::Occurrence& o) {
          return o.assemblyPoseOn != o.joined || anyPoseMarker(o.children);
        });
      };
  int markerSlotCount = DocumentSnapshot::markerSlots(snapshot.isolation, snapshot.unselectable);
  if (markerSlotCount == 0 && anyPoseMarker(snapshot.occurrences)) {
    markerSlotCount = 1;
  }
  m_tree->setMarkerSlots(markerSlotCount);
  // The same items as the rows there are (mitcad#7018: a light bulb, a
  // moved component, an edited value): the new rows are made beside the
  // tree, and the tree's own rows take what is new about each. Not while a
  // rename is open, which a rebuild ends.
  const QByteArray items = itemsOf(snapshot);
  bool kept = false;
  if (items == m_itemsShown && m_tree->topLevelItemCount() > 0 && !m_tree->isEditing()) {
    QTreeWidgetItem beside;
    const QHash<QTreeWidgetItem*, BrowserNode> shown = std::exchange(m_nodes, {});
    m_openBeside.clear();
    m_beside = &beside;
    // The marks of a study being solved (mitcad#6426) are made anew, on the
    // rows beside; takeRows hands them to the tree's.
    m_workingRowBase.clear();
    addRows(snapshot, originShown);
    m_beside = nullptr;
    kept = takeRows(beside, shown);
    m_openBeside.clear();
  }
  if (!kept) {
    m_rowsTaken = -1;
    m_tree->clear();
    m_nodes.clear();
    m_workingRowBase.clear(); // its rows went with the tree (mitcad#6426)
    addRows(snapshot, originShown);
  }
  m_itemsShown = items;

  // The selection sets' eyes (mitcad#3263): their members' own rows are
  // all built now.
  applySetEyes();
  // A pasted copy's rows as its source's (mitcad#3665).
  if (m_carryFold && !m_carriedFoldTarget.isEmpty()) {
    applyCarriedFold(m_carriedFoldTarget);
  }
  // An inserted component's rows folded, its parents open (mitcad#5418):
  // by the first rebuild that adds occurrences after the insert named it;
  // the uids it did not add are forgotten.
  if (!m_foldInserted.isEmpty() && !m_addedOccurrences.isEmpty()) {
    applyInsertedFold(m_foldInserted);
    m_foldInserted.clear();
  }
  restoreRows(selected, current);
  m_building = false;
  // The Show eyes on the feature rows (mitcad#7398) show what the sketch
  // rows under them say: a folded one that changed repaints nothing itself.
  if (m_sketchButtons && m_sketchEyes) {
    m_tree->viewport()->update();
  }
  applyGeometryLinks(snapshot); // mitcad#3288
  applyMakeMarkers(); // the new rows' markers (mitcad#1049)
  applyCommentMarks(); // and the comments' marks (mitcad#7223)
  applyOwnerMarks();  // and the owners' marks (mitcad#1704)
  // The joint row the 3D view's pointer is on, on its new row (mitcad#4351).
  pointFromView(m_viewPointedJoint, m_viewPointedOccurrence);
  logRowColours();    // mitcad#1104
  logComponentColors(); // mitcad#1876
  // For the UI tests (mitcad#3637): the rows whose Activate radio button is
  // on (the root's, or each occurrence of the active component), by their
  // paths, when they change.
  QStringList activeRows;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if ((*it)->data(kName, kRadioRole).toBool()) {
      activeRows << nodeOf(*it).path;
    }
  }
  const QString activeLine =
      QStringLiteral("Browser active component: %1").arg(activeRows.join(QStringLiteral(", ")));
  if (activeLine != m_loggedActiveComponent) {
    m_loggedActiveComponent = activeLine;
    qDebug().noquote() << activeLine;
  }
  m_tree->verticalScrollBar()->setValue(scroll);
  updateDatumUnderPointer();
  emit contentHeightChanged();
  QTimer::singleShot(0, this, &BrowserPanel::logLayout);
  queueFit(); // a design opened: its rows are here now (designOpened)
}

void BrowserPanel::addRows(const DocumentSnapshot& snapshot, bool originShown) {
  // The components' bars (mitcad#1876), by component uid: the timeline's
  // colours, the root's orange; an occurrence's rows take its component's,
  // so that every placement of a component has the same.
  m_colorComponents = snapshot.components;
  takeComponentColors();

  // The root component.
  const QString root = snapshot.components.isEmpty()
                           ? tr("Root")
                           : shownComponentName(snapshot.components.first().uid, snapshot.components.first().name);
  BrowserNode rootNode;
  rootNode.type = BrowserNode::Type::Component;
  rootNode.uid = QStringLiteral("C0");
  rootNode.component = rootNode.uid;
  rootNode.name = root;
  // Its icon is the design's preset (mitcad#3547: Hybrid, Assembly,
  // Component, else the plain design page), from the live state; a click on
  // it opens Design Policy for the root (rootPresetClicked).
  const QString presetName = designPresetName(snapshot.designPreset);
  QTreeWidgetItem* rootItem =
      addRow(nullptr, rootNode, designPresetIcon(snapshot.designPreset),
             tr("Root of the design (%1); click the icon to change the preset").arg(presetName));
  rootItem->setData(kName, Qt::AccessibleDescriptionRole, presetName);
  const QString presetLine =
      QStringLiteral("Browser Root preset: %1")
          .arg(snapshot.designPreset.isEmpty() ? QStringLiteral("custom") : snapshot.designPreset);
  if (presetLine != m_loggedRootPreset) {
    m_loggedRootPreset = presetLine;
    qDebug().noquote() << presetLine;
  }

  BrowserNode node;
  node.component = rootNode.uid;
  node.type = BrowserNode::Type::Settings;
  node.name = tr("Design Settings");
  QTreeWidgetItem* settings = addRow(rootItem, node, QStringLiteral("settings"));
  node.type = BrowserNode::Type::Units;
  node.name = tr("Units: %1").arg(snapshot.lengthUnit);
  addRow(settings, node, QStringLiteral("units"), tr("Double-click to change the design's unit"));
  // The files each save writes besides the design (mitcad#7241).
  node.type = BrowserNode::Type::ExportOnSave;
  node.name = export_on_save::rowText(snapshot.exportOnSave);
  addRow(settings, node, QStringLiteral("export-on-save"),
         tr("Double-click to choose the files each save of the design writes"));

  node.type = BrowserNode::Type::NamedViews;
  node.name = tr("Named Views");
  QTreeWidgetItem* views = addRow(rootItem, node, QStringLiteral("named-view"));
  for (const auto& [uid, name] : {std::pair{"home", QT_TRANSLATE_NOOP("mitcad::BrowserPanel", "Home")},
                                  std::pair{"top", QT_TRANSLATE_NOOP("mitcad::BrowserPanel", "Top")},
                                  std::pair{"front", QT_TRANSLATE_NOOP("mitcad::BrowserPanel", "Front")},
                                  std::pair{"right", QT_TRANSLATE_NOOP("mitcad::BrowserPanel", "Right")}}) {
    node.type = BrowserNode::Type::NamedView;
    node.uid = QString::fromLatin1(uid);
    node.name = tr(name);
    addRow(views, node, QStringLiteral("named-view"), tr("Click to look from here"));
  }
  // The document's own views (U5); its Home is the Home row's.
  for (const QJsonValue& value : snapshot.namedViews) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    if (name == QStringLiteral("Home")) {
      continue;
    }
    node.type = BrowserNode::Type::NamedView;
    node.uid = QStringLiteral("named:") + name;
    node.name = name;
    // One that brings a Display State says so (mitcad#5530); a click shows
    // the view (mitcad#5677).
    const QString state = value.toObject().value(QStringLiteral("display_state")).toString();
    addRow(views, node, QStringLiteral("named-view"),
           state.isEmpty() ? tr("Click to look from here")
                           : tr("Click to look from here with the display state %1").arg(state));
  }

  // Display States (mitcad#5530): the root's Display States folder after
  // Named Views while the design has a state, a row per state in the
  // order saved; a double-click applies it.
  if (!snapshot.displayStates.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::DisplayStates;
    folder.component = rootNode.uid;
    folder.name = tr("Display States");
    QTreeWidgetItem* statesRow = addRow(rootItem, folder, QStringLiteral("folder"));
    QStringList logged;
    for (const QJsonValue& value : snapshot.displayStates) {
      BrowserNode row;
      row.type = BrowserNode::Type::DisplayState;
      row.component = rootNode.uid;
      row.name = value.toObject().value(QStringLiteral("name")).toString();
      row.uid = row.name;
      addRow(statesRow, row, QStringLiteral("eye-half"), tr("Double-click to apply this display state"));
      logged << row.name;
    }
    // For UI tests, when they change.
    const QString line = QStringLiteral("Browser display states: %1").arg(logged.join(QStringLiteral(", ")));
    if (line != m_loggedDisplayStates) {
      m_loggedDisplayStates = line;
      qDebug().noquote() << line;
    }
  } else if (!m_loggedDisplayStates.isEmpty()) {
    m_loggedDisplayStates.clear();
    qDebug().noquote() << QStringLiteral("Browser display states: none");
  }

  // Selection sets (mitcad#2192): the root's Selection Sets folder beside
  // Named Views while the design has a set; the sets by name, each with its
  // members' rows under it: the item's icon with the link badge and its
  // live name, grayed while its item is suppressed, rolled back or gone.
  if (!snapshot.selectionSets.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::SelectionSets;
    folder.component = rootNode.uid;
    folder.name = tr("Selection Sets");
    QTreeWidgetItem* setsRow = addRow(rootItem, folder, QStringLiteral("folder"));
    QVector<QJsonObject> sets;
    for (const QJsonValue& value : snapshot.selectionSets) {
      sets.append(value.toObject());
    }
    std::stable_sort(sets.begin(), sets.end(), [](const QJsonObject& a, const QJsonObject& b) {
      const QString first = a.value(QStringLiteral("name")).toString();
      const QString second = b.value(QStringLiteral("name")).toString();
      const int order = first.compare(second, Qt::CaseInsensitive);
      return order != 0 ? order < 0 : first < second;
    });
    QStringList logged;
    for (const QJsonObject& set : std::as_const(sets)) {
      BrowserNode row;
      row.type = BrowserNode::Type::SelectionSet;
      row.component = rootNode.uid;
      row.uid = set.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      const QJsonArray members = set.value(QStringLiteral("members")).toArray();
      QTreeWidgetItem* setRow =
          addRow(setsRow, row, QStringLiteral("selection-set"),
                 tr("%1: %n item(s); click to select them", nullptr, static_cast<int>(members.size())).arg(row.name));
      QStringList names;
      for (const QJsonValue& value : members) {
        const QJsonObject member = value.toObject();
        QString icon;
        BrowserNode memberNode = setMemberNode(member, row.uid, &icon);
        if (!memberNode.isValid()) {
          continue;
        }
        // A body member's icon by its kind, as its Bodies folder row
        // (mitcad#4534).
        if (memberNode.type == BrowserNode::Type::Body) {
          const auto body = snapshot.bodies.constFind(memberNode.uid);
          if (body != snapshot.bodies.cend()) {
            icon = body->icon();
          }
        }
        // An occurrence's link renamed as its component (mitcad#2692).
        if (const DocumentSnapshot::Component* def = memberNode.type == BrowserNode::Type::Component
                                                         ? snapshot.component(memberNode.component)
                                                         : nullptr;
            def != nullptr && def->name != memberNode.name) {
          memberNode.editName = def->name;
        }
        const bool active = member.value(QStringLiteral("exists")).toBool(true) &&
                            member.value(QStringLiteral("active")).toBool(true);
        const QString placed = member.value(QStringLiteral("path_name")).toString();
        const QString shownMember = memberNode.shownName();
        QString tip = placed.isEmpty() ? shownMember : tr("%1 in %2").arg(shownMember, placed);
        if (!active) {
          tip = tr("%1: suppressed, rolled back or gone").arg(tip);
        }
        QTreeWidgetItem* memberRow = addRow(setRow, memberNode, icon, tip);
        memberRow->setIcon(kName, QIcon(new LinkedIconEngine(memberRow->icon(kName), themeIcon(QStringLiteral("link")))));
        if (!active) {
          setNameRole(memberRow, ColorRole::TextHidden);
        }
        // A component's link has its component's Activate radio button
        // (mitcad#3264), as its occurrence's own row has it: on while that
        // component is the active one, in the place the preference gives;
        // a click activates it (BrowserTree::clickPart). A link whose
        // occurrence is gone or whose component the design no longer has
        // has none.
        if (memberNode.type == BrowserNode::Type::Component && active &&
            snapshot.component(memberNode.component) != nullptr) {
          memberRow->setData(kName, kRadioRole, snapshot.activeComponent == memberNode.component);
          markLinkedControl(memberRow, memberNode.component); // mitcad#3617
        }
        names << (active ? memberNode.name : memberNode.name + QStringLiteral(" (inactive)"));
      }
      logged << QStringLiteral("%1 [%2]").arg(row.name, names.join(QStringLiteral(", ")));
    }
    const QString line = logged.join(QStringLiteral("; "));
    if (line != m_loggedSelectionSets) {
      m_loggedSelectionSets = line;
      qDebug().noquote() << QStringLiteral("Browser Selection Sets: %1").arg(line);
    }
  } else if (!m_loggedSelectionSets.isEmpty()) {
    m_loggedSelectionSets.clear();
    qDebug().noquote() << QStringLiteral("Browser Selection Sets: none");
  }

  node = BrowserNode();
  node.component = rootNode.uid;
  node.type = BrowserNode::Type::Origin;
  node.name = tr("Origin");
  node.hasEye = true;
  node.visible = originShown;
  m_originShown = originShown;
  m_originsKindShown = snapshot.showOrigins; // View › Show greys it too (mitcad#1287)
  // While another component is active, placed elsewhere, the root's origin
  // is drawn pale and takes no clicks (mitcad#3322): the model reads "xy"
  // and the others as the active component's own, whose Origin folder is
  // under its row.
  // The joint family's origins take it all the same (mitcad#6000,
  // setOtherOriginsTaken): the root's own origin, as their sides name it.
  m_rootOriginAside = component_origin::rootOriginAside(snapshot);
  m_rootOriginName = snapshot.componentName(rootNode.uid);
  QTreeWidgetItem* origin = addRow(rootItem, node, QStringLiteral("origin"));
  for (const OriginDatum& datum : kOriginDatums) {
    BrowserNode row;
    row.type = BrowserNode::Type::OriginDatum;
    row.component = rootNode.uid;
    row.uid = QString::fromLatin1(datum.uid);
    row.name = originDatumName(datum);
    addRow(origin, row, QString::fromLatin1(datum.icon));
  }
  styleOriginRows(origin);

  // The Center of Mass marker (mitcad#1094), right under Origin while the
  // design has one; its tooltip says where the center is.
  if (const std::optional<CenterOfMassShown> center = centerOfMassOf(snapshot.centerOfMass)) {
    BrowserNode row;
    row.type = BrowserNode::Type::CenterOfMass;
    row.component = rootNode.uid;
    row.name = tr("Center of Mass");
    row.hasEye = true;
    row.visible = center->visible;
    QTreeWidgetItem* item = addRow(rootItem, row, QStringLiteral("center-of-mass"), centerOfMassTip(*center));
    if (!center->visible) {
      setNameRole(item, ColorRole::TextHidden);
    }
  }

  // The features under each sketch they use (mitcad#177): those without rows
  // of their own (sketches, construction geometry and joints have theirs),
  // in timeline order, also suppressed or after the marker.
  SketchUses uses;
  for (const DocumentSnapshot::Feature& feature : snapshot.features) {
    if (feature.isAnySketch() || feature.isConstruction() || feature.isJoint()) {
      continue;
    }
    for (const QString& sketch : feature.sketches) {
      uses.features[sketch].append(&feature);
    }
  }
  for (auto it = snapshot.bodies.cbegin(); it != snapshot.bodies.cend(); ++it) {
    uses.resultComponents[it.key().section(QLatin1Char('.'), 0, 0)].insert(it.value().component);
  }

  addComponentRows(rootItem, snapshot, rootNode.uid, QString(), true, uses);

  // The occurrences, each with its component's rows; those in folders
  // (mitcad#2103) under their folders' rows, which come first.
  std::function<void(QTreeWidgetItem*, const QVector<DocumentSnapshot::Occurrence>&, bool, const QString&,
                     const QString&)>
      place;
  // `number`: its place in its component's family of variants among its
  // siblings (mitcad#2691, browser_variants::familyNumbers), 0 for none;
  // `underFamily`: under its family's row, which names the family.
  const auto placeOne = [&](QTreeWidgetItem* parent, const DocumentSnapshot::Occurrence& occurrence, bool shown,
                            int number, bool underFamily) {
    BrowserNode row;
    row.type = BrowserNode::Type::Component;
    row.uid = occurrence.component;
    row.component = occurrence.component;
    row.occurrence = occurrence.path;
    row.name = occurrence.name;
    row.visible = occurrence.visible;
    row.hasEye = true;
    row.transparent = occurrence.transparent;
    row.folder = occurrence.folder; // mitcad#2103
    // Left out by Isolate (mitcad#1700): neither in an isolated
    // occurrence nor holding an isolated item.
    row.isolatedOut = !DocumentSnapshot::isolationReaches(snapshot.isolation, occurrence.path);
    // Isolated itself (mitcad#3243): the marker, by its path, so that it
    // stays while its eye or a parent's hides it.
    row.isolatedTarget = DocumentSnapshot::isolationTargets(snapshot.isolation, occurrence.path);
    // Its Assembly Pose when not the default (mitcad#3494): on while
    // unjoined, off while joined.
    if (occurrence.assemblyPoseOn && !occurrence.joined) {
      row.assemblyPose = QStringLiteral("on");
    } else if (!occurrence.assemblyPoseOn && occurrence.joined) {
      row.assemblyPose = QStringLiteral("as_built");
    }
    const DocumentSnapshot::Component* def = snapshot.component(occurrence.component);
    // Renamed as its component, by the stored name without the occurrence
    // number (mitcad#2692); a name that ends in `:2` itself stays whole.
    if (def != nullptr && def->name != occurrence.name) {
      row.editName = def->name;
    }
    // Its full name first, the family's with its number for a variant's
    // (mitcad#2691), as its row may show only the number.
    const QString shownName = browser_variants::shownName(snapshot, occurrence, number);
    QString tip = tr("Occurrence %1 of %2").arg(shownName, snapshot.componentName(occurrence.component));
    if (occurrence.grounded) {
      tip += tr(", grounded");
    }
    // Its own joints move in its parent (mitcad#1793).
    if (occurrence.flexible) {
      tip += tr(", flexible");
    }
    // What its joints leave it (mitcad#55), with the others held.
    if (const int dof = snapshot.occurrenceDof(occurrence.uid); dof >= 0) {
      tip += tr(", %n degree(s) of freedom", nullptr, dof);
    }
    // A part of a design linked with its components too (mitcad#2209).
    if (def != nullptr && (def->linked || !def->linkedIn.isEmpty())) {
      tip += tr(", linked to a file");
    }
    // Such a design linked in a configuration row (mitcad#2695): the row its
    // values match on its own line, a preset of an open table (mitcad#2691,
    // docs/ui-conventions.md), and why it cannot be made.
    const bool linkFailed = def != nullptr && def->linkOptions && !def->linkError.isEmpty();
    if (def != nullptr && def->linkOptions) {
      QString rowLine;
      if (def->linkClosed) {
        rowLine = def->linkRow.isEmpty() ? tr("Configuration row: none, options of its own")
                                         : tr("Configuration row: %1").arg(def->linkRow);
      } else {
        rowLine =
            def->linkRow.isEmpty() ? tr("Preset: Custom, options of its own") : tr("Preset: %1").arg(def->linkRow);
      }
      tip += QLatin1Char('\n') + rowLine;
      if (linkFailed) {
        tip += QLatin1Char('\n') + noticeLevelText(NoticeLevel::Error, modelMessage(def->linkError));
      }
    }
    // Machined by cuts made in this assembly (mitcad#2131): said on its
    // own line, in the model's words.
    if (!occurrence.machinedNote.isEmpty()) {
      tip += QLatin1Char('\n') + modelMessage(occurrence.machinedNote);
    }
    // A mounted component whose holes a later step left behind
    // (mitcad#4374): the model's words on their own line; the row is
    // marked as a warning below and its menu offers the fix.
    const auto stale = snapshot.staleMounts.constFind(occurrence.component);
    const bool staleMount = stale != snapshot.staleMounts.cend();
    if (staleMount) {
      tip += QLatin1Char('\n') + noticeLevelText(NoticeLevel::Warning, modelMessage(stale.value())) +
             QLatin1Char('\n') + tr("Right-click it and choose Bring the Holes Along.");
    }
    // The values its component keeps per occurrence (mitcad#2691), also in
    // its tooltip.
    const QString values = def != nullptr ? browser_variants::valuesText(*def) : QString();
    if (!values.isEmpty()) {
      tip += QLatin1Char('\n') + values;
    }
    // The milestone of the linked design it shows (mitcad#8118), likewise.
    const QString milestone = def != nullptr ? def->milestone : QString();
    if (!milestone.isEmpty()) {
      tip += QLatin1Char('\n') + tr("Milestone: %1").arg(milestone);
    }
    QTreeWidgetItem* item =
        addRow(parent, row,
               occurrence.grounded ? QStringLiteral("component-grounded") : QStringLiteral("component"),
               tip);
    // A variant's occurrence named after its family with its number there
    // and its values after its name (mitcad#2691), a milestone after both; a
    // rename in place leaves them out (itemEdited).
    if (!values.isEmpty() || !milestone.isEmpty() || shownName != occurrence.name) {
      const QString rowName = browser_variants::rowName(snapshot, occurrence, number, underFamily);
      const QString rowText = browser_variants::rowText(snapshot, occurrence, number, underFamily);
      item->setText(kName, rowText);
      item->setData(kName, kValuesRole, QStringList{rowName, rowText.mid(rowName.size())});
    }
    // A log line for the UI tests ("Browser milestone of Root/part:1: Before
    // fillets", "none" once it shows none).
    if (const QString path = m_nodes.value(item).path; m_loggedMilestones.value(path) != milestone) {
      m_loggedMilestones.insert(path, milestone);
      qDebug().noquote() << QStringLiteral("Browser milestone of %1: %2")
                                .arg(path, milestone.isEmpty() ? QStringLiteral("none") : milestone);
    }
    if (def != nullptr && def->linkOptions) {
      // A log line for the UI tests ("Browser linked row Root/Frame:1:
      // Long", "none", ", failed").
      const QString path = m_nodes.value(item).path;
      const QString state = QStringLiteral("%1%2").arg(def->linkRow.isEmpty() ? QStringLiteral("none") : def->linkRow,
                                                       linkFailed ? QStringLiteral(", failed") : QString());
      if (m_loggedLinkRows.value(path) != state) {
        m_loggedLinkRows.insert(path, state);
        qDebug().noquote() << QStringLiteral("Browser linked row %1: %2").arg(path, state);
      }
    }
    // A design that cannot be made in its row (mitcad#2695) is shown as a
    // failed feature is: the error's color and badge.
    if (linkFailed) {
      setNameRole(item, noticeTextRole(NoticeLevel::Error));
      item->setIcon(kName, QIcon(new LinkedIconEngine(item->icon(kName), noticeIcon(NoticeLevel::Error))));
    } else if (staleMount) {
      // Holes out of date (mitcad#4374): the warning's color and badge.
      setNameRole(item, noticeTextRole(NoticeLevel::Warning));
      item->setIcon(kName, QIcon(new LinkedIconEngine(item->icon(kName), noticeIcon(NoticeLevel::Warning))));
      // A log line for the UI tests ("Browser holes out of date Root/Bracket:1").
      qDebug().noquote() << QStringLiteral("Browser holes out of date %1").arg(m_nodes.value(item).path);
    }
    // Features of its source that failed (mitcad#7658); a failure and holes
    // out of date have marked the row already.
    bool marked = linkFailed || staleMount;
    if (def != nullptr && !marked) {
      const DocumentSnapshot::Feature* failed = snapshot.feature(def->failedSourceFeature);
      markSourceFailures(item, *def, failed);
      marked = failed != nullptr && failed->warned();
    }
    // Its file is not there (mitcad#7826): said beside what else is.
    if (def != nullptr) {
      markMissingLink(item, def->missingLinkFile, marked);
      // Its file changed (mitcad#8096), beside the same.
      markChangedLink(item, *def, snapshot.componentName(def->changedLinkIn),
                      marked || !def->missingLinkFile.isEmpty());
    }
    if (!occurrence.machinedNote.isEmpty()) {
      // A log line for the UI tests ("Browser machined Root/Plate:1").
      qDebug().noquote() << QStringLiteral("Browser machined %1").arg(m_nodes.value(item).path);
    }
    const bool visible = shown && occurrence.visible && !row.isolatedOut;
    if (!visible) {
      setNameRole(item, ColorRole::TextHidden);
    }
    item->setData(kName, kRadioRole, snapshot.activeComponent == occurrence.component);
    markLinkedControl(item, occurrence.component); // mitcad#3617
    markPolicy(item, def);                         // mitcad#4042
    // A configurable component's gear (mitcad#2778): only on a component
    // with options to change (mitcad#2865, the same test its Edit Options
    // card's fields are made by); the other rows keep Edit Options… in
    // their menu, with no gear and no space kept for one.
    if (def != nullptr && def->hasOptions) {
      item->setData(kName, kOptionsRole, true);
    }
    // Shown when a condition holds (mitcad#809).
    if (!occurrence.visibleWhen.isEmpty()) {
      markBound(item, m_nodes.value(item).path, {tr("Shown when %1").arg(occurrence.visibleWhen)}, 1);
    }
    // Its light bulb follows the condition (mitcad#863).
    if (!occurrence.visibleWhen.isEmpty()) {
      markConditionBulb(item, m_nodes.value(item).path, occurrence.visible,
                        conditionBulbTip(occurrence.name, occurrence.visible, occurrence.visibleWhen,
                                         snapshot.conditionParts(occurrence.visibleWhen)),
                        true);
    }
    // Its rows and those of the occurrences in it are hidden with it
    // while its light bulb is off (mitcad#1995): the nearest hidden
    // occurrence is named.
    const QString hiddenWith = m_hiddenWith;
    const QStringList hiddenParents = m_hiddenParents;
    if (!occurrence.visible) {
      m_hiddenWith = occurrence.name;
      m_hiddenParents.append(occurrence.path);
    }
    addComponentRows(item, snapshot, occurrence.component, occurrence.path, visible, uses, occurrence.envelopeBody);
    if (occurrence.envelopeBody.isEmpty()) {
      place(item, occurrence.children, visible, occurrence.path, occurrence.component);
    }
    m_hiddenWith = hiddenWith;
    m_hiddenParents = hiddenParents;
  };
  // The occurrences of one folder (or of none) in order, a component's
  // variants (mitcad#2691, BrowserVariants.hpp) under one row each, where
  // the first of them is: named after the family, its occurrences' rows
  // under it, open when it first shows; grayed while none of them shows.
  const auto placeGroup = [&](QTreeWidgetItem* parent, const QVector<DocumentSnapshot::Occurrence>& occurrences,
                              const QString& folder, bool shown, const QString& parentPath,
                              const QString& parentComponent) {
    // Each occurrence's number in its family, among all of the parent's.
    const QVector<int> numbers = browser_variants::familyNumbers(snapshot, occurrences);
    QVector<const DocumentSnapshot::Occurrence*> group;
    QVector<int> groupNumbers;
    for (qsizetype i = 0; i < occurrences.size(); ++i) {
      if (occurrences[i].folder == folder) {
        group.append(&occurrences[i]);
        groupNumbers.append(numbers.value(i));
      }
    }
    for (const browser_variants::Entry& entry : browser_variants::entries(snapshot, group)) {
      if (entry.family.isEmpty()) {
        placeOne(parent, *group[entry.occurrences.first()], shown, groupNumbers.value(entry.occurrences.first()),
                 false);
        continue;
      }
      BrowserNode familyNode;
      familyNode.type = BrowserNode::Type::ComponentVariants;
      familyNode.uid = entry.family;
      familyNode.name = entry.name;
      familyNode.occurrence = parentPath;
      familyNode.component = parentComponent;
      familyNode.folder = folder;
      bool anyVisible = false;
      for (const int index : entry.occurrences) {
        anyVisible = anyVisible || group[index]->visible;
      }
      const QString tip =
          tr("%1: one component, %n occurrence(s), each with the values it keeps of its own", nullptr,
             static_cast<int>(entry.occurrences.size()))
              .arg(entry.name);
      QTreeWidgetItem* familyRow = addRow(parent, familyNode, QStringLiteral("component"), tip);
      // Its name with how many occurrences are under it ("Cable box · 3"),
      // so that it reads as the family's row, and the family's color bar
      // (ComponentColors.hpp: every variant takes it).
      familyRow->setText(kName, browser_variants::familyRowText(entry));
      if (const QColor bar = m_componentColors.value(entry.family); bar.isValid()) {
        familyRow->setData(kName, kComponentColorRole, QVariant::fromValue(bar));
      }
      if (!(shown && anyVisible)) {
        setNameRole(familyRow, ColorRole::TextHidden);
      }
      for (const int index : entry.occurrences) {
        placeOne(familyRow, *group[index], shown, groupNumbers.value(index), true);
      }
    }
  };
  // The folders of a component's occurrences (mitcad#2103): before the
  // occurrences in no folder, in the order of their first occurrences or
  // the one given to them (BrowserOrder.hpp), closed when they first show. A folder's eye shows
  // whether an occurrence in it is shown and shows or hides them all; the
  // row is grayed while the view shows none of them.
  place = [&](QTreeWidgetItem* parent, const QVector<DocumentSnapshot::Occurrence>& occurrences, bool shown,
              const QString& parentPath, const QString& parentComponent) {
    QStringList folderNames;
    for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
      if (!occurrence.folder.isEmpty() && !folderNames.contains(occurrence.folder)) {
        folderNames << occurrence.folder;
      }
    }
    folderNames = browser_order::orderedFolders(
        folderNames, snapshot.folderOrderOf(parentComponent, QStringLiteral("components"))); // mitcad#8211
    for (const QString& folderName : std::as_const(folderNames)) {
      BrowserNode folderNode;
      folderNode.type = BrowserNode::Type::ComponentFolder;
      folderNode.uid = folderName;
      folderNode.name = folderName;
      folderNode.occurrence = parentPath;
      folderNode.component = parentComponent;
      folderNode.hasEye = true;
      bool anyVisible = false;
      bool anyReached = false;
      for (const DocumentSnapshot::Occurrence& occurrence : occurrences) {
        if (occurrence.folder == folderName) {
          anyVisible = anyVisible || occurrence.visible;
          anyReached = anyReached || DocumentSnapshot::isolationReaches(snapshot.isolation, occurrence.path);
        }
      }
      folderNode.visible = anyVisible;
      folderNode.isolatedOut = !anyReached;
      QTreeWidgetItem* folderRow = addRow(parent, folderNode, QStringLiteral("folder"));
      if (!(shown && anyVisible && anyReached)) {
        setNameRole(folderRow, ColorRole::TextHidden);
      }
      placeGroup(folderRow, occurrences, folderName, shown, parentPath, parentComponent);
    }
    placeGroup(parent, occurrences, QString(), shown, parentPath, parentComponent);
  };
  m_hiddenWith.clear();
  m_hiddenParents.clear();
  place(rootItem, snapshot.occurrences, true, QString(), rootNode.uid);
  rootItem->setData(kName, kRadioRole, snapshot.activeComponent == rootNode.uid);
  markPolicy(rootItem, snapshot.component(rootNode.uid)); // mitcad#4042

  // The analyses kept in the document (mitcad#41), one shown at a time.
  m_analysisRows.clear();
  if (!snapshot.analyses.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::Analyses;
    folder.component = rootNode.uid;
    folder.name = tr("Analysis");
    QTreeWidgetItem* analyses = addRow(rootItem, folder, QStringLiteral("folder"));
    for (const QJsonValue& value : snapshot.analyses) {
      const QJsonObject analysis = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::Analysis;
      row.component = rootNode.uid;
      row.uid = analysis.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      row.visible = analysis.value(QStringLiteral("visible")).toBool();
      // Section, Print (mitcad#620) and Draft Analysis (mitcad#2166), each
      // with its icon.
      row.featureType = analysis.value(QStringLiteral("type")).toString();
      // An interference check is run, never shown (mitcad#2664).
      row.hasEye = analysisDrawn(row.featureType);
      m_analysisRows.insert(row.name, analysis);
      styleAnalysisRow(addRow(analyses, row, analysisIcon(row.featureType)), analysis);
    }
  }

  // Image references (mitcad#782): the root's Images folder, a row per
  // image with its light bulb; its tooltip names the file and the size.
  if (!snapshot.imageReferences.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::ImageReferences;
    folder.component = rootNode.uid;
    folder.name = tr("Images");
    QTreeWidgetItem* images = addRow(rootItem, folder, QStringLiteral("folder"));
    for (const QJsonValue& value : snapshot.imageReferences) {
      const QJsonObject image = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::ImageReference;
      row.component = rootNode.uid;
      row.uid = image.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      row.visible = image.value(QStringLiteral("visible")).toBool(true);
      row.hasEye = true;
      const QString error = mitcad::modelMessage(image.value(QStringLiteral("error")).toString());
      const QJsonArray size = image.value(QStringLiteral("size")).toArray();
      const QString file = image.value(QStringLiteral("file_name")).toString();
      const QString about = tr("%1 × %2 mm")
                                .arg(QString::number(size.at(0).toDouble(), 'f', 1),
                                     QString::number(size.at(1).toDouble(), 'f', 1));
      const QString tooltip = !error.isEmpty() ? QStringLiteral("%1: %2").arg(row.name, error)
                              : file.isEmpty() ? QStringLiteral("%1: %2").arg(row.name, about)
                                               : QStringLiteral("%1: %2, %3").arg(row.name, file, about);
      QTreeWidgetItem* item = addRow(images, row, QStringLiteral("image-reference"), tooltip);
      if (!error.isEmpty()) {
        setNameRole(item, ColorRole::ErrorText);
      } else if (!row.visible) {
        setNameRole(item, ColorRole::TextHidden);
      }
    }
  }

  // Point clouds (mitcad#2240): the root's Point Clouds folder, a row per
  // cloud with its light bulb; its tooltip names the file and the points.
  if (!snapshot.pointClouds.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::PointClouds;
    folder.component = rootNode.uid;
    folder.name = tr("Point Clouds");
    QTreeWidgetItem* clouds = addRow(rootItem, folder, QStringLiteral("folder"));
    for (const QJsonValue& value : snapshot.pointClouds) {
      const QJsonObject cloud = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::PointCloud;
      row.component = rootNode.uid;
      row.uid = cloud.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      row.visible = cloud.value(QStringLiteral("visible")).toBool(true);
      row.hasEye = true;
      const int count = cloud.value(QStringLiteral("count")).toInt();
      const int filePoints = cloud.value(QStringLiteral("file_points")).toInt(count);
      const QString file = cloud.value(QStringLiteral("file_name")).toString();
      QString about = tr("%n point(s)", nullptr, count);
      if (filePoints > count) {
        about = tr("%1 of the file's %2").arg(about).arg(filePoints);
      }
      const QString tooltip = file.isEmpty() ? QStringLiteral("%1: %2").arg(row.name, about)
                                             : QStringLiteral("%1: %2, %3").arg(row.name, file, about);
      QTreeWidgetItem* item = addRow(clouds, row, QStringLiteral("point-cloud"), tooltip);
      if (!row.visible) {
        setNameRole(item, ColorRole::TextHidden);
      }
    }
  }

  // Decals (mitcad#2244): the root's Decals folder, a row per decal with
  // its light bulb; its tooltip names the file and the size, or why its
  // face is not there.
  if (!snapshot.decals.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::Decals;
    folder.component = rootNode.uid;
    folder.name = tr("Decals");
    QTreeWidgetItem* decals = addRow(rootItem, folder, QStringLiteral("folder"));
    for (const QJsonValue& value : snapshot.decals) {
      const QJsonObject decal = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::Decal;
      row.component = rootNode.uid;
      row.uid = decal.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      row.visible = decal.value(QStringLiteral("visible")).toBool(true);
      row.hasEye = true;
      const QString error = mitcad::modelMessage(decal.value(QStringLiteral("error")).toString());
      const QString file = decal.value(QStringLiteral("file_name")).toString();
      const QString about = tr("%1 × %2 mm")
                                .arg(QString::number(decal.value(QStringLiteral("width")).toDouble(), 'f', 1),
                                     QString::number(decal.value(QStringLiteral("height")).toDouble(), 'f', 1));
      const QString tooltip = !error.isEmpty() ? QStringLiteral("%1: %2").arg(row.name, error)
                              : file.isEmpty() ? QStringLiteral("%1: %2").arg(row.name, about)
                                               : QStringLiteral("%1: %2, %3").arg(row.name, file, about);
      QTreeWidgetItem* item = addRow(decals, row, QStringLiteral("decal"), tooltip);
      if (!error.isEmpty()) {
        setNameRole(item, ColorRole::ErrorText);
      } else if (!row.visible) {
        setNameRole(item, ColorRole::TextHidden);
      }
    }
  }

  // Sketch blocks (mitcad#2110): the root's Sketch Blocks folder, a row per
  // block; its tooltip and the log say how many instances it has.
  if (!snapshot.sketchBlocks.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::SketchBlocks;
    folder.component = rootNode.uid;
    folder.name = tr("Sketch Blocks");
    QTreeWidgetItem* blocks = addRow(rootItem, folder, QStringLiteral("folder"));
    QStringList logged;
    for (const QJsonValue& value : snapshot.sketchBlocks) {
      const QJsonObject block = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::SketchBlock;
      row.component = rootNode.uid;
      row.uid = block.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      const int count = block.value(QStringLiteral("instances")).toInt();
      row.featureType = QString::number(count);
      addRow(blocks, row, QStringLiteral("insert-block"),
             tr("Block %1: %n instance(s)", nullptr, count).arg(row.name));
      logged << QStringLiteral("%1 (%2)").arg(row.name).arg(count);
    }
    const QString line = logged.join(QStringLiteral(", "));
    if (line != m_loggedSketchBlocks) {
      m_loggedSketchBlocks = line;
      qDebug().noquote() << QStringLiteral("Browser Sketch Blocks: %1").arg(line);
    }
  } else if (!m_loggedSketchBlocks.isEmpty()) {
    m_loggedSketchBlocks.clear();
    qDebug().noquote() << QStringLiteral("Browser Sketch Blocks: none");
  }

  // CAM (mitcad#1013): the root's CAM folder, a row per setup with its eye
  // (its toolpaths in the view), its operations in order under it, each
  // with its state's icon and the state in words in its tooltip; a
  // suppressed one dimmed, a setup whose work frame is not found red, and
  // an operation the last Generate could not compute (mitcad#2841).
  if (!snapshot.camSetups.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::CamFolder;
    folder.component = rootNode.uid;
    folder.name = tr("CAM");
    QTreeWidgetItem* cam = addRow(rootItem, folder, QStringLiteral("folder"));
    QStringList logged;
    QStringList profilesLogged;
    // The rows in the error's color, by path with their tooltips, for the
    // UI tests (mitcad#2891): "Browser CAM error rows: Root/CAM/B2/P1
    // (P1: Generate could not compute it: …)", or none.
    QStringList errorRows;
    // The setups marked for a changed crib, for the UI tests: "Browser CAM
    // crib changed: Setup 1 (T3)", or none.
    QStringList cribLogged;
    // The setups whose Stock Material asks to be seen to (mitcad#7215), for
    // the UI tests: "Browser CAM stock material: Setup 1 (The body …)", or
    // none.
    QStringList stockLogged;
    // The nests' sheets out of date, for the UI tests: "Browser CAM nest
    // out of date: Nest 1 S01", or none.
    QStringList nestLogged;
    // The patterns' folders, for the UI tests (PT2): "Browser CAM
    // patterns: Setup 1/Plates (3 copies, 50 mm apart along X, order by operation)".
    QStringList patternsLogged;
    // The operations whose drill is over their holes (mitcad#7220), for the
    // UI tests: "Browser CAM drill warnings: Setup 1/Drill 1 (Drill 1: the
    // Ø19.5 drill is over the tap drill …)", or none.
    QStringList drillsLogged;
    const auto logError = [&](QTreeWidgetItem* item) {
      errorRows << QStringLiteral("%1 (%2)").arg(m_nodes.value(item).path, item->toolTip(kName));
    };
    for (const QJsonValue& value : snapshot.camSetups) {
      const QJsonObject setup = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::CamSetup;
      row.component = rootNode.uid;
      row.uid = QString::number(setup.value(QStringLiteral("id")).toInt());
      row.name = setup.value(QStringLiteral("name")).toString();
      row.hasEye = true;
      row.visible = setup.value(QStringLiteral("visible")).toBool(true);
      const QJsonArray operations = setup.value(QStringLiteral("operations")).toArray();
      // The setup's own error (mitcad#2891): its work not found, or no
      // machine while it has an operation to compute, as Generate gives
      // it; the work's error where the answer has no setup error.
      const QJsonValue setupError = setup.value(QStringLiteral("error"));
      // In words, its lengths in the design's unit (mitcad#6495).
      const QString error = mitcad::cam::camMessage(
          mitcad::userText(setupError.isString() ? setupError.toString()
                                                 : setup.value(QStringLiteral("work"))
                                                       .toObject()
                                                       .value(QStringLiteral("error"))
                                                       .toString()),
          snapshot.lengthUnit);
      // Tools its operations cut with whose machine's crib now has other
      // values (Tool Library…, "crib changed"): the setup and those
      // operations in the warning's color until Update Tools from Crib….
      const QList<int> cribChanged =
          snapshot.camCribChanged.value(setup.value(QStringLiteral("machine")).toString());
      QStringList changedUsed;
      for (const QJsonValue& op : operations) {
        const int tool = op.toObject().value(QStringLiteral("tool")).toInt();
        const QString word = QStringLiteral("T%1").arg(tool);
        if (cribChanged.contains(tool) && !changedUsed.contains(word)) {
          changedUsed << word;
        }
      }
      QString tooltip = !error.isEmpty()
                            ? QStringLiteral("%1: %2").arg(row.name, error)
                            : tr("%1: %n operation(s)", nullptr, static_cast<int>(operations.size())).arg(row.name);
      if (!changedUsed.isEmpty()) {
        tooltip += QStringLiteral("\n") + tr("The machine's crib has other values for %1; Update Tools from Crib… "
                                             "in its menu shows them")
                                              .arg(changedUsed.join(QStringLiteral(", ")));
        cribLogged << QStringLiteral("%1 (%2)").arg(row.name, changedUsed.join(QLatin1Char(' ')));
      }
      // Its Stock Material's own warning, the setup panel's (mitcad#7215).
      const QString stockWarning = mitcad::cam::camMessage(
          mitcad::userText(setup.value(QStringLiteral("stock_material_now"))
                               .toObject()
                               .value(QStringLiteral("warning"))
                               .toString()),
          snapshot.lengthUnit);
      if (!stockWarning.isEmpty()) {
        tooltip += QLatin1Char('\n') + stockWarning;
        stockLogged << QStringLiteral("%1 (%2)").arg(row.name, stockWarning);
      }
      // A nest's sheet whose parts or lengths have changed since they were
      // nested (mitcad#7222): nothing moves until Nest Again.
      const QJsonArray nestChanges = setup.value(QStringLiteral("nest"))
                                         .toObject()
                                         .value(QStringLiteral("out_of_date"))
                                         .toArray();
      if (!nestChanges.isEmpty()) {
        QStringList reasons;
        for (const QJsonValue& reason : nestChanges) {
          reasons << mitcad::modelMessage(mitcad::userText(reason.toString()));
        }
        tooltip += QStringLiteral("\n") +
                   tr("%1 Nest Again in its menu lays the components out anew.").arg(reasons.join(QLatin1Char(' ')));
        nestLogged << row.name;
      }
      QTreeWidgetItem* setupItem = addRow(cam, row, QStringLiteral("cnc-setup"), tooltip);
      if (!error.isEmpty()) {
        setNameRole(setupItem, ColorRole::ErrorText);
        logError(setupItem);
      } else if (!changedUsed.isEmpty() || !stockWarning.isEmpty() || !nestChanges.isEmpty()) {
        setNameRole(setupItem, ColorRole::WarningText);
      } else if (!row.visible) {
        setNameRole(setupItem, ColorRole::TextHidden);
      }
      QStringList states;
      // A setup's blocks of manual G-code (mitcad#2506; a mill setup's
      // too, PT4) among its operations where the program writes them, after
      // the operation each follows (or first), as manual code in their
      // tooltip.
      const QJsonArray manual = mitcad::cam::manualHolder(setup).value(QStringLiteral("manual_code")).toArray();
      const QVector<int> manualPlaces = mitcad::cam::manualPlacesInOrder(setup);
      const auto addManual = [&](int after, QTreeWidgetItem* parent) {
        for (int b = 0; b < manualPlaces.size(); ++b) {
          if (manualPlaces.at(b) != after) {
            continue;
          }
          BrowserNode block;
          block.type = BrowserNode::Type::CamManualCode;
          block.component = rootNode.uid;
          block.uid = QStringLiteral("%1:%2").arg(row.uid).arg(b);
          block.name = manual.at(b).toObject().value(QStringLiteral("name")).toString();
          if (block.name.isEmpty()) {
            block.name = tr("Manual G-code");
          }
          block.camSetup = row.uid;
          addRow(parent, block, QStringLiteral("cnc-post"),
                 tr("%1: manual G-code, written as it is; neither simulated nor read back").arg(block.name));
          states << QStringLiteral("%1 manual").arg(block.name);
        }
      };
      addManual(0, setupItem);
      // Its toolpath patterns (PT1-PT2): a folder where a pattern's first
      // operation stands, its operations under it.
      const QJsonArray patterns = setup.value(QStringLiteral("patterns")).toArray();
      QHash<int, int> patternOf;
      for (int p = 0; p < patterns.size(); ++p) {
        for (const QJsonValue& member : patterns.at(p).toObject().value(QStringLiteral("operations")).toArray()) {
          patternOf.insert(member.toInt(), p);
        }
      }
      int openPattern = -1;
      QTreeWidgetItem* patternItem = nullptr;
      for (int at = 0; at < operations.size(); ++at) {
        const QJsonObject operation = operations.at(at).toObject();
        const int pattern = patternOf.value(operation.value(QStringLiteral("id")).toInt(), -1);
        if (pattern >= 0 && pattern != openPattern) {
          openPattern = pattern;
          const QJsonObject about = patterns.at(pattern).toObject();
          BrowserNode folderRow;
          folderRow.type = BrowserNode::Type::CamPattern;
          folderRow.component = rootNode.uid;
          folderRow.uid = QStringLiteral("%1:%2").arg(row.uid).arg(pattern);
          folderRow.name = about.value(QStringLiteral("name")).toString();
          folderRow.camSetup = row.uid;
          const QString patternError = mitcad::modelMessage(about.value(QStringLiteral("error")).toString());
          const QString warning = mitcad::modelMessage(about.value(QStringLiteral("warning")).toString());
          const bool patternSuppressed = about.value(QStringLiteral("suppressed")).toBool();
          const QString words = mitcad::cam::patternWords(about, snapshot.lengthUnit);
          QString patternTip = QStringLiteral("%1: %2").arg(folderRow.name, patternError.isEmpty() ? words : patternError);
          if (!warning.isEmpty()) {
            patternTip += QStringLiteral("\n") + warning;
          }
          if (patternSuppressed) {
            patternTip += QStringLiteral("\n") + tr("Suppressed: its operations are cut once, where they are");
          }
          const bool round = about.value(QStringLiteral("kind")).toObject().value(QStringLiteral("type")).toString() ==
                             QStringLiteral("circular");
          patternItem = addRow(setupItem, folderRow,
                               round ? QStringLiteral("circular-pattern") : QStringLiteral("rectangular-pattern"),
                               patternTip);
          if (!patternError.isEmpty()) {
            setNameRole(patternItem, ColorRole::ErrorText);
            logError(patternItem);
          } else if (patternSuppressed) {
            setNameRole(patternItem, ColorRole::TextHidden);
          } else if (!warning.isEmpty()) {
            setNameRole(patternItem, ColorRole::WarningText);
          }
          patternsLogged << QStringLiteral("%1/%2 (%3)").arg(row.name, folderRow.name,
                                                             patternSuppressed ? QStringLiteral("suppressed")
                                                                               : mitcad::cam::patternWords(about));
        } else if (pattern < 0) {
          openPattern = -1;
          patternItem = nullptr;
        }
        QTreeWidgetItem* opParent = patternItem != nullptr ? patternItem : setupItem;
        BrowserNode op;
        op.type = BrowserNode::Type::CamOperation;
        op.component = rootNode.uid;
        op.uid = QString::number(operation.value(QStringLiteral("id")).toInt());
        op.name = operation.value(QStringLiteral("name")).toString();
        op.camSetup = row.uid;
        op.camState = operation.value(QStringLiteral("state")).toString();
        // Its eye (S4b): its toolpath drawn or not, as its setup's.
        op.hasEye = true;
        op.visible = operation.value(QStringLiteral("visible")).toBool(true);
        const bool suppressed = op.camState == QStringLiteral("suppressed");
        // An operation the last Generate could not compute, while its
        // inputs are as they were then (mitcad#2841): red, the model's
        // reason in its tooltip.
        const bool failed = op.camState == QStringLiteral("failed");
        const QString icon = camOperationIcon(op.camState);
        const QString failure = mitcad::cam::camMessage(
            mitcad::userText(operation.value(QStringLiteral("error")).toString()), snapshot.lengthUnit);
        const QString words = op.camState == QStringLiteral("up_to_date")
                                  ? tr("toolpath up to date")
                              : op.camState == QStringLiteral("out_of_date")
                                  ? tr("out of date: the model or the operation changed; Generate computes it again")
                              : suppressed ? tr("suppressed: left out of the toolpaths and the program")
                              : failed     ? tr("Generate could not compute it: %1").arg(failure)
                                           : tr("not generated yet: Generate computes its toolpath");
        // An operation Generate refuses for its place (mitcad#2392: on the
        // main spindle after the sub-spindle's): red, the problem in words
        // in its tooltip.
        const QString problem = mitcad::modelMessage(operation.value(QStringLiteral("problem")).toString());
        const int opTool = operation.value(QStringLiteral("tool")).toInt();
        const bool toolChanged = cribChanged.contains(opTool);
        QString opTip = QStringLiteral("%1: %2").arg(op.name, problem.isEmpty() ? words : problem);
        if (toolChanged) {
          opTip += QStringLiteral("\n") + tr("Its tool T%1 has other values in the machine's crib: Update Tools "
                                             "from Crib… on its setup.")
                                              .arg(opTool);
        }
        // Its drill is larger than its holes (mitcad#7220): in the
        // warning's color, also in a design just opened.
        const QString drillOver = operation.value(QStringLiteral("warning")).toString();
        if (!drillOver.isEmpty()) {
          opTip += QStringLiteral("\n") + mitcad::cam::camMessage(mitcad::userText(drillOver), snapshot.lengthUnit);
          drillsLogged << QStringLiteral("%1/%2 (%3)")
                              .arg(row.name, op.name, logname::text(mitcad::agentText(drillOver)));
        }
        // Its thread is not the model's, or a Same Thread made before finds
        // other holes now (mitcad#7221): a warning until it is answered.
        QStringList told;
        for (const char* key : {"thread_notice", "holes_notice"}) {
          const QString message =
              operation.value(QLatin1String(key)).toObject().value(QStringLiteral("message")).toString();
          if (!message.isEmpty()) {
            told << message;
            opTip += QStringLiteral("\n") + mitcad::cam::camMessage(mitcad::userText(message), snapshot.lengthUnit);
          }
        }
        QTreeWidgetItem* opItem = addRow(opParent, op, icon, opTip);
        // Its tool under it (2026-12-12): which tool cuts it, without
        // opening it.
        {
          BrowserNode toolRow;
          toolRow.type = BrowserNode::Type::CamOperationTool;
          toolRow.component = rootNode.uid;
          toolRow.uid = op.uid;
          toolRow.camSetup = row.uid;
          const QString toolName = operation.value(QStringLiteral("tool_name")).toString();
          toolRow.name = toolName.isEmpty() ? QStringLiteral("T%1").arg(opTool)
                                            : QStringLiteral("T%1 %2").arg(opTool).arg(toolName);
          QTreeWidgetItem* toolItem =
              addRow(opItem, toolRow, QStringLiteral("cnc-tool-library"),
                     toolName.isEmpty() ? tr("T%1: not in the setup's machine's tools").arg(opTool)
                                        : tr("%1: the tool of %2").arg(toolRow.name, op.name));
          if (toolName.isEmpty() || toolChanged) {
            setNameRole(toolItem, ColorRole::WarningText);
          }
        }
        if (suppressed) {
          setNameRole(opItem, ColorRole::TextHidden);
        } else if (!problem.isEmpty() || failed) {
          setNameRole(opItem, ColorRole::ErrorText);
          logError(opItem);
        } else if (toolChanged || !drillOver.isEmpty() || !told.isEmpty()) {
          setNameRole(opItem, ColorRole::WarningText);
        } else if (!op.visible || !row.visible) {
          // Hidden, or its setup hidden: greyed as a hidden body.
          setNameRole(opItem, ColorRole::TextHidden);
        }
        // (A refusal about a place with its detail, on this line.)
        const QString reason = mitcad::agentText(
            !problem.isEmpty() ? operation.value(QStringLiteral("problem")).toString()
                               : operation.value(QStringLiteral("error")).toString());
        QString shownState = op.visible ? op.camState : op.camState + QStringLiteral(" hidden");
        if (!told.isEmpty()) {
          shownState += QStringLiteral(" warned: ") + told.join(QLatin1Char(' '));
        }
        states << (reason.isEmpty() ? QStringLiteral("%1 %2").arg(op.name, shownState)
                                    : QStringLiteral("%1 %2 (%3)").arg(op.name, shownState, reason));
        addManual(at + 1, opParent);
      }
      logged << QStringLiteral("%1 [%2]").arg(row.name, states.join(QStringLiteral(", ")));
      // A lathe setup's points profiles (mitcad#2767), after its
      // operations, each with its eye: drawn faint in the view while it
      // and its setup are shown. Edit or a double-click opens Points
      // Profile on it.
      QStringList shownProfiles;
      for (const QJsonValue& entry :
           setup.value(QStringLiteral("lathe")).toObject().value(QStringLiteral("profiles")).toArray()) {
        const QJsonObject profile = entry.toObject();
        BrowserNode points;
        points.type = BrowserNode::Type::CamPointsProfile;
        points.component = rootNode.uid;
        points.uid = QStringLiteral("%1:%2").arg(row.uid).arg(profile.value(QStringLiteral("id")).toInt());
        points.name = profile.value(QStringLiteral("name")).toString();
        points.camSetup = row.uid;
        points.hasEye = true;
        points.visible = profile.value(QStringLiteral("visible")).toBool(true);
        const int count = static_cast<int>(profile.value(QStringLiteral("points")).toArray().size());
        QTreeWidgetItem* item = addRow(setupItem, points, QStringLiteral("cnc-turn-finish"),
                                       tr("%1: points profile, %n point(s)", nullptr, count).arg(points.name));
        if (!points.visible) {
          setNameRole(item, ColorRole::TextHidden);
        }
        shownProfiles << (points.visible ? points.name : QStringLiteral("%1 hidden").arg(points.name));
      }
      if (!shownProfiles.isEmpty()) {
        profilesLogged << QStringLiteral("%1 [%2]").arg(row.name, shownProfiles.join(QStringLiteral(", ")));
      }
    }
    const QString line = QStringLiteral("Browser CAM: %1").arg(logged.join(QStringLiteral("; ")));
    if (line != m_loggedCam) {
      m_loggedCam = line;
      qDebug().noquote() << line;
    }
    // The patterns in a line of their own once there are some (PT2).
    const QString patternsLine = QStringLiteral("Browser CAM patterns: %1")
                                     .arg(patternsLogged.isEmpty() ? QStringLiteral("none")
                                                                   : patternsLogged.join(QStringLiteral("; ")));
    if (patternsLine != m_loggedCamPatterns && (!patternsLogged.isEmpty() || !m_loggedCamPatterns.isEmpty())) {
      m_loggedCamPatterns = patternsLine;
      qDebug().noquote() << patternsLine;
    }
    // The profiles in a line of their own, for UI tests (mitcad#2767).
    const QString profilesLine = QStringLiteral("Browser CAM points profiles: %1")
                                     .arg(profilesLogged.isEmpty() ? QStringLiteral("none")
                                                                   : profilesLogged.join(QStringLiteral("; ")));
    if (profilesLine != m_loggedCamProfiles) {
      m_loggedCamProfiles = profilesLine;
      qDebug().noquote() << profilesLine;
    }
    const QString errorsLine = QStringLiteral("Browser CAM error rows: %1")
                                   .arg(errorRows.isEmpty() ? QStringLiteral("none")
                                                            : errorRows.join(QStringLiteral("; ")));
    if (errorsLine != m_loggedCamErrors) {
      m_loggedCamErrors = errorsLine;
      qDebug().noquote() << errorsLine;
    }
    const QString nestLine = QStringLiteral("Browser CAM nest out of date: %1")
                                 .arg(nestLogged.isEmpty() ? QStringLiteral("none") : nestLogged.join(QStringLiteral(", ")));
    if (nestLine != m_loggedCamNest) {
      m_loggedCamNest = nestLine;
      qDebug().noquote() << nestLine;
    }
    const QString cribLine = QStringLiteral("Browser CAM crib changed: %1")
                                 .arg(cribLogged.isEmpty() ? QStringLiteral("none") : cribLogged.join(QStringLiteral(", ")));
    if (cribLine != m_loggedCamCrib) {
      m_loggedCamCrib = cribLine;
      qDebug().noquote() << cribLine;
    }
    const QString stockLine = QStringLiteral("Browser CAM stock material: %1")
                                  .arg(stockLogged.isEmpty() ? QStringLiteral("none")
                                                             : stockLogged.join(QStringLiteral("; ")));
    if (stockLine != m_loggedCamStock) {
      m_loggedCamStock = stockLine;
      qDebug().noquote() << stockLine;
    }
    const QString drillsLine = QStringLiteral("Browser CAM drill warnings: %1")
                                   .arg(drillsLogged.isEmpty() ? QStringLiteral("none")
                                                               : drillsLogged.join(QStringLiteral("; ")));
    if (drillsLine != m_loggedCamDrills && (!drillsLogged.isEmpty() || !m_loggedCamDrills.isEmpty())) {
      m_loggedCamDrills = drillsLine;
      qDebug().noquote() << drillsLine;
    }
  }

  // Annotations (mitcad#702; the measurement objects of mitcad#649): one
  // folder row that opens the Annotations window, where they are listed
  // and edited; its tooltip counts them and the broken ones. Its eye is
  // the folder's own (mitcad#2041), as the Bodies folder's (mitcad#1771):
  // off, the view draws none of them, their own light bulbs (the
  // Annotations window's) as they are; on, each follows its own. Greyed
  // while the view draws none of them.
  if (!snapshot.measurements.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::Measurements;
    folder.component = rootNode.uid;
    folder.name = tr("Annotations");
    folder.hasEye = true;
    folder.visible = snapshot.annotationsShown();
    // One whose picks are on features after the timeline marker is rolled
    // back with them (mitcad#1756: a sketch edited), not broken.
    int broken = 0;
    int rolledBack = 0;
    bool anyShown = false;
    for (const QJsonValue& value : snapshot.measurements) {
      const QJsonObject annotation = value.toObject();
      if (annotation.value(QStringLiteral("rolled_back")).toBool()) {
        ++rolledBack;
      } else if (annotation.contains(QStringLiteral("error"))) {
        ++broken;
      } else {
        anyShown = anyShown || annotation.value(QStringLiteral("visible")).toBool(true);
      }
    }
    const int count = static_cast<int>(snapshot.measurements.size());
    QString tooltip = broken > 0 ? tr("%n annotation(s), %1 broken", nullptr, count).arg(broken)
                                 : tr("%n annotation(s)", nullptr, count);
    if (rolledBack > 0) {
      tooltip += tr(", %n rolled back", nullptr, rolledBack);
    }
    QTreeWidgetItem* item = addRow(rootItem, folder, QStringLiteral("annotations"), tooltip);
    // Its level, logged as the feature rows log theirs (mitcad#1051).
    const QString path = m_nodes.value(item).path;
    const QString level = broken > 0 ? noticeLevelName(NoticeLevel::Warning) : QString();
    if (m_loggedLevels.value(path) != level) {
      m_loggedLevels.insert(path, level);
      qDebug().noquote() << QStringLiteral("Browser level %1: %2")
                                .arg(path, level.isEmpty() ? QStringLiteral("none") : level);
    }
    if (broken > 0) {
      // A broken annotation is a warning (mitcad#1040): the warning's
      // badge and colour.
      item->setIcon(kName, QIcon(new LinkedIconEngine(item->icon(kName), noticeIcon(NoticeLevel::Warning))));
    }
    if (broken > 0 && folder.visible) {
      setNameRole(item, noticeTextRole(NoticeLevel::Warning));
    } else if (!folder.visible || !anyShown) {
      // Hidden by its eye, or every one hidden by its own light bulb: the
      // view draws none, the row greyed as a Bodies folder's (mitcad#2041).
      setNameRole(item, ColorRole::TextHidden);
    }
    // Each on a row of its own (mitcad#8137), with its light bulb.
    for (const QJsonValue& value : snapshot.measurements) {
      const QJsonObject annotation = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::Annotation;
      row.component = rootNode.uid;
      row.uid = annotation.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      row.hasEye = true;
      row.visible = annotation.value(QStringLiteral("visible")).toBool(true);
      const bool gone = annotation.contains(QStringLiteral("error"));
      const bool later = annotation.value(QStringLiteral("rolled_back")).toBool();
      QTreeWidgetItem* one = addRow(item, row, QStringLiteral("annotations"),
                                    later  ? tr("%1, rolled back").arg(row.name)
                                    : gone ? tr("%1: what it is about is no longer in the design").arg(row.name)
                                           : row.name);
      if (gone && !later) {
        one->setIcon(kName, QIcon(new LinkedIconEngine(one->icon(kName), noticeIcon(NoticeLevel::Warning))));
      }
      if (!row.visible || !folder.visible || later) {
        setNameRole(one, ColorRole::TextHidden);
      }
    }
  }

  // The root's Notebook (mitcad#8137), always there.
  addNotebookRows(rootItem, snapshot, rootNode.uid, QString(), true);

  // Simulation studies (mitcad#1335): a folder of the root's, a row per
  // study with the warning's badge while its check finds problems (in
  // its tooltip), its supports and loads under it.
  if (!snapshot.simulationStudies.isEmpty() || !snapshot.unavailableStudies.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::SimulationStudies;
    folder.component = rootNode.uid;
    folder.name = tr("Simulation Studies");
    QTreeWidgetItem* studies = addRow(rootItem, folder, QStringLiteral("folder"));
    QStringList logged;
    QStringList studyMaterials; // mitcad#5925
    for (const QJsonValue& value : snapshot.simulationStudies) {
      const QJsonObject study = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::SimulationStudy;
      row.component = rootNode.uid;
      row.uid = study.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      const QStringList problems = snapshot.simulationProblems.value(row.uid);
      const QJsonArray supports = study.value(QStringLiteral("supports")).toArray();
      const QJsonArray loads = study.value(QStringLiteral("loads")).toArray();
      const qsizetype bodies = study.value(QStringLiteral("bodies")).toArray().size();
      // Its kind (mitcad#3277: thermal and thermal stress studies too).
      const QString studyKind = study.value(QStringLiteral("kind")).toString();
      QString tooltip =
          studyKind == QStringLiteral("thermal")
              ? tr("%1: thermal analysis of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          : studyKind == QStringLiteral("thermal_stress")
              ? tr("%1: thermal stress analysis of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          // Nonlinear studies (mitcad#3279).
          : studyKind == QStringLiteral("nonlinear")
              ? tr("%1: nonlinear analysis of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          // Topology studies (mitcad#3281).
          : studyKind == QStringLiteral("topology")
              ? tr("%1: topology optimization of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          // Print strength studies (mitcad#5986).
          : studyKind == QStringLiteral("print_strength")
              ? tr("%1: print strength of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          // Flow studies (mitcad#6074).
          : studyKind == QStringLiteral("aerodynamics")
              ? tr("%1: aircraft of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          : studyKind == QStringLiteral("propeller")
              ? tr("%1: propeller performance of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          : studyKind == QStringLiteral("wind_turbine")
              ? tr("%1: wind turbine performance of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          : studyKind == QStringLiteral("fan")
              ? tr("%1: fan performance of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          : studyKind == QStringLiteral("pump")
              ? tr("%1: pump performance of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          : studyKind == QStringLiteral("airflow")
              ? tr("%1: external flow around %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          // Cooling studies (mitcad#6431).
          : studyKind == QStringLiteral("cooling")
              ? tr("%1: cooling of %n body(s) by air", nullptr, static_cast<int>(bodies)).arg(row.name)
          // Fatigue studies (mitcad#6150): a static study's bodies.
          : studyKind == QStringLiteral("fatigue")
              ? tr("%1: fatigue under the loads of %2")
                    .arg(row.name,
                         study.value(QStringLiteral("fatigue")).toObject().value(QStringLiteral("study")).toString())
          // Vibration studies (mitcad#6433).
          : studyKind == QStringLiteral("vibration")
              ? tr("%1: vibration of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          // Drop studies (mitcad#6432).
          : studyKind == QStringLiteral("drop")
              ? tr("%1: drop test of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
          // Loudspeaker studies (mitcad#7998).
          : studyKind == QStringLiteral("loudspeaker")
              ? tr("%1: loudspeaker of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name)
              : tr("%1: static analysis of %n body(s)", nullptr, static_cast<int>(bodies)).arg(row.name);
      tooltip += problems.isEmpty() ? tr("; ready to solve")
                                    : tr("; not ready: %1").arg(problems.join(QStringLiteral("; ")));
      // A print strength study's lowest safety factors from its results
      // (mitcad#5986): the material's and the layer adhesion's.
      const QJsonObject printed = study.value(QStringLiteral("printed_results")).toObject();
      if (!printed.isEmpty()) {
        const auto lowest = [&printed](const char* key) {
          return QLocale().toString(
              printed.value(QLatin1String(key)).toObject().value(QStringLiteral("value")).toDouble(), 'f', 2);
        };
        tooltip += (printed.value(QStringLiteral("current")).toBool()
                        ? tr("; lowest safety factors: material %1, layer adhesion %2")
                        : tr("; lowest safety factors before the last change: material %1, layer adhesion %2"))
                       .arg(lowest("min_material_safety"), lowest("min_layer_safety"));
      }
      // A propeller's and a pump's headline numbers (mitcad#6074,
      // mitcad#6075), in the design's units.
      const simulate::Units flowUnits = simulate::unitsFor(snapshot.lengthUnit);
      const auto headline = [&](const char* results, std::initializer_list<std::pair<const char*, const char*>> keys) {
        const QJsonObject solved = study.value(QLatin1String(results)).toObject();
        if (solved.isEmpty()) {
          return;
        }
        QStringList numbers;
        for (const auto& [key, unit] : keys) {
          const QString name = QString::fromLatin1(key);
          numbers << QStringLiteral("%1 %2").arg(
              simulate::flowName(name, studyKind),
              simulate::flowText(name, solved.value(name).toDouble(), QString::fromUtf8(unit), flowUnits, studyKind));
        }
        tooltip += (solved.value(QStringLiteral("current")).toBool() ? QStringLiteral("; %1") : tr("; before the last change: %1"))
                       .arg(numbers.join(QStringLiteral(", ")));
      };
      headline("propeller_results", {{"thrust", "N"}, {"power", "W"}});
      headline("wind_turbine_results", {{"power", "W"}, {"torque", "N·m"}});
      headline("fan_results", {{"flow", "m³/h"}, {"pressure", "Pa"}, {"shaft_power", "W"}});
      headline("pump_results", {{"flow", "m³/h"}, {"head", "m"}, {"shaft_power", "W"}});
      // An airflow's drag, and whether it is held to published values (mitcad#6076).
      headline("airflow_results", {{"drag", "N"}});
      const QJsonObject airflow = study.value(QStringLiteral("airflow_results")).toObject();
      if (!airflow.isEmpty() && !airflow.value(QStringLiteral("checked")).toBool()) {
        tooltip += tr(" (not checked at this speed and size)");
      }
      // A fatigue study's verdict (mitcad#6150).
      const QJsonObject fatigue = study.value(QStringLiteral("fatigue_results")).toObject();
      if (!fatigue.isEmpty()) {
        tooltip += (fatigue.value(QStringLiteral("current")).toBool() ? QStringLiteral("; %1")
                                                                      : tr("; before the last change: %1"))
                       .arg(modelMessage(fatigue.value(QStringLiteral("verdict")).toString()));
      }
      // A vibration study's verdict (mitcad#6852).
      const QJsonObject vibration = study.value(QStringLiteral("vibration_results")).toObject();
      if (!vibration.isEmpty()) {
        tooltip += (vibration.value(QStringLiteral("current")).toBool() ? QStringLiteral("; %1")
                                                                        : tr("; before the last change: %1"))
                       .arg(modelMessage(vibration.value(QStringLiteral("verdict")).toString()));
      }
      // How low a loudspeaker plays (mitcad#7998): of the design as it is.
      const QJsonObject loudspeaker = study.value(QStringLiteral("loudspeaker_results")).toObject();
      if (const QJsonValue limit = loudspeaker.value(QStringLiteral("lower_limit")); limit.isDouble()) {
        tooltip += tr("; 3 dB down at %1")
                       .arg(simulate::flowText(QString(), limit.toDouble(), QStringLiteral("Hz"), flowUnits, studyKind));
        if (loudspeaker.value(QStringLiteral("out_of_date")).toBool()) {
          tooltip += tr("; the design changed since it was solved");
        }
      }
      // The materials it uses (mitcad#5925): each body's, an override
      // marked as the study's own; a flow study uses none.
      const QJsonArray bodyMaterials = simulate::isFlowKind(studyKind)
                                           ? QJsonArray()
                                           : study.value(QStringLiteral("body_materials")).toArray();
      QStringList materialWords;
      for (const QJsonValue& entry : bodyMaterials) {
        const QJsonObject material = entry.toObject();
        materialWords << (material.value(QStringLiteral("override")).toBool()
                              ? tr("%1 %2 (study's own)")
                              : tr("%1 %2"))
                             .arg(material.value(QStringLiteral("name")).toString(),
                                  material.value(QStringLiteral("material_name")).toString());
      }
      if (!materialWords.isEmpty()) {
        tooltip += tr("; materials: %1").arg(materialWords.join(QStringLiteral(", ")));
      }
      // Its Show eye (mitcad#5924): on while its results are in the view.
      row.hasEye = true;
      row.visible = row.uid == m_simulationResultsShown;
      QTreeWidgetItem* studyItem = addRow(studies, row, QStringLiteral("simulate-study"), tooltip);
      studyItem->setData(kName, kEyeTipRole,
                         row.visible ? tr("Hide the study's results") : tr("Show the study's results"));
      if (!problems.isEmpty()) {
        // What keeps it from being solved is a warning (mitcad#1040).
        studyItem->setIcon(kName,
                           QIcon(new LinkedIconEngine(studyItem->icon(kName), noticeIcon(NoticeLevel::Warning))));
        setNameRole(studyItem, noticeTextRole(NoticeLevel::Warning));
      }
      // Being solved (mitcad#6426).
      markSimulationWorking(studyItem, row.uid);
      QStringList items;
      const auto addItems = [&](const QJsonArray& list, const QString& kind) {
        for (const QJsonValue& entry : list) {
          const QJsonObject item = entry.toObject();
          BrowserNode itemRow;
          itemRow.type = BrowserNode::Type::SimulationItem;
          itemRow.component = rootNode.uid;
          itemRow.uid = item.value(QStringLiteral("name")).toString();
          itemRow.name = itemRow.uid;
          itemRow.feature = row.uid;
          itemRow.featureType = kind;
          const QString type = item.value(QStringLiteral("type")).toString();
          const QString icon = type == QStringLiteral("fixed") ? QStringLiteral("simulate-fixed")
                               : type == QStringLiteral("frictionless") ? QStringLiteral("simulate-frictionless")
                               : type == QStringLiteral("displacement") ? QStringLiteral("simulate-displacement")
                               : type == QStringLiteral("pressure") ? QStringLiteral("simulate-pressure")
                               : type == QStringLiteral("gravity") ? QStringLiteral("gravity")
                               : type == QStringLiteral("pin") ? QStringLiteral("simulate-pin")
                               : type == QStringLiteral("moment") ? QStringLiteral("simulate-moment")
                               : type == QStringLiteral("remote") ? QStringLiteral("simulate-remote")
                               : type == QStringLiteral("bearing") ? QStringLiteral("simulate-bearing")
                               : type == QStringLiteral("rotation") ? QStringLiteral("simulate-rotation")
                               : type == QStringLiteral("propeller") ? QStringLiteral("simulate-propeller")
                               : type == QStringLiteral("aircraft") ? QStringLiteral("simulate-aircraft-load")
                               : type == QStringLiteral("elastic") ? QStringLiteral("simulate-elastic")
                               : type == QStringLiteral("point_mass") ? QStringLiteral("simulate-point-mass")
                               : kind == QStringLiteral("support") ? QStringLiteral("simulate-fixed")
                               // A thermal condition (mitcad#3277): its type's icon.
                               : kind == QStringLiteral("thermal")
                                   ? QStringLiteral("simulate-") + QString(type).replace(QLatin1Char('_'), QLatin1Char('-'))
                                   : QStringLiteral("simulate-force");
          addRow(studyItem, itemRow, icon,
                 QStringLiteral("%1: %2").arg(itemRow.name, QString(type).replace(QLatin1Char('_'), QLatin1Char(' '))));
          items << QStringLiteral("%1 %2").arg(itemRow.name, type);
        }
      };
      // A row per body with the material the study uses for it
      // (mitcad#5925): "Body1: Steel", an override "Body1: Aluminum
      // (study's own)"; Edit opens Study Material on the body. uid the
      // body's, with its occurrence after a bar for a body placed in one.
      QStringList materialRows;
      for (const QJsonValue& entry : bodyMaterials) {
        const QJsonObject material = entry.toObject();
        const bool overridden = material.value(QStringLiteral("override")).toBool();
        const QString bodyName = material.value(QStringLiteral("name")).toString();
        const QString used = material.value(QStringLiteral("material_name")).toString();
        const QString own = material.value(QStringLiteral("own_name")).toString();
        const QString occurrence = material.value(QStringLiteral("occurrence")).toString();
        BrowserNode materialRow;
        materialRow.type = BrowserNode::Type::SimulationItem;
        materialRow.component = rootNode.uid;
        materialRow.uid = material.value(QStringLiteral("body")).toString() +
                          (occurrence.isEmpty() ? QString() : QStringLiteral("|") + occurrence);
        materialRow.name = overridden ? tr("%1: %2 (study's own)").arg(bodyName, used) : tr("%1: %2").arg(bodyName, used);
        materialRow.feature = row.uid;
        materialRow.featureType = QStringLiteral("material");
        addRow(studyItem, materialRow, QStringLiteral("material"),
               overridden ? tr("%1 uses %2 in this study only; its own material, %3, stays").arg(bodyName, used, own)
                          : tr("%1 uses its own material, %2").arg(bodyName, used));
        materialRows << QStringLiteral("%1 %2%3").arg(bodyName, used,
                                                      overridden ? QStringLiteral(" study's own") : QString());
      }
      studyMaterials << QStringLiteral("%1 [%2]").arg(row.name, materialRows.join(QStringLiteral(", ")));
      addItems(supports, QStringLiteral("support"));
      addItems(loads, QStringLiteral("load"));
      // Its load cases under the loads (mitcad#6149), each with its loads
      // and their factors: Load Cases on the case.
      for (const QJsonValue& entry : study.value(QStringLiteral("load_cases")).toArray()) {
        const QJsonObject loadCase = entry.toObject();
        const QString loadsText = simulate::loadCaseLoads(loadCase);
        BrowserNode caseRow;
        caseRow.type = BrowserNode::Type::SimulationItem;
        caseRow.component = rootNode.uid;
        caseRow.uid = loadCase.value(QStringLiteral("name")).toString();
        caseRow.name = tr("%1: %2").arg(caseRow.uid, loadsText);
        caseRow.feature = row.uid;
        caseRow.featureType = QStringLiteral("load_case");
        addRow(studyItem, caseRow, QStringLiteral("simulate-load-cases"),
               tr("%1: a load case with %2").arg(caseRow.uid, loadsText));
        items << QStringLiteral("%1 case (%2)").arg(caseRow.uid, loadsText);
      }
      addItems(study.value(QStringLiteral("thermal")).toArray(), QStringLiteral("thermal"));
      // Its contacts between bodies (mitcad#3283): found automatically or
      // added by hand, a suppressed one grey as a suppressed feature.
      for (const QJsonValue& entry : study.value(QStringLiteral("contacts")).toArray()) {
        const QJsonObject contact = entry.toObject();
        BrowserNode contactRow;
        contactRow.type = BrowserNode::Type::SimulationItem;
        contactRow.component = rootNode.uid;
        contactRow.uid = contact.value(QStringLiteral("name")).toString();
        contactRow.name = contactRow.uid;
        contactRow.feature = row.uid;
        contactRow.featureType = QStringLiteral("contact");
        const bool suppressed = contact.value(QStringLiteral("suppressed")).toBool();
        const bool automatic = contact.value(QStringLiteral("automatic")).toBool();
        // Its type (mitcad#3278): bonded, or one that opens and slides.
        QString type = contact.value(QStringLiteral("type")).toString();
        if (type.isEmpty()) {
          type = QStringLiteral("bonded");
        }
        const QString typeText =
            type == QStringLiteral("separating")     ? tr("separating contact")
            : type == QStringLiteral("frictionless") ? tr("frictionless contact")
            : type == QStringLiteral("friction")
                ? tr("friction contact, coefficient %1")
                      .arg(QString::number(contact.value(QStringLiteral("friction")).toDouble(), 'g', 4))
                : tr("bonded contact");
        // A body touching itself (mitcad#8099).
        const bool self = simulate::touchesItself(contact);
        QString tip = automatic ? tr("%1: %2, found automatically").arg(contactRow.name, typeText)
                      : self    ? tr("%1: %2, body touching itself").arg(contactRow.name, typeText)
                                : tr("%1: %2").arg(contactRow.name, typeText);
        if (suppressed) {
          tip += tr("; suppressed");
        }
        QTreeWidgetItem* contactItem = addRow(studyItem, contactRow, QStringLiteral("contact-set"), tip);
        if (suppressed) {
          setNameRole(contactItem, ColorRole::TextHidden);
        }
        items << QStringLiteral("%1 %2%3%4").arg(contactRow.name, type, self ? QStringLiteral(" self") : QString(),
                                                 suppressed ? QStringLiteral(" suppressed") : QString());
      }
      // Its bolts (mitcad#3278): a bolt body or a connector, preloaded.
      for (const QJsonValue& entry : study.value(QStringLiteral("bolts")).toArray()) {
        const QJsonObject bolt = entry.toObject();
        BrowserNode boltRow;
        boltRow.type = BrowserNode::Type::SimulationItem;
        boltRow.component = rootNode.uid;
        boltRow.uid = bolt.value(QStringLiteral("name")).toString();
        boltRow.name = boltRow.uid;
        boltRow.feature = row.uid;
        boltRow.featureType = QStringLiteral("bolt");
        const bool suppressed = bolt.value(QStringLiteral("suppressed")).toBool();
        const bool connector = bolt.value(QStringLiteral("bolt")).toString() == QStringLiteral("connector");
        const bool force = bolt.value(QStringLiteral("preload")).toString() != QStringLiteral("shortening");
        QString tip = connector ? tr("%1: bolt connector").arg(boltRow.name) : tr("%1: bolt body").arg(boltRow.name);
        tip += force ? tr(", preloaded by a force") : tr(", preloaded by a shortening");
        // Found by Find Bolts (mitcad#3355): its size.
        if (bolt.value(QStringLiteral("automatic")).toBool()) {
          const QString size =
              bolt.value(QStringLiteral("nominal")).toObject().value(QStringLiteral("designation")).toString();
          tip += size.isEmpty() ? tr("; found automatically") : tr("; %1, found automatically").arg(size);
        }
        if (suppressed) {
          tip += tr("; suppressed");
        }
        QTreeWidgetItem* boltItem = addRow(studyItem, boltRow, QStringLiteral("build-fasteners"), tip);
        if (suppressed) {
          setNameRole(boltItem, ColorRole::TextHidden);
        }
        items << QStringLiteral("%1 %2%3").arg(boltRow.name,
                                               connector ? QStringLiteral("connector") : QStringLiteral("bolt"),
                                               suppressed ? QStringLiteral(" suppressed") : QString());
      }
      // Its plastic bodies (mitcad#3354): a row each with its law, the
      // warning's badge on one without a law (in its tooltip, in words).
      for (const QJsonValue& entry : study.value(QStringLiteral("plastic_bodies")).toArray()) {
        const QJsonObject plastic = entry.toObject();
        BrowserNode plasticRow;
        plasticRow.type = BrowserNode::Type::SimulationItem;
        plasticRow.component = rootNode.uid;
        plasticRow.uid = plastic.value(QStringLiteral("body")).toString();
        plasticRow.name = plastic.value(QStringLiteral("name")).toString();
        if (plasticRow.name.isEmpty()) {
          plasticRow.name = plasticRow.uid;
        }
        plasticRow.feature = row.uid;
        plasticRow.featureType = QStringLiteral("plastic");
        const QString law = plastic.value(QStringLiteral("law")).toString();
        const bool fromMaterial = plastic.value(QStringLiteral("from_material")).toBool();
        const QString problem = plastic.value(QStringLiteral("problem")).toString();
        const QString lawText = law == QStringLiteral("bilinear")
                                    ? (fromMaterial ? tr("bilinear hardening from the material's yield strength")
                                                    : tr("bilinear hardening"))
                                : law == QStringLiteral("curve")
                                    ? (fromMaterial ? tr("hardening along the material's stress–strain curve")
                                                    : tr("hardening along the study's stress–strain curve"))
                                    : tr("no law");
        QString tip = tr("%1: plastic, %2").arg(plasticRow.name, lawText);
        if (!problem.isEmpty()) {
          tip += tr("; %1").arg(modelMessage(problem));
        }
        QTreeWidgetItem* plasticItem = addRow(studyItem, plasticRow, QStringLiteral("material"), tip);
        if (!problem.isEmpty()) {
          // A body that cannot yield as asked is a warning (mitcad#1040).
          plasticItem->setIcon(kName, QIcon(new LinkedIconEngine(plasticItem->icon(kName),
                                                                 noticeIcon(NoticeLevel::Warning))));
          setNameRole(plasticItem, noticeTextRole(NoticeLevel::Warning));
        }
        items << QStringLiteral("%1 plastic %2%3%4")
                     .arg(plasticRow.name, law.isEmpty() ? QStringLiteral("none") : law,
                          fromMaterial ? QStringLiteral(" material") : QString(),
                          problem.isEmpty() ? QString() : QStringLiteral(" warning"));
      }
      // Its beams and shells (mitcad#4809): a row each, how it is modeled
      // and the BUILD joints at it in the tooltip.
      for (const QJsonValue& entry : study.value(QStringLiteral("idealised_bodies")).toArray()) {
        const QJsonObject member = entry.toObject();
        BrowserNode memberRow;
        memberRow.type = BrowserNode::Type::SimulationItem;
        memberRow.component = rootNode.uid;
        memberRow.uid = member.value(QStringLiteral("body")).toString();
        memberRow.name = member.value(QStringLiteral("name")).toString();
        if (memberRow.name.isEmpty()) {
          memberRow.name = memberRow.uid;
        }
        memberRow.feature = row.uid;
        memberRow.featureType = QStringLiteral("member");
        const bool shell = member.value(QStringLiteral("as")).toString() == QStringLiteral("shell");
        QString tip;
        if (shell) {
          const double thickness = member.value(QStringLiteral("thickness")).toDouble();
          tip = thickness > 0.0
                    ? tr("%1: shell, %2 mm thick").arg(memberRow.name, QString::number(thickness, 'g', 6))
                    : tr("%1: shell, as thick as its sheet metal").arg(memberRow.name);
        } else {
          tip = member.value(QStringLiteral("pinned")).toBool() ? tr("%1: beam, pinned ends").arg(memberRow.name)
                                                                : tr("%1: beam").arg(memberRow.name);
        }
        QStringList joints;
        for (const QJsonValue& jointValue : member.value(QStringLiteral("joints")).toArray()) {
          const QJsonObject joint = jointValue.toObject();
          const QString other = joint.value(QStringLiteral("other")).toString();
          const QString connection = joint.value(QStringLiteral("connection")).toString();
          const QString how = connection == QStringLiteral("pinned")    ? tr("pinned")
                              : connection == QStringLiteral("sliding") ? tr("sliding")
                                                                        : tr("rigid");
          joints << tr("%1 %2 to %3").arg(joint.value(QStringLiteral("joint")).toString(), how, other);
        }
        if (!joints.isEmpty()) {
          tip += tr("; joints: %1").arg(joints.join(QStringLiteral(", ")));
        }
        addRow(studyItem, memberRow, QStringLiteral("build-joint-butt"), tip);
        items << QStringLiteral("%1 %2").arg(memberRow.name, shell ? QStringLiteral("shell") : QStringLiteral("beam"));
      }
      // An aircraft (mitcad#6073): its surfaces, each control surface with the
      // one it is hinged to, its fuselage and the weights that are not
      // modeled; the names are the study's own.
      const QJsonObject aircraft = study.value(QStringLiteral("aerodynamics")).toObject();
      const auto addAircraftRow = [&](const QString& id, const QString& name, const QString& icon, const QString& tip,
                                      const QString& said) {
        BrowserNode part;
        part.type = BrowserNode::Type::SimulationItem;
        part.component = rootNode.uid;
        part.uid = id;
        part.name = name;
        part.feature = row.uid;
        part.featureType = QStringLiteral("aircraft");
        addRow(studyItem, part, icon, tip);
        items << said;
      };
      for (const QJsonValue& entry : aircraft.value(QStringLiteral("surfaces")).toArray()) {
        const QString name = entry.toObject().value(QStringLiteral("name")).toString();
        const QString role = entry.toObject().value(QStringLiteral("role")).toString();
        addAircraftRow(QStringLiteral("surface:") + name, name, QStringLiteral("aircraft-surfaces"),
                       (role == QStringLiteral("wing")        ? tr("%1: a wing")
                        : role == QStringLiteral("tailplane") ? tr("%1: a tailplane")
                                                              : tr("%1: a fin"))
                           .arg(name),
                       QStringLiteral("%1 %2").arg(name, role));
      }
      for (const QJsonValue& entry : aircraft.value(QStringLiteral("controls")).toArray()) {
        const QString name = entry.toObject().value(QStringLiteral("name")).toString();
        const QString on = entry.toObject().value(QStringLiteral("surface")).toString();
        addAircraftRow(QStringLiteral("control:") + name, name, QStringLiteral("aircraft-controls"),
                       tr("%1: a control surface on %2").arg(name, on),
                       QStringLiteral("%1 %2").arg(name, entry.toObject().value(QStringLiteral("kind")).toString()));
      }
      if (!aircraft.value(QStringLiteral("fuselage")).toArray().isEmpty()) {
        addAircraftRow(QStringLiteral("fuselage:"), tr("Fuselage"), QStringLiteral("aircraft-surfaces"),
                       tr("The fuselage: it adds drag and takes from the stability"), QStringLiteral("fuselage"));
      }
      for (const QJsonValue& entry : aircraft.value(QStringLiteral("added_masses")).toArray()) {
        const QString name = entry.toObject().value(QStringLiteral("name")).toString();
        const double mass = entry.toObject().value(QStringLiteral("mass")).toDouble();
        addAircraftRow(QStringLiteral("weight:") + name, name, QStringLiteral("aircraft-balance"),
                       tr("%1: %2 g, not modeled").arg(name, QLocale().toString(1000.0 * mass, 'f', 0)),
                       QStringLiteral("%1 weight").arg(name));
      }
      // A flow study's kept results (mitcad#6123): Compare Results on one.
      for (const QJsonValue& entry : study.value(QStringLiteral("kept_results")).toArray()) {
        BrowserNode keptRow;
        keptRow.type = BrowserNode::Type::SimulationItem;
        keptRow.component = rootNode.uid;
        keptRow.uid = entry.toString();
        keptRow.name = keptRow.uid;
        keptRow.feature = row.uid;
        keptRow.featureType = QStringLiteral("kept_result");
        addRow(studyItem, keptRow, QStringLiteral("simulate-keep"),
               tr("%1: a kept result of %2 with the parameters it was solved with").arg(keptRow.name, row.name));
        items << QStringLiteral("%1 kept").arg(keptRow.name);
      }
      logged <<QStringLiteral("%1 [%2] %3").arg(row.name, items.join(QStringLiteral(", ")),
                                                  problems.isEmpty() ? QStringLiteral("ready")
                                                                     : QStringLiteral("not ready"));
    }
    // Those this run cannot open (mitcad#7998): in the design as they are,
    // said on the row itself.
    for (const QJsonValue& value : snapshot.unavailableStudies) {
      BrowserNode row;
      row.type = BrowserNode::Type::SimulationStudy;
      row.component = rootNode.uid;
      row.uid = value.toObject().value(QStringLiteral("name")).toString();
      //: A simulation study's row in the Browser; %1 its name.
      row.name = tr("%1 (cannot be opened here)").arg(row.uid);
      row.unavailable = true;
      QTreeWidgetItem* item = addRow(studies, row, QStringLiteral("simulate-study"), unavailableStudyText(row.uid));
      setNameRole(item, ColorRole::TextHidden);
      logged << QStringLiteral("%1 [] cannot be opened").arg(row.uid);
    }
    // "Browser simulation: Study1 [Wall fixed, Tip force] ready"
    const QString line = QStringLiteral("Browser simulation: %1").arg(logged.join(QStringLiteral("; ")));
    if (line != m_loggedSimulation) {
      m_loggedSimulation = line;
      qDebug().noquote() << line;
    }
    // "Browser simulation materials: Study1 [Body1 Steel, Body2 Aluminum
    // study's own]" (mitcad#5925).
    const QString materialsLine =
        QStringLiteral("Browser simulation materials: %1").arg(studyMaterials.join(QStringLiteral("; ")));
    if (materialsLine != m_loggedSimulationMaterials) {
      m_loggedSimulationMaterials = materialsLine;
      qDebug().noquote() << materialsLine;
    }
  }

  // Motion studies and contact sets (mitcad#454), folders of their own
  // beside the Joints.
  if (!snapshot.motionStudies.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::MotionStudies;
    folder.component = rootNode.uid;
    folder.name = tr("Motion Studies");
    QTreeWidgetItem* studies = addRow(rootItem, folder, QStringLiteral("folder"));
    for (const QJsonValue& value : snapshot.motionStudies) {
      const QJsonObject study = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::MotionStudy;
      row.component = rootNode.uid;
      row.uid = study.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      QStringList keyed;
      for (const QJsonValue& key : study.value(QStringLiteral("keys")).toArray()) {
        const QJsonObject k = key.toObject();
        keyed << QStringLiteral("%1 %2").arg(k.value(QStringLiteral("joint_name")).toString(),
                                             k.value(QStringLiteral("motion")).toString());
      }
      addRow(studies, row, QStringLiteral("motion-study"),
             tr("%1: %2 steps; keys: %3")
                 .arg(row.name)
                 .arg(study.value(QStringLiteral("steps")).toInt())
                 .arg(keyed.isEmpty() ? tr("none") : keyed.join(QStringLiteral(", "))));
    }
  }
  if (!snapshot.contactSets.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::ContactSets;
    folder.component = rootNode.uid;
    folder.name = tr("Contact Sets");
    QTreeWidgetItem* sets = addRow(rootItem, folder, QStringLiteral("folder"));
    for (const QJsonValue& value : snapshot.contactSets) {
      const QJsonObject set = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::ContactSet;
      row.component = rootNode.uid;
      row.uid = set.value(QStringLiteral("name")).toString();
      row.name = row.uid;
      QStringList names;
      for (const QJsonValue& occurrence : set.value(QStringLiteral("occurrences")).toArray()) {
        names << occurrence.toObject().value(QStringLiteral("name")).toString();
      }
      const bool suppressed = set.value(QStringLiteral("suppressed")).toBool();
      QTreeWidgetItem* item =
          addRow(sets, row, QStringLiteral("contact-set"),
                 tr("%1: %2%3").arg(row.name, names.join(QStringLiteral(", ")),
                                    suppressed ? tr(" (suppressed)") : QString()));
      if (suppressed) {
        setNameRole(item, ColorRole::TextHidden);
      }
    }
  }
  // Saved Positions of the assembly (mitcad#3705), beside the motion
  // studies: a row per Position, which a double-click shows; renamed and
  // deleted as the other rows are.
  if (!snapshot.assemblyPositions.isEmpty()) {
    BrowserNode folder;
    folder.type = BrowserNode::Type::Positions;
    folder.component = rootNode.uid;
    folder.name = tr("Positions");
    QTreeWidgetItem* positions = addRow(rootItem, folder, QStringLiteral("folder"));
    for (const QJsonValue& value : snapshot.assemblyPositions) {
      const QJsonObject position = value.toObject();
      BrowserNode row;
      row.type = BrowserNode::Type::Position;
      row.component = rootNode.uid;
      row.uid = QString::number(position.value(QStringLiteral("id")).toInt());
      row.name = position.value(QStringLiteral("name")).toString();
      QStringList kept;
      for (const QJsonValue& joint : position.value(QStringLiteral("joints")).toArray()) {
        const QJsonObject j = joint.toObject();
        const QString motion = QStringLiteral("%1 %2").arg(j.value(QStringLiteral("name")).toString(),
                                                           j.value(QStringLiteral("motion")).toString());
        const QString in = j.value(QStringLiteral("occurrence_name")).toString();
        kept << (in.isEmpty() ? motion : tr("%1 in %2").arg(motion, in));
      }
      for (const QJsonValue& parameter : position.value(QStringLiteral("parameters")).toArray()) {
        kept << parameter.toObject().value(QStringLiteral("name")).toString();
      }
      const int users = static_cast<int>(position.value(QStringLiteral("users")).toArray().size());
      addRow(positions, row, QStringLiteral("position"),
             tr("%1: keeps %2; %n sketch(es) project in it", nullptr, users)
                 .arg(row.name, kept.isEmpty() ? tr("nothing") : kept.join(QStringLiteral(", "))));
    }
  }

  // The design's purchased items (mitcad#5005): the Purchased Items folder
  // as the root's last row, apart from the modeled parts, a row per item in
  // the quiet text's color (its designation, and its quantity when more
  // than 1); an item turned off (quantity 0) grayed, one whose expressions
  // give nothing in the error's color. No folder without items.
  {
    QStringList logged;
    if (!snapshot.purchasedItems.isEmpty()) {
      BrowserNode folder;
      folder.type = BrowserNode::Type::PurchasedItems;
      folder.component = rootNode.uid;
      folder.name = tr("Purchased Items");
      QTreeWidgetItem* items =
          addRow(rootItem, folder, QStringLiteral("folder"),
                 tr("Bought but not modeled: rows of the Bill of Materials after the components"));
      for (const QJsonValue& value : snapshot.purchasedItems) {
        const QJsonObject purchased = value.toObject();
        BrowserNode row;
        row.type = BrowserNode::Type::PurchasedItem;
        row.component = rootNode.uid;
        row.uid = purchased.value(QStringLiteral("designation")).toString();
        const QJsonValue count =
            purchased.value(QStringLiteral("value")).toObject().value(QStringLiteral("quantity"));
        const qint64 quantity = count.isDouble() ? count.toInteger() : -1;
        row.name = quantity > 1 ? tr("%1 × %2").arg(row.uid).arg(quantity) : row.uid;
        const QString error = mitcad::modelMessage(purchased.value(QStringLiteral("error")).toString());
        const QString partNumber = purchased.value(QStringLiteral("part_number")).toString();
        QString about = error.isEmpty() ? tr("Quantity %1").arg(quantity) : error;
        if (!partNumber.isEmpty()) {
          about = tr("%1, part number %2").arg(about, partNumber);
        }
        QTreeWidgetItem* item = addRow(items, row, QStringLiteral("parts-list"),
                                       QStringLiteral("%1: %2").arg(row.uid, about));
        if (!error.isEmpty()) {
          setNameRole(item, ColorRole::ErrorText);
        } else if (quantity == 0) {
          setNameRole(item, ColorRole::TextHidden);
        } else {
          setNameRole(item, ColorRole::TextSecondary);
        }
        logged << row.name;
      }
      if (rootItem->indexOfChild(items) == rootItem->childCount() - 1) {
        logged.prepend(QStringLiteral("(last row of the root)"));
      }
    }
    // For the UI tests: the folder's rows, or none.
    const QString line = QStringLiteral("Browser purchased items: %1")
                             .arg(logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral("; ")));
    if (line != m_loggedPurchasedItems) {
      m_loggedPurchasedItems = line;
      qDebug().noquote() << line;
    }
  }
}

void BrowserPanel::restoreRows(const QSet<QString>& selected, const QString& current) {
  QTreeWidgetItem* currentRow = nullptr;
  QTreeWidgetItem* keptRow = nullptr;  // the renamed row under its old key
  QTreeWidgetItem* movedRow = nullptr; // or under a new one, by its new name in its old place
  const bool renaming = !m_renamed.key.isEmpty();
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    const QString key = keyOf(node);
    if (selected.contains(key)) {
      (*it)->setSelected(true);
    }
    if (currentRow == nullptr && !current.isEmpty() && key == current) {
      currentRow = *it;
    }
    if (!renaming) {
      continue;
    }
    if (keptRow == nullptr && key == m_renamed.key) {
      keptRow = *it;
    }
    const BrowserNode& was = m_renamed.node;
    if (movedRow == nullptr && node.type == was.type && node.name == was.name &&
        node.component == was.component && node.occurrence == was.occurrence &&
        node.selectionSet == was.selectionSet &&
        ((*it)->parent() != nullptr ? keyOf(nodeOf((*it)->parent())) : QString()) == m_renamed.parentKey) {
      movedRow = *it;
    }
  }
  if (renaming) {
    if (keptRow == nullptr && movedRow != nullptr) {
      if (selected.contains(m_renamed.key)) {
        movedRow->setSelected(true);
      }
      if (current == m_renamed.key) {
        currentRow = movedRow;
      }
    }
    // Done once the new name is shown or the row is gone; kept while the
    // row still has its old name (the rename not run yet).
    if (keptRow == nullptr || nodeOf(keptRow).name == m_renamed.node.name) {
      m_renamed = RenamedRow();
    }
  }
  if (currentRow != nullptr) {
    // Current without a change to the selection, which is restored above,
    // and without scrolling to it: the rebuild keeps its scroll position
    // (nor later, when a hidden Browser is shown).
    const bool autoScroll = m_tree->hasAutoScroll();
    m_tree->setAutoScroll(false);
    m_tree->setCurrentItem(currentRow, kName, QItemSelectionModel::NoUpdate);
    m_tree->setAutoScroll(autoScroll);
  }
}

void BrowserPanel::setMakeMarkers(const QHash<QString, QString>& markers) {
  if (markers == m_makeMarkers) {
    return;
  }
  m_makeMarkers = markers;
  applyMakeMarkers();
  emit rowsRestyled(); // the AppKit outline's markers (mitcad#1352)
}

void BrowserPanel::setCommentMarks(const QVector<std::pair<BrowserNode, QString>>& marks) {
  QHash<QString, QString> byKey;
  for (const auto& [node, tip] : marks) {
    byKey.insert(keyOf(node), tip);
  }
  if (byKey == m_commentMarks) {
    return;
  }
  m_commentMarks = byKey;
  applyCommentMarks();
}

void BrowserPanel::applyCommentMarks() {
  // Nothing marked now nor before: no walk over the rows.
  if (m_commentMarks.isEmpty() && m_loggedCommentMarks.isEmpty()) {
    return;
  }
  // Not a rename: the tree's itemChanged is the name's.
  const QSignalBlocker blocker(m_tree);
  QStringList logged;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    const QString tip = m_commentMarks.isEmpty() ? QString() : m_commentMarks.value(keyOf(it.value()));
    if (it.key()->data(kName, kCommentsRole).toString() != tip) {
      it.key()->setData(kName, kCommentsRole, tip.isEmpty() ? QVariant() : QVariant(tip));
    }
    if (!tip.isEmpty()) {
      logged << it.value().path;
    }
  }
  logged.sort();
  const QString line = logged.join(QStringLiteral(" | "));
  if (line != m_loggedCommentMarks) {
    m_loggedCommentMarks = line;
    qDebug().noquote() << QStringLiteral("Browser comment marks: %1").arg(line.isEmpty() ? QStringLiteral("none") : line);
  }
  m_tree->viewport()->update();
}

void BrowserPanel::setAnalysisNotes(const QHash<QString, AnalysisNote>& notes) {
  if (notes == m_analysisNotes) {
    return;
  }
  m_analysisNotes = notes;
  applyAnalysisNotes();
  emit rowsRestyled(); // the AppKit outline's row (mitcad#1352)
}

void BrowserPanel::applyAnalysisNotes() {
  // Not a rename: the tree's itemChanged is the name's.
  const QSignalBlocker blocker(m_tree);
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (it.value().type != BrowserNode::Type::Analysis) {
      continue;
    }
    const auto analysis = m_analysisRows.constFind(it.value().uid);
    if (analysis != m_analysisRows.cend()) {
      styleAnalysisRow(it.key(), analysis.value());
    }
  }
  logRowColours();
  m_tree->viewport()->update();
}

void BrowserPanel::styleAnalysisRow(QTreeWidgetItem* item, const QJsonObject& analysis) {
  const QString name = analysis.value(QStringLiteral("name")).toString();
  const QString type = analysis.value(QStringLiteral("type")).toString();
  const QString error = mitcad::modelMessage(analysis.value(QStringLiteral("error")).toString());
  const QString kind = isSurfaceAnalysis(type)           ? surfaceAnalysisTitle(type) // mitcad#2517
                       : type == QStringLiteral("print") ? tr("Print Analysis")
                       : type == QStringLiteral("draft") ? tr("Draft Analysis")
                       : type == QStringLiteral("point_cloud_deviation") ? tr("Point Cloud Deviation") // mitcad#2240
                       : type == QStringLiteral("min_radius")            ? tr("Minimum Radius")        // mitcad#2518
                       : type == QStringLiteral("minimum_distance")      ? tr("Minimum Distance")      // mitcad#2519
                       : type == QStringLiteral("accessibility") ? tr("Accessibility Analysis") // mitcad#2638
                       : type == QStringLiteral("interference")          ? tr("Interference")          // mitcad#2664
                       : type == QStringLiteral("thickness")             ? tr("Thickness Analysis")    // mitcad#2639
                       : type == QStringLiteral("curvature_comb")        ? tr("Curvature Comb")        // mitcad#3636
                       : type == QStringLiteral("symmetry")              ? tr("Symmetry Check")        // mitcad#3867
                       : type == QStringLiteral("surface_type")  ? tr("Surface Type Analysis") // mitcad#5960
                       : type == QStringLiteral("tolerance_stack") ? tr("Tolerance Stack") // mitcad#7237
                       : type == QStringLiteral("manufacturing") ? tr("Manufacturing Check")   // mitcad#7292
                                                                         : tr("Section Analysis");
  const QIcon icon = themeIcon(analysisIcon(type));
  // A plane that cannot be found stays the error it is (mitcad#1230).
  AnalysisNote note = error.isEmpty() ? m_analysisNotes.value(name) : AnalysisNote{};
  // A kept check over a motion whose result may be another one now
  // (mitcad#7238): what it was made of has changed.
  if (error.isEmpty() && analysis.value(QStringLiteral("changed")).toBool()) {
    note = {true, tr("The design has changed since this check: run it again")};
    qDebug().noquote() << QStringLiteral("Browser analysis %1: the design has changed since").arg(name);
  }
  // The model's reason names what is missing by its id (a body, a face, a
  // plane): the row says it in words, the reason goes to the log
  // (mitcad#4158; docs/ui-conventions.md, "What a text says").
  QString tooltip =
      error.isEmpty() ? QStringLiteral("%1: %2").arg(name, kind)
                      : tr("%1: something it uses is not there at the timeline marker").arg(name);
  if (!error.isEmpty() && m_loggedAnalysisErrors.value(name) != error) {
    m_loggedAnalysisErrors.insert(name, error);
    qDebug().noquote() << QStringLiteral("Browser analysis %1 not shown: %2")
                              .arg(name, logname::text(analysis.value(QStringLiteral("error")).toString()));
  }
  if (!note.text.isEmpty()) {
    tooltip += QLatin1Char('\n') + note.text;
  }
  item->setToolTip(kName, tooltip);
  if (!error.isEmpty()) {
    item->setIcon(kName, icon);
    setNameRole(item, ColorRole::ErrorText);
  } else if (note.warning) {
    // The warning's badge and colour, as a feature row's (mitcad#1040).
    item->setIcon(kName, QIcon(new LinkedIconEngine(icon, noticeIcon(NoticeLevel::Warning))));
    setNameRole(item, noticeTextRole(NoticeLevel::Warning));
  } else {
    item->setIcon(kName, icon);
    // An interference check is never shown, and not dimmed (mitcad#2664).
    if (!analysis.value(QStringLiteral("visible")).toBool() && analysisDrawn(type)) {
      setNameRole(item, ColorRole::TextHidden);
    } else {
      clearNameRole(item);
    }
  }
  const QString path = m_nodes.value(item).path;
  QString logged = QStringLiteral("none");
  if (!note.text.isEmpty()) {
    logged = QStringLiteral("%1 %2").arg(note.warning ? noticeLevelName(NoticeLevel::Warning)
                                                      : noticeLevelName(NoticeLevel::Information),
                                         QString(note.text).replace(QLatin1Char('\n'), QStringLiteral(" | ")));
  }
  if (m_loggedAnalysisNotes.value(path, QStringLiteral("none")) != logged) {
    m_loggedAnalysisNotes.insert(path, logged);
    qDebug().noquote() << QStringLiteral("Browser analysis note %1: %2").arg(path, logged);
  }
}

void BrowserPanel::applyMakeMarkers() {
  // Not a rename: the tree's itemChanged is the name's.
  const QSignalBlocker blocker(m_tree);
  QStringList logged;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (it.value().type != BrowserNode::Type::Body) {
      continue;
    }
    const QString tip = m_makeMarkers.value(it.value().uid);
    if (it.key()->data(kName, kMakeRole).toString() != tip) {
      it.key()->setData(kName, kMakeRole, tip.isEmpty() ? QVariant() : QVariant(tip));
    }
    if (!tip.isEmpty()) {
      logged << QStringLiteral("%1: %2").arg(it.value().path, tip);
    }
  }
  logged.sort();
  const QString line = logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(" | "));
  if (line != m_loggedMakeMarkers) {
    m_loggedMakeMarkers = line;
    qDebug().noquote() << QStringLiteral("Browser Make markers: %1").arg(line);
  }
  m_tree->viewport()->update();
}

namespace {

// An occurrence path ("O1/O4", "" the root) in words, as its Browser rows
// name it (mitcad#3288): the occurrences' names from the root down,
// "Frame:1/Bracket:2", which tells repeated names apart; the root
// component's name for "".
QString occurrenceWords(const DocumentSnapshot& snapshot, const QString& path) {
  if (path.isEmpty()) {
    return snapshot.componentName(QStringLiteral("C0"));
  }
  QStringList names;
  const QVector<DocumentSnapshot::Occurrence>* level = &snapshot.occurrences;
  for (const QString& uid : path.split(QLatin1Char('/'), Qt::SkipEmptyParts)) {
    const DocumentSnapshot::Occurrence* found = nullptr;
    for (const DocumentSnapshot::Occurrence& occurrence : *level) {
      if (occurrence.uid == uid) {
        found = &occurrence;
        break;
      }
    }
    if (found == nullptr) {
      break;
    }
    names << found->name;
    level = &found->children;
  }
  return names.join(QLatin1Char('/'));
}

// One end of a geometry link (mitcad#3288): a feature at an occurrence.
QString linkEnd(const QString& feature, const QString& occurrence) {
  return feature + QLatin1Char('@') + occurrence;
}

} // namespace

void BrowserPanel::applyGeometryLinks(const DocumentSnapshot& snapshot) {
  // Each end's counterparts: whether this end uses the other one's
  // geometry (else the other uses this end's), the other feature and its
  // occurrence.
  struct Counterpart {
    bool endUses = false;
    QString feature;
    QString occurrence;
  };
  QHash<QString, QVector<Counterpart>> ends;
  QHash<QString, QString> endFeature; // the end's feature, by its key
  QHash<QString, QSet<QString>> endBodies; // the bodies its references name
  for (const DocumentSnapshot::Feature& feature : snapshot.features) {
    for (const DocumentSnapshot::GeometryLink& link : feature.geometryLinks) {
      const QString user = linkEnd(feature.uid, link.target);
      const QString used = linkEnd(link.feature, link.source);
      ends[user].append({true, link.feature, link.source});
      ends[used].append({false, feature.uid, link.target});
      endFeature.insert(user, feature.uid);
      endFeature.insert(used, link.feature);
      if (!link.body.isEmpty()) {
        endBodies[used].insert(link.body);
      }
    }
  }
  // The rows each end may be shown by: its feature's own (a sketch's, a
  // construction feature's or a feature's row, wherever the arrangement
  // lists it), else a body's or the occurrence's row. Members' rows of
  // selection sets stand for their items and are left out.
  QHash<QString, QVector<QTreeWidgetItem*>> own;
  QHash<QString, QVector<QTreeWidgetItem*>> bodyRows; // by body uid @ occurrence
  QHash<QString, QTreeWidgetItem*> occurrenceRows;
  if (!ends.isEmpty()) {
    for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
      const BrowserNode& node = it.value();
      if (node.isSetMember()) {
        continue;
      }
      switch (node.type) {
      case BrowserNode::Type::Sketch:
      case BrowserNode::Type::Datum:
      case BrowserNode::Type::Feature:
        if (ends.contains(linkEnd(node.uid, node.occurrence))) {
          own[linkEnd(node.uid, node.occurrence)].append(it.key());
        }
        break;
      case BrowserNode::Type::Body:
        bodyRows[linkEnd(node.uid, node.occurrence)].append(it.key());
        break;
      case BrowserNode::Type::Component:
        occurrenceRows.insert(node.occurrence, it.key());
        break;
      default:
        break;
      }
    }
  }
  // `stored`: the name as it is, for the log (mitcad#7050).
  const auto nameOf = [&snapshot](const QString& uid, bool stored) {
    const DocumentSnapshot::Feature* feature = snapshot.feature(uid);
    return feature == nullptr ? QString() : stored ? feature->name : feature->shownName();
  };
  QHash<QTreeWidgetItem*, QStringList> lines;
  QHash<QTreeWidgetItem*, QStringList> storedLines;
  for (auto end = ends.cbegin(); end != ends.cend(); ++end) {
    const QString feature = endFeature.value(end.key());
    const QString occurrence = end.key().mid(feature.size() + 1);
    QVector<QTreeWidgetItem*> rows = own.value(end.key());
    const bool standIn = rows.isEmpty();
    if (standIn) {
      // No row of its own in this arrangement (a feature listed nowhere,
      // a rolled-back sketch): the body its geometry is on, the bodies it
      // made, else its occurrence's row.
      QStringList bodies = endBodies.value(end.key()).values();
      if (bodies.isEmpty()) {
        for (auto body = snapshot.bodies.cbegin(); body != snapshot.bodies.cend(); ++body) {
          if (body.key().section(QLatin1Char('.'), 0, 0) == feature) {
            bodies << body.key();
          }
        }
      }
      for (const QString& body : std::as_const(bodies)) {
        rows += bodyRows.value(linkEnd(body, occurrence));
      }
      if (rows.isEmpty() && occurrenceRows.contains(occurrence)) {
        rows.append(occurrenceRows.value(occurrence));
      }
    }
    const auto saidOf = [&](bool stored) {
      const QString name = nameOf(feature, stored);
      QStringList said;
      for (const Counterpart& other : end.value()) {
        const QString otherName = nameOf(other.feature, stored);
        if (otherName.isEmpty() || name.isEmpty()) {
          continue;
        }
        const QString where = occurrenceWords(snapshot, other.occurrence);
        said << (standIn ? (other.endUses ? tr("%1 uses %2 in %3") : tr("%1 is used by %2 in %3"))
                               .arg(name, otherName, where)
                         : (other.endUses ? tr("Uses %1 in %2") : tr("Used by %1 in %2")).arg(otherName, where));
      }
      return said;
    };
    const QStringList said = saidOf(false);
    const QStringList stored = saidOf(true);
    for (QTreeWidgetItem* row : std::as_const(rows)) {
      lines[row] += said;
      storedLines[row] += stored;
    }
  }
  // Not a rename: the tree's itemChanged is the name's.
  const QSignalBlocker blocker(m_tree);
  QStringList logged;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    QStringList said = lines.value(it.key());
    said.removeDuplicates();
    said.sort();
    const QString tip = said.join(QLatin1Char('\n'));
    if (it.key()->data(kName, kGeometryLinksRole).toString() != tip) {
      it.key()->setData(kName, kGeometryLinksRole, tip.isEmpty() ? QVariant() : QVariant(tip));
    }
    if (!tip.isEmpty()) {
      QStringList stored = storedLines.value(it.key());
      stored.removeDuplicates();
      stored.sort();
      logged << QStringLiteral("%1: %2").arg(it.value().path, stored.join(QStringLiteral("; ")));
    }
  }
  // For UI tests: every marked row with its lines, when they change
  // ("Browser geometry links: Root/B:1/Sketches/Sketch2: Uses Extrude1 in
  // A:1 | ...").
  logged.sort();
  const QString line = logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(" | "));
  if (line != m_loggedGeometryLinks) {
    m_loggedGeometryLinks = line;
    qDebug().noquote() << QStringLiteral("Browser geometry links: %1").arg(line);
  }
}

void BrowserPanel::changeEvent(QEvent* event) {
  QWidget::changeEvent(event);
  if (event->type() == QEvent::PaletteChange || event->type() == QEvent::StyleChange) {
    // A pre-made component palette's bars in the new theme's values
    // (mitcad#3134).
    if (isDarkPalette(m_tree->palette()) != m_componentColorsDark) {
      refreshComponentColors();
    }
    m_tree->viewport()->update();
    logRowColours();
  }
}

void BrowserPanel::hideEvent(QHideEvent* event) {
  QWidget::hideEvent(event);
  // The PlaceWatcher logs as the panel shows. Without this a design closed
  // and opened again from the Start page logged no row, as each was where it
  // was, and a UI test waiting for one since its mark never saw it.
  m_logged.clear();
}

void BrowserPanel::takeComponentColors() {
  m_componentColorsDark = isDarkPalette(m_tree->palette());
  m_componentColors.clear();
  m_componentColors.insert(QStringLiteral("C0"), componentRowColor(m_colorComponents, QStringLiteral("C0")));
  const QHash<QString, int> indices = componentColorIndices(m_colorComponents);
  for (const DocumentSnapshot::Component& component : std::as_const(m_colorComponents)) {
    m_componentColors.insert(component.uid, componentRowColor(m_colorComponents, component.uid, m_componentColorsDark,
                                                              indices.value(component.uid, -1)));
  }
}

void BrowserPanel::refreshComponentColors() {
  takeComponentColors();
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (!it.key()->data(kName, kComponentColorRole).isValid()) {
      continue; // a row without a bar (the design's own rows)
    }
    // A variants' family row takes the family's colour, every other row its
    // component's (as rebuild gives them).
    const BrowserNode& node = it.value();
    const QString owner = node.type == BrowserNode::Type::ComponentVariants ? node.uid : node.component;
    if (const QColor bar = m_componentColors.value(owner); bar.isValid()) {
      it.key()->setData(kName, kComponentColorRole, QVariant::fromValue(bar));
    }
  }
  m_tree->viewport()->update();
  logComponentColors();
}

void BrowserPanel::logRowColours() {
  // By role, in a fixed order; at most a dozen paths each.
  const std::pair<ColorRole, const char*> roles[] = {{ColorRole::TextHidden, "hidden"},
                                                     {ColorRole::ErrorText, "error"},
                                                     {ColorRole::WarningText, "warning"},
                                                     {ColorRole::SuccessText, "success"},
                                                     {ColorRole::InfoText, "info"},
                                                     // Purchased items (mitcad#5005).
                                                     {ColorRole::TextSecondary, "secondary"}};
  QHash<int, QStringList> paths;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (const QVariant role = it.key()->data(kName, kTextRole); role.isValid()) {
      paths[role.toInt()] << it.value().path;
    }
  }
  // A group's paths, sorted, at most a dozen.
  const auto listed = [](QStringList rows) {
    rows.sort();
    constexpr qsizetype kMost = 12;
    if (rows.size() > kMost) {
      const qsizetype more = rows.size() - kMost;
      rows = rows.mid(0, kMost);
      rows << QStringLiteral("%1 more").arg(more);
    }
    return rows.join(QStringLiteral(", "));
  };
  QStringList groups;
  QList<int> known;
  for (const auto& [role, word] : roles) {
    known << static_cast<int>(role);
    const QStringList rows = paths.value(static_cast<int>(role));
    if (rows.isEmpty()) {
      continue;
    }
    // A hidden row's name in the grey of the layout (mitcad#4676): the
    // Docked rows' TextHiddenDocked (an active component's tinted header
    // and a selected row on the selection's band keep TextHidden,
    // BrowserDelegate::shownNameRole, mitcad#4723).
    // A purchased item's in the quiet text's role (mitcad#6416).
    const ColorRole drawn = role == ColorRole::TextHidden      ? m_tree->hiddenNameRole()
                            : role == ColorRole::TextSecondary ? quietTextRole()
                                                               : role;
    groups << QStringLiteral("%1 %2: %3").arg(QLatin1String(word), nameColor(drawn, m_tree).name(), listed(rows));
  }
  // A value that is none of these (mitcad#1143: another role's data under
  // kTextRole once painted a transparent row's name red): "unknown <n>".
  QList<int> unknown;
  for (auto it = paths.cbegin(); it != paths.cend(); ++it) {
    if (!known.contains(it.key())) {
      unknown << it.key();
    }
  }
  std::sort(unknown.begin(), unknown.end());
  for (const int value : unknown) {
    groups << QStringLiteral("unknown %1: %2").arg(value).arg(listed(paths.value(value)));
  }
  const QString line = QStringLiteral("Browser row colours: %1, %2")
                           .arg(isDarkPalette(rowsPalette(m_tree)) ? QStringLiteral("dark") : QStringLiteral("light"),
                                groups.isEmpty() ? QStringLiteral("none") : groups.join(QStringLiteral("; ")));
  if (line != m_loggedRowColours) {
    m_loggedRowColours = line;
    qDebug().noquote() << line;
  }
}

void BrowserPanel::logComponentColors() {
  // In the tree's order: the component and occurrence rows and the body
  // rows, each with its bar's colour ("none" for every row while None is
  // chosen in Component colors, mitcad#4122: no bar is drawn).
  QStringList rows;
  const bool shown = componentColorsShown();
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = m_nodes.value(*it);
    if (node.type != BrowserNode::Type::Component && node.type != BrowserNode::Type::Body) {
      continue;
    }
    const QColor bar = shown ? (*it)->data(kName, kComponentColorRole).value<QColor>() : QColor();
    rows << QStringLiteral("%1 %2").arg(node.path, bar.isValid() ? bar.name() : QStringLiteral("none"));
  }
  const QString line = QStringLiteral("Browser colors: %1")
                           .arg(rows.isEmpty() ? QStringLiteral("none") : rows.join(QStringLiteral(", ")));
  if (line != m_loggedComponentColors) {
    m_loggedComponentColors = line;
    qDebug().noquote() << line;
  }
}

void BrowserPanel::styleOriginRows(QTreeWidgetItem* folder) {
  const auto style = [](QTreeWidgetItem* item, bool greyed) {
    if (greyed) {
      setNameRole(item, ColorRole::TextHidden);
    } else {
      clearNameRole(item);
    }
  };
  const bool greyed = !m_originShown || !m_originsKindShown;
  style(folder, greyed);
  // The root's planes, axes and point while another component is active
  // (mitcad#3322): greyed as they are drawn pale, and not selected by a
  // click, so that no input takes them for the active component's own;
  // selectable while the active input takes another component's origin
  // (mitcad#6000, the joint family's origins).
  const bool aside = m_rootOriginAside && !m_otherOriginsTaken;
  for (int i = 0; i < folder->childCount(); ++i) {
    QTreeWidgetItem* row = folder->child(i);
    style(row, greyed || aside);
    row->setFlags(aside ? row->flags() & ~Qt::ItemIsSelectable : row->flags() | Qt::ItemIsSelectable);
    row->setToolTip(kName, aside ? tr("%1 of the root's origin: activate %2 to pick it")
                                       .arg(row->text(kName), m_rootOriginName)
                                 : QString());
  }
}

void BrowserPanel::setOtherOriginsTaken(bool on) {
  if (on == m_otherOriginsTaken) {
    return;
  }
  m_otherOriginsTaken = on;
  // The root's Origin folder, restyled in place.
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    if (node.type == BrowserNode::Type::Origin && node.occurrence.isEmpty()) {
      styleOriginRows(*it);
      break;
    }
  }
  if (m_rootOriginAside) {
    qDebug().noquote() << QStringLiteral("Browser root origin rows: %1")
                              .arg(on ? QStringLiteral("selectable for the input")
                                      : QStringLiteral("set aside"));
  }
}

void BrowserPanel::collapseAll() {
  foldBelowTop(true);
  qDebug().noquote() << QStringLiteral("Browser collapsed all");
}

BrowserPanel::Branch BrowserPanel::branchOf(const BrowserNode& node) const {
  const QString key = keyOf(node);
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (keyOf(it.value()) == key) {
      if (!BrowserTree::hasBranch(it.key())) {
        return Branch::None;
      }
      return it.key()->isExpanded() ? Branch::Open : Branch::Folded;
    }
  }
  return Branch::None;
}

void BrowserPanel::setBranchOpen(const BrowserNode& node, bool open) {
  const QString key = keyOf(node);
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (keyOf(it.value()) == key) {
      m_tree->foldRow(it.key(), open);
      return;
    }
  }
}

QTreeWidgetItem* BrowserPanel::activationRowOf(const QString& component, const QString& occurrence) const {
  if (component.isEmpty()) {
    return nullptr;
  }
  // A row whose parents are all open and none hidden: in sight, scrolled
  // there or not.
  const auto inSight = [](const QTreeWidgetItem* row) {
    if (row->isHidden()) {
      return false;
    }
    for (const QTreeWidgetItem* parent = row->parent(); parent != nullptr; parent = parent->parent()) {
      if (parent->isHidden() || !parent->isExpanded()) {
        return false;
      }
    }
    return true;
  };
  QTreeWidgetItem* first = nullptr;
  QTreeWidgetItem* firstInSight = nullptr;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    // The component's own rows (a selection set's links stand for them).
    if (node.type != BrowserNode::Type::Component || node.isSetMember() || node.uid != component) {
      continue;
    }
    if (node.occurrence == occurrence) {
      return *it;
    }
    if (first == nullptr) {
      first = *it;
    }
    if (firstInSight == nullptr && inSight(*it)) {
      firstInSight = *it;
    }
  }
  return firstInSight != nullptr ? firstInSight : first;
}

QString BrowserPanel::foldForActivation(ComponentActivationAction action, const QString& previous,
                                        const QString& previousOccurrence, const QString& target,
                                        const QString& targetOccurrence) {
  QTreeWidgetItem* const targetRow = activationRowOf(target, targetOccurrence);
  if (targetRow == nullptr) {
    return QString();
  }
  const QString resolved = nodeOf(targetRow).occurrence;
  const bool collapsePrevious = activationCollapsesPrevious(action);
  const bool collapseTarget = activationCollapsesTarget(action);
  const bool expandTarget = activationExpandsTarget(action);
  if (!collapsePrevious && !collapseTarget && !expandTarget) {
    return resolved; // None
  }
  QTreeWidgetItem* previousRow =
      collapsePrevious && previous != target ? activationRowOf(previous, previousOccurrence) : nullptr;
  if (previousRow == targetRow) {
    previousRow = nullptr;
  }
  const auto within = [](const QTreeWidgetItem* row, const QTreeWidgetItem* ancestor) {
    for (const QTreeWidgetItem* at = row; at != nullptr; at = at->parent()) {
      if (at == ancestor) {
        return true;
      }
    }
    return false;
  };
  const auto isRoot = [this](const QTreeWidgetItem* row) {
    const BrowserNode node = nodeOf(row);
    return node.type == BrowserNode::Type::Component && node.occurrence.isEmpty() && !node.isSetMember();
  };
  // The rows above Target (its folders and components), which stay open.
  QSet<const QTreeWidgetItem*> path;
  for (const QTreeWidgetItem* parent = targetRow->parent(); parent != nullptr; parent = parent->parent()) {
    path.insert(parent);
  }

  int folded = 0;
  int opened = 0;
  const bool wasBuilding = m_building;
  m_building = true; // one log line for all, not one per row
  // A row's state, remembered over rebuilds as a fold control's; a leaf row
  // has none to change.
  const auto setOpen = [this, &folded, &opened](QTreeWidgetItem* row, bool open) {
    if (!BrowserTree::hasBranch(row)) {
      return;
    }
    noteFold(keyOf(nodeOf(row)), open, true);
    if (row->isExpanded() != open) {
      row->setExpanded(open);
      ++(open ? opened : folded);
    }
  };
  // Folds `branch` and every row under it, but Target's own branch (which
  // gets Target's action) and the rows on the path to Target; the root's own
  // row stays open.
  const std::function<void(QTreeWidgetItem*, bool)> fold = [&](QTreeWidgetItem* row, bool top) {
    if (row == targetRow && !top) {
      return;
    }
    setOpen(row, path.contains(row) || (top && isRoot(row)));
    for (int i = 0; i < row->childCount(); ++i) {
      fold(row->child(i), false);
    }
  };
  // Opens `branch` and every row under it, but `kept` (Previous within
  // Target), which is folded with its rows.
  const std::function<void(QTreeWidgetItem*, QTreeWidgetItem*)> expand = [&](QTreeWidgetItem* row,
                                                                              QTreeWidgetItem* kept) {
    if (row == kept) {
      fold(row, true);
      return;
    }
    setOpen(row, true);
    for (int i = 0; i < row->childCount(); ++i) {
      expand(row->child(i), kept);
    }
  };

  const bool previousInTarget = previousRow != nullptr && within(previousRow, targetRow);
  if (previousRow != nullptr && !(previousInTarget && expandTarget)) {
    // Siblings: Previous's whole branch. Previous holding Target: its other
    // branches, the rows between them open. Within a folding Target: the
    // same as Target's fold, which follows.
    fold(previousRow, true);
  }
  if (collapseTarget) {
    fold(targetRow, true);
  } else if (expandTarget) {
    expand(targetRow, previousInTarget ? previousRow : nullptr);
  }
  // Target's row in sight.
  for (QTreeWidgetItem* parent = targetRow->parent(); parent != nullptr; parent = parent->parent()) {
    setOpen(parent, true);
  }
  m_building = wasBuilding;
  m_tree->scrollToItem(targetRow);
  qDebug().noquote() << QStringLiteral("Browser activation action %1: %2 to %3, %4 folded, %5 opened")
                            .arg(componentActivationActionId(action),
                                 previousRow != nullptr ? nodeOf(previousRow).path : QStringLiteral("-"),
                                 nodeOf(targetRow).path)
                            .arg(folded)
                            .arg(opened);
  emit contentHeightChanged();
  QTimer::singleShot(0, this, &BrowserPanel::logLayout);
  return resolved;
}

QVector<SelectionItem> BrowserPanel::bodyRowItems() const {
  QVector<SelectionItem> items;
  QSet<QString> seen;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    if (node.type != BrowserNode::Type::Body || node.isSetMember()) {
      continue;
    }
    const SelectionItem item = node.item();
    if (item.isValid() && !seen.contains(itemKey(item))) {
      seen.insert(itemKey(item));
      items.append(item);
    }
  }
  return items;
}

namespace {

// The item's own row in the tree (not a selection set's link), the first
// of several; null when it has none.
QTreeWidgetItem* ownRowOf(QTreeWidget* tree, const SelectionItem& item,
                          const std::function<BrowserNode(const QTreeWidgetItem*)>& nodeOf) {
  const QString wanted = itemKey(item);
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    if (!node.isSetMember() && node.item().isValid() && itemKey(node.item()) == wanted) {
      return *it;
    }
  }
  return nullptr;
}

} // namespace

QStringList BrowserPanel::keysAbove(const SelectionItem& item) const {
  QStringList keys;
  const QTreeWidgetItem* row = ownRowOf(m_tree, item, [this](const QTreeWidgetItem* at) { return nodeOf(at); });
  for (const QTreeWidgetItem* parent = row != nullptr ? row->parent() : nullptr; parent != nullptr;
       parent = parent->parent()) {
    keys << keyOf(nodeOf(parent));
  }
  return keys;
}

QVector<BrowserPanel::OpenedRow> BrowserPanel::openAbove(const SelectionItem& item) {
  QTreeWidgetItem* row = ownRowOf(m_tree, item, [this](const QTreeWidgetItem* at) { return nodeOf(at); });
  QVector<OpenedRow> opened;
  if (row == nullptr) {
    return opened;
  }
  QVector<QTreeWidgetItem*> folded;
  for (QTreeWidgetItem* parent = row->parent(); parent != nullptr; parent = parent->parent()) {
    if (!parent->isExpanded()) {
      folded.prepend(parent);
    }
  }
  // Through the fold controls' path (BrowserTree::foldRow): the open state
  // is remembered over rebuilds, and the card's height follows. Opening
  // forgets who folded the row, so that is read first.
  for (QTreeWidgetItem* parent : std::as_const(folded)) {
    const QString key = keyOf(nodeOf(parent));
    opened.append(OpenedRow{key, m_userFolds.contains(key)});
    m_tree->foldRow(parent, true);
  }
  return opened;
}

void BrowserPanel::foldRowKeys(const QVector<OpenedRow>& rows) {
  for (auto row = rows.crbegin(); row != rows.crend(); ++row) {
    for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
      if (keyOf(nodeOf(*it)) != row->key) {
        continue;
      }
      // A row the user folded meanwhile is the user's.
      if ((*it)->isExpanded()) {
        m_tree->foldRow(*it, false);
        if (!(*it)->isExpanded()) {
          // The fold control's path noted a fold of the user's.
          noteFold(row->key, false, row->byUser);
        }
      }
      break;
    }
  }
}

QString BrowserPanel::rowPathOf(const QString& key) const {
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    if (keyOf(node) == key) {
      return node.path;
    }
  }
  return QString();
}

void BrowserPanel::noteFold(const QString& key, bool expanded, bool byUser) {
  m_expanded.insert(key, expanded);
  if (!expanded && byUser) {
    m_userFolds.insert(key, true);
  } else {
    m_userFolds.remove(key);
  }
}

QTreeWidgetItem* BrowserPanel::foldedOver(QTreeWidgetItem* row) const {
  QTreeWidgetItem* shown = row;
  for (QTreeWidgetItem* parent = row->parent(); parent != nullptr; parent = parent->parent()) {
    if (!parent->isExpanded() && m_userFolds.contains(keyOf(nodeOf(parent)))) {
      shown = parent;
    }
  }
  return shown;
}

bool BrowserPanel::rowInSight(const QTreeWidgetItem* row) const {
  if (row->isHidden()) {
    return false;
  }
  for (const QTreeWidgetItem* parent = row->parent(); parent != nullptr; parent = parent->parent()) {
    if (!parent->isExpanded() || parent->isHidden()) {
      return false;
    }
  }
  const QRect place = m_tree->visualItemRect(row);
  return !place.isEmpty() && m_tree->viewport()->rect().contains(place.center());
}

void BrowserPanel::foldBelowTop(bool byUser) {
  // The states of rows that are gone are forgotten too, and every row now
  // present below the top row is remembered as folded, also where a row
  // opens by default; the top row (the root) as open (mitcad#426).
  m_expanded.clear();
  m_userFolds.clear();
  const bool wasBuilding = m_building;
  m_building = true; // the signals below remember nothing
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const bool top = (*it)->parent() == nullptr;
    (*it)->setExpanded(top);
    noteFold(keyOf(nodeOf(*it)), top, byUser);
  }
  m_building = wasBuilding;
  emit contentHeightChanged();
  QTimer::singleShot(0, this, &BrowserPanel::logLayout);
}

QHash<QString, bool> BrowserPanel::rowFolds() const {
  QHash<QString, bool> folds;
  if (m_expanded == m_fittedFolds) {
    return folds;
  }
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if ((*it)->childCount() == 0) {
      continue;
    }
    const QString key = keyOf(nodeOf(*it));
    if (const auto state = m_expanded.constFind(key); state != m_expanded.cend()) {
      folds.insert(key, state.value());
    }
  }
  return folds;
}

void BrowserPanel::designOpened(const QHash<QString, bool>& folds) {
  // The design before's open and folded rows are not this one's.
  m_expanded.clear();
  m_userFolds.clear();
  for (auto fold = folds.cbegin(); fold != folds.cend(); ++fold) {
    noteFold(fold.key(), fold.value(), true);
  }
  m_fittedFolds.clear();
  m_occurrenceIds.clear(); // its occurrences moved nowhere (mitcad#3632)
  m_itemsShown.clear(); // nor are the rows there its own (mitcad#7018)
  m_newOccurrences.clear();
  m_addedOccurrences.clear(); // nor inserted into this one (mitcad#5418)
  m_foldInserted.clear();
  m_carryFold = false; // nothing of the design before is pasted with its folds (mitcad#3665)
  m_carriedFoldTarget.clear();
  m_fitPending = folds.isEmpty();
  if (!m_fitPending) {
    qDebug().noquote() << QStringLiteral("Browser opened as left: %1 rows remembered").arg(folds.size());
  }
  queueFit();
}

QHash<QString, QString> BrowserPanel::movedOccurrences(const QVector<QPair<QString, QString>>& before,
                                                      const QVector<QPair<QString, QString>>& after) {
  QSet<QString> beforePaths;
  for (const QPair<QString, QString>& occurrence : before) {
    beforePaths.insert(occurrence.first);
  }
  QSet<QString> afterPaths;
  for (const QPair<QString, QString>& occurrence : after) {
    afterPaths.insert(occurrence.first);
  }
  // The paths gone, by uid and component, in the tree's order.
  QHash<QString, QStringList> gone;
  for (const QPair<QString, QString>& occurrence : before) {
    if (!afterPaths.contains(occurrence.first)) {
      gone[occurrence.second].append(occurrence.first);
    }
  }
  QHash<QString, QString> moved;
  if (gone.isEmpty()) {
    return moved;
  }
  // How many of their first occurrences two paths share.
  const auto shared = [](const QString& a, const QString& b) {
    const QStringList first = a.split(QLatin1Char('/'));
    const QStringList second = b.split(QLatin1Char('/'));
    int count = 0;
    while (count < first.size() && count < second.size() && first.at(count) == second.at(count)) {
      ++count;
    }
    return count;
  };
  for (const QPair<QString, QString>& occurrence : after) {
    const QString& path = occurrence.first;
    if (beforePaths.contains(path)) {
      continue;
    }
    const auto candidates = gone.find(occurrence.second);
    if (candidates == gone.end() || candidates->isEmpty()) {
      continue; // a new occurrence (a paste, an insert), not a moved one
    }
    int best = 0;
    int bestShared = -1;
    for (int index = 0; index < candidates->size(); ++index) {
      const int count = shared(candidates->at(index), path);
      if (count > bestShared) {
        best = index;
        bestShared = count;
      }
    }
    moved.insert(candidates->takeAt(best), path);
  }
  return moved;
}

void BrowserPanel::moveFoldKeys(QHash<QString, bool>& expanded, const QHash<QString, QString>& moved) {
  if (moved.isEmpty()) {
    return;
  }
  QSet<QString> arrived;
  for (const QString& path : moved) {
    arrived.insert(path);
  }
  QHash<QString, bool> kept;
  QHash<QString, bool> carried;
  for (auto it = expanded.cbegin(); it != expanded.cend(); ++it) {
    const qsizetype at = it.key().lastIndexOf(QLatin1Char('@'));
    const QString occurrence = at >= 0 ? it.key().mid(at + 1) : QString();
    if (at >= 0 && moved.contains(occurrence)) {
      carried.insert(it.key().left(at + 1) + moved.value(occurrence), it.value());
    } else if (at < 0 || !arrived.contains(occurrence)) {
      kept.insert(it.key(), it.value()); // a state left at a new path from before is dropped
    }
  }
  for (auto it = carried.cbegin(); it != carried.cend(); ++it) {
    kept.insert(it.key(), it.value());
  }
  expanded = kept;
}

QTreeWidgetItem* BrowserPanel::occurrenceRow(const QString& path) const {
  if (path.isEmpty()) {
    return nullptr;
  }
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (it.value().type == BrowserNode::Type::Component && it.value().occurrence == path &&
        !it.value().isSetMember()) {
      return it.key();
    }
  }
  return nullptr;
}

void BrowserPanel::captureFold(const QTreeWidgetItem* item, FoldTemplate* into) const {
  const BrowserNode node = nodeOf(item);
  into->type = node.type;
  into->name = node.name;
  into->branch = item->childCount() > 0;
  into->expanded = item->isExpanded();
  into->byUser = m_userFolds.contains(keyOf(node));
  into->children.resize(static_cast<std::size_t>(item->childCount()));
  for (int index = 0; index < item->childCount(); ++index) {
    captureFold(item->child(index), &into->children[static_cast<std::size_t>(index)]);
  }
}

void BrowserPanel::applyFold(QTreeWidgetItem* item, const FoldTemplate& from) {
  // Only a state the source's row showed (a row with rows under it); a row
  // without rows keeps its default.
  if (from.branch && item->childCount() > 0) {
    noteFold(keyOf(nodeOf(item)), from.expanded, from.byUser);
    if (item->isExpanded() != from.expanded) {
      item->setExpanded(from.expanded);
    }
  }
  // The rows below: by kind and name, then the rest by kind in order (a
  // renamed row of Paste New's new components); a row of neither keeps its
  // default.
  const int count = item->childCount();
  std::vector<bool> used(from.children.size(), false);
  std::vector<const FoldTemplate*> match(static_cast<std::size_t>(count), nullptr);
  for (const bool byName : {true, false}) {
    for (int index = 0; index < count; ++index) {
      if (match[static_cast<std::size_t>(index)] != nullptr) {
        continue;
      }
      const BrowserNode node = nodeOf(item->child(index));
      for (std::size_t candidate = 0; candidate < from.children.size(); ++candidate) {
        const FoldTemplate& source = from.children[candidate];
        if (!used[candidate] && source.type == node.type && (!byName || source.name == node.name)) {
          used[candidate] = true;
          match[static_cast<std::size_t>(index)] = &source;
          break;
        }
      }
    }
  }
  for (int index = 0; index < count; ++index) {
    if (const FoldTemplate* source = match[static_cast<std::size_t>(index)]) {
      applyFold(item->child(index), *source);
    }
  }
}

void BrowserPanel::carryFoldFrom(const QString& source) {
  m_carryFold = false;
  m_carriedFold = FoldTemplate();
  m_carriedFoldSource.clear();
  m_carriedFoldTarget.clear();
  const QTreeWidgetItem* row = occurrenceRow(source);
  if (row == nullptr) {
    return;
  }
  captureFold(row, &m_carriedFold);
  m_carriedFoldSource = nodeOf(row).path;
  m_carryFold = true;
}

void BrowserPanel::carryFoldTo(const QString& path) {
  if (!m_carryFold) {
    return; // carried by the paste's rebuild
  }
  if (path.isEmpty()) {
    m_carryFold = false; // the paste was refused
    m_carriedFold = FoldTemplate();
    m_carriedFoldSource.clear();
    m_carriedFoldTarget.clear();
    return;
  }
  m_carriedFoldTarget = path;
  if (applyCarriedFold(path)) {
    emit contentHeightChanged();
    QTimer::singleShot(0, this, &BrowserPanel::logLayout);
  }
}

bool BrowserPanel::applyCarriedFold(const QString& path) {
  QTreeWidgetItem* row = occurrenceRow(path);
  if (row == nullptr) {
    return false; // its rows come with a later rebuild
  }
  const bool wasBuilding = m_building;
  m_building = true; // the states are set here, not remembered by the signals
  applyFold(row, m_carriedFold);
  m_building = wasBuilding;
  qDebug().noquote()
      << QStringLiteral("Browser folds carried from %1 to %2").arg(m_carriedFoldSource, nodeOf(row).path);
  m_carryFold = false;
  m_carriedFold = FoldTemplate();
  m_carriedFoldSource.clear();
  m_carriedFoldTarget.clear();
  return true;
}

void BrowserPanel::foldInserted(const QString& uid) {
  if (uid.isEmpty()) {
    return;
  }
  // Its rows built by a rebuild before this call: folded now.
  QStringList uids{uid};
  if (applyInsertedFold(uids)) {
    emit contentHeightChanged();
    QTimer::singleShot(0, this, &BrowserPanel::logLayout);
    return;
  }
  if (!m_foldInserted.contains(uid)) {
    m_foldInserted << uid;
  }
}

bool BrowserPanel::applyInsertedFold(QStringList& uids) {
  // The outermost added occurrences of those uids (the tree's order: an
  // occurrence before those inside it), each placement of the component
  // it went into: not an occurrence inside an inserted design that
  // happens to have the same uid.
  QStringList targets;
  for (const QString& path : std::as_const(m_addedOccurrences)) {
    if (!uids.contains(path.section(QLatin1Char('/'), -1))) {
      continue;
    }
    const bool inside = std::any_of(targets.cbegin(), targets.cend(), [&path](const QString& outer) {
      return path.startsWith(outer + QLatin1Char('/'));
    });
    if (!inside) {
      targets << path;
    }
  }
  QStringList folded;
  const bool wasBuilding = m_building;
  m_building = true; // the states are set and remembered here, not by the signals
  const std::function<void(QTreeWidgetItem*)> fold = [this, &fold](QTreeWidgetItem* item) {
    noteFold(keyOf(nodeOf(item)), false, false);
    if (item->isExpanded()) {
      item->setExpanded(false);
    }
    for (int index = 0; index < item->childCount(); ++index) {
      fold(item->child(index));
    }
  };
  for (const QString& path : std::as_const(targets)) {
    QTreeWidgetItem* row = occurrenceRow(path);
    if (row == nullptr) {
      continue;
    }
    uids.removeAll(path.section(QLatin1Char('/'), -1));
    fold(row);
    // In sight under its parent: every row above it open.
    for (QTreeWidgetItem* above = row->parent(); above != nullptr; above = above->parent()) {
      noteFold(keyOf(nodeOf(above)), true, false);
      if (!above->isExpanded()) {
        above->setExpanded(true);
      }
    }
    folded << nodeOf(row).path;
  }
  m_building = wasBuilding;
  if (folded.isEmpty()) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("Browser inserted rows folded: %1").arg(folded.join(QStringLiteral(", ")));
  return true;
}

int BrowserPanel::availableHeight() const {
  // The layout's largest height of the panel (the tree and its frame);
  // negative before its first layout.
  const int largest = m_availableHeight ? m_availableHeight() : -1;
  return largest >= 0 ? std::max(largest - 2 * m_tree->frameWidth(), 0) : m_tree->viewport()->height();
}

void BrowserPanel::setAvailableHeight(std::function<int()> height) { m_availableHeight = std::move(height); }

void BrowserPanel::queueFit() {
  if (!m_fitPending || m_fitQueued) {
    return;
  }
  m_fitQueued = true;
  // After the rebuild and the layout in hand (a panel that shows lays out
  // its window first).
  TestSync::singleShot(0, this, [this] {
    m_fitQueued = false;
    fitOpenedDesign();
  });
}

void BrowserPanel::fitOpenedDesign() {
  // Not before the rows are there and the panel shows with its size (a
  // design opened at the start is read before the window shows): a resize
  // or a show of the rows' viewport queues it again.
  if (!m_fitPending || m_building || m_tree->topLevelItemCount() == 0 || !m_tree->viewport()->isVisible()) {
    return;
  }
  // Not while an open is showing its design either (mitcad#5372): its
  // event-loop turns (BusyTurns.hpp) would run this queued fit before the
  // rows were rebuilt, on the design before's tree, and the opened design
  // would stay unfolded. The open's end makes it.
  if (BusyTurns::active()) {
    BusyTurns::afterScope(this, QStringLiteral("browser fit"), [this] { fitOpenedDesign(); });
    return;
  }
  const int height = availableHeight();
  if (height <= 0) {
    return;
  }
  m_fitPending = false;
  const int rows = shownRows();
  const int visible = height / rowHeight();
  if (rows <= visible) {
    qDebug().noquote() << QStringLiteral("Browser opened expanded: %1 rows (%2 visible)").arg(rows).arg(visible);
    return;
  }
  foldBelowTop(false);
  m_fittedFolds = m_expanded; // no choice of the user's (rowFolds)
  m_tree->scrollToTop();
  qDebug().noquote()
      << QStringLiteral("Browser opened folded: %1 rows would not fit (%2 visible)").arg(rows).arg(visible);
}

int BrowserPanel::shownRows() const {
  int rows = 0;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    bool shown = !(*it)->isHidden();
    for (const QTreeWidgetItem* parent = (*it)->parent(); shown && parent != nullptr; parent = parent->parent()) {
      shown = parent->isExpanded();
    }
    rows += shown ? 1 : 0;
  }
  return rows;
}

int BrowserPanel::rowHeight() const {
  return m_tree->topLevelItemCount() > 0 ? std::max(m_tree->sizeHintForRow(0), 20) : 20;
}

int BrowserPanel::contentHeight() const {
  // The rows in sight: those whose parents are all open.
  const int rows = shownRows();
  return topBarHeight() + (rows > 0 ? rows * rowHeight() : 0) + 2 * m_tree->frameWidth();
}

int BrowserPanel::topBarHeight() const {
  return m_topBar != nullptr && !m_topBar->isHidden()
             ? m_topBar->sizeHint().height() + std::max(0, layout()->spacing())
             : 0;
}

void BrowserPanel::showSelection(const Selection& items, const QStringList& features, bool scroll,
                                 bool keepPicked) {
  // Each item's key and its last place in the selection (the rank below:
  // looked up, not searched for each selected row, mitcad#1631).
  QHash<QString, int> keys;
  for (int i = 0; i < static_cast<int>(items.size()); ++i) {
    keys.insert(itemKey(items.at(i)), i);
  }
  const QSet<QString> picked(features.cbegin(), features.cend());
  QSet<QString> selection = picked;
  for (auto known = keys.cbegin(); known != keys.cend(); ++known) {
    selection.insert(known.key());
  }
  const QSet<QString> before = m_shownSelection;
  m_shownSelection = selection;
  const QSignalBlocker blocker(m_tree);
  // Scrolled to (mitcad#318): the row of the newest item (the last one in
  // the selection, the newest added first), else the row of the newest
  // feature (which opens its sketch's row); none when a selected row, or
  // the row the user folded over it, is in sight already.
  QTreeWidgetItem* newest = nullptr;
  QTreeWidgetItem* newestFeature = nullptr;
  int newestRank = -1;
  int newestFeatureRank = -1;
  bool inSight = false;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    const SelectionItem item = node.item();
    const bool feature = node.type == BrowserNode::Type::Feature;
    const QString key = feature ? node.uid : item.isValid() ? itemKey(item) : QString();
    const bool on = (feature ? picked.contains(node.uid) : item.isValid() && keys.contains(key)) ||
                    (keepPicked && (*it)->isSelected());
    // Only the rows that change: each call is a change of the tree's
    // selection model.
    if ((*it)->isSelected() != on) {
      (*it)->setSelected(on);
    }
    if (!on) {
      continue;
    }
    if (rowInSight(foldedOver(*it))) {
      inSight = true;
    }
    // Newly added rows rank above those selected before, then by the place
    // in the selection.
    int rank = 0;
    if (feature) {
      rank = static_cast<int>(features.lastIndexOf(node.uid));
    } else {
      rank = keys.value(key, 0);
    }
    rank += before.contains(key) ? 0 : 1 << 20;
    int& bestRank = feature ? newestFeatureRank : newestRank;
    QTreeWidgetItem*& best = feature ? newestFeature : newest;
    if (rank > bestRank) {
      bestRank = rank;
      best = *it;
    }
  }
  QTreeWidgetItem* newestRow = newest != nullptr ? newest : newestFeature;
  if (scroll && !inSight && newestRow != nullptr) {
    // The same selection shown again by a refresh does not go back to the
    // row the user folded over it.
    QTreeWidgetItem* target = foldedOver(newestRow);
    if (target == newestRow || selection != before) {
      m_tree->scrollToItem(target);
      qDebug().noquote() << QStringLiteral("Browser scrolled to %1").arg(nodeOf(target).path);
    }
  }
  m_tree->viewport()->update();
  logSelection();
}

void BrowserPanel::logSelection() {
  QStringList paths;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if ((*it)->isSelected()) {
      paths << nodeOf(*it).path;
    }
  }
  const QString logged = paths.join(QStringLiteral(", "));
  if (logged != m_loggedSelection) {
    m_loggedSelection = logged;
    qDebug().noquote() << QStringLiteral("Browser selected: %1")
                              .arg(logged.isEmpty() ? QStringLiteral("nothing") : logged);
  }
}

void BrowserPanel::setOwnerMarks(const Selection& owners, bool scroll) {
  const bool changed = owners != m_ownerMarks;
  m_ownerMarks = owners;
  QTreeWidgetItem* newest = applyOwnerMarks();
  if (!scroll || !changed || newest == nullptr) {
    return;
  }
  // None of the selected or marked rows in sight, nor a row the user folded
  // over one: the newest owner's row, or the row folded over it. A marked
  // folder (mitcad#1792) only leads to its rows: it does not count by itself.
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    if (!(*it)->isSelected() &&
        (!(*it)->data(kName, kOwnerMarkRole).toBool() || m_nodes.value(*it).isFolder())) {
      continue;
    }
    if (rowInSight(foldedOver(*it))) {
      return;
    }
  }
  QTreeWidgetItem* target = foldedOver(newest);
  m_tree->scrollToItem(target);
  qDebug().noquote() << QStringLiteral("Browser scrolled to %1").arg(nodeOf(target).path);
}

QTreeWidgetItem* BrowserPanel::applyOwnerMarks() {
  // The rows that can be marked, by their item's key, and a sketch's rows
  // in every occurrence (a profile's occurrence is not part of it).
  QHash<QString, QVector<QTreeWidgetItem*>> rows;
  QHash<QString, QVector<QTreeWidgetItem*>> sketchRows;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    const BrowserNode& node = it.value();
    if (node.isSetMember()) {
      continue; // a selection set's link (mitcad#2192): the item's own row is marked
    }
    const bool body = node.type == BrowserNode::Type::Body;
    const bool sketch = node.type == BrowserNode::Type::Sketch;
    const bool occurrence = node.type == BrowserNode::Type::Component && !node.occurrence.isEmpty();
    if (body || sketch || occurrence) {
      rows[itemKey(node.item())].append(it.key());
    }
    if (sketch) {
      sketchRows[node.uid].append(it.key());
    }
  }
  QSet<QTreeWidgetItem*> marked;
  QTreeWidgetItem* target = nullptr;
  bool deep = false; // the target is a body's or a sketch's row
  for (const SelectionItem& owner : std::as_const(m_ownerMarks)) {
    QVector<QTreeWidgetItem*> found = rows.value(itemKey(owner));
    if (found.isEmpty() && owner.kind == SelectKind::Sketch) {
      found = sketchRows.value(owner.owner);
    }
    if (found.isEmpty()) {
      continue;
    }
    const bool own = owner.kind != SelectKind::Component;
    for (QTreeWidgetItem* row : std::as_const(found)) {
      marked.insert(row);
      // The folders on a body's or sketch's path up to its component's row
      // (mitcad#1792): Bodies, Sketches, Construction, Features, so that
      // the trail leads down to the row; a folded folder's mark shows
      // where the row is hidden.
      for (QTreeWidgetItem* parent = own ? row->parent() : nullptr; parent != nullptr; parent = parent->parent()) {
        const BrowserNode node = m_nodes.value(parent);
        if (node.type == BrowserNode::Type::Component) {
          break;
        }
        if (node.isFolder()) {
          marked.insert(parent);
        }
      }
    }
    if (own || !deep) {
      target = found.first();
      deep = own;
    }
  }
  // Not a rename: the tree's itemChanged is the name's.
  const QSignalBlocker blocker(m_tree);
  QStringList paths;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    const bool on = marked.contains(it.key());
    if (it.key()->data(kName, kOwnerMarkRole).toBool() != on) {
      it.key()->setData(kName, kOwnerMarkRole, on ? QVariant(true) : QVariant());
    }
    if (on) {
      paths << it.value().path;
    }
  }
  paths.sort();
  const QString logged = paths.isEmpty() ? QStringLiteral("none") : paths.join(QStringLiteral(", "));
  if (logged != m_loggedOwnerMarks) {
    m_loggedOwnerMarks = logged;
    qDebug().noquote() << QStringLiteral("Browser owner marks: %1").arg(logged);
  }
  // The band reaches over the branch's arrow (stylePanelTree).
  m_tree->viewport()->update();
  return target;
}

QVector<BrowserNode> BrowserPanel::nodesOfFeature(const QString& feature) const {
  QVector<BrowserNode> nodes;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    if (node.isSetMember()) {
      continue; // the item's own rows only, not a selection set's links (mitcad#2192)
    }
    const bool made = node.type == BrowserNode::Type::Body &&
                      node.uid.startsWith(feature + QLatin1Char('.'));
    if (made || ((node.type == BrowserNode::Type::Sketch || node.type == BrowserNode::Type::Datum ||
                  node.type == BrowserNode::Type::Joint) &&
                 node.uid == feature)) {
      nodes.append(node);
    }
  }
  return nodes;
}

QVector<BrowserNode> BrowserPanel::setMemberNodes(const QString& set) const {
  QVector<BrowserNode> nodes;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const BrowserNode node = nodeOf(*it);
    if (node.type == BrowserNode::Type::SelectionSet && node.uid == set) {
      for (int index = 0; index < (*it)->childCount(); ++index) {
        nodes.append(nodeOf((*it)->child(index)));
      }
      break;
    }
  }
  return nodes;
}

QVector<BrowserNode> BrowserPanel::setEyeRows(const QString& set) const {
  QVector<BrowserNode> rows;
  QSet<QString> taken;
  for (const BrowserNode& member : setMemberNodes(set)) {
    // What a light bulb shows or hides, as Hide/Show takes it: a body, an
    // occurrence, a sketch, construction geometry (a joint origin too);
    // a feature's row has no eye, and a joint's eye (mitcad#4351) is its own.
    const bool kind = member.type == BrowserNode::Type::Body || member.type == BrowserNode::Type::Sketch ||
                      member.type == BrowserNode::Type::Datum ||
                      (member.type == BrowserNode::Type::Component && !member.occurrence.isEmpty());
    const SelectionItem item = member.item();
    if (!kind || !item.isValid()) {
      continue;
    }
    // The item's own row as it is shown now (its light bulb, Isolate, a
    // hidden occurrence above it), not the link's.
    const BrowserNode own = nodeOfItem(item);
    if (own.isValid() && own.hasEye) {
      const QString key = keyOf(own);
      if (!taken.contains(key)) {
        taken.insert(key);
        rows.append(own);
      }
    }
  }
  return rows;
}

QString BrowserPanel::unavailableStudyText(const QString& study) {
  return tr("%1 cannot be opened in this version of MitCad. It stays in the design as it is.").arg(study);
}

bool BrowserPanel::eyeShown(const BrowserNode& node) {
  return node.visible && !node.isolatedOut && node.hiddenWith.isEmpty();
}

void BrowserPanel::setSimulationResultsShown(const QString& study) {
  m_simulationResultsShown = study;
  bool changed = false;
  for (auto it = m_nodes.begin(); it != m_nodes.end(); ++it) {
    if (it.value().type != BrowserNode::Type::SimulationStudy || !it.value().hasEye) {
      continue;
    }
    const bool on = it.value().uid == study;
    if (it.value().visible != on) {
      it.value().visible = on;
      it.key()->setData(kName, kEyeRole, on);
      it.key()->setData(kName, kEyeTipRole, on ? tr("Hide the study's results") : tr("Show the study's results"));
      changed = true;
    }
  }
  if (changed) {
    m_tree->viewport()->update();
  }
  // For the UI tests: which study's eye is on, when it changes.
  const QString line =
      QStringLiteral("Browser study eyes: %1 on").arg(study.isEmpty() ? QStringLiteral("none") : study);
  if (line != m_loggedStudyEyes) {
    m_loggedStudyEyes = line;
    qDebug().noquote() << line;
  }
}

void BrowserPanel::setSimulationWorking(const QString& study, const QString& text) {
  if (study == m_simulationWorking && text == m_simulationWorkingText) {
    return;
  }
  m_simulationWorking = study;
  m_simulationWorkingText = text;
  for (auto it = m_nodes.begin(); it != m_nodes.end(); ++it) {
    if (it.value().type == BrowserNode::Type::SimulationStudy) {
      markSimulationWorking(it.key(), it.value().uid);
    }
  }
  m_tree->viewport()->update();
  const QString line =
      QStringLiteral("Browser study working: %1").arg(study.isEmpty() ? QStringLiteral("none") : text);
  if (line != m_loggedStudyWorking) {
    m_loggedStudyWorking = line;
    qDebug().noquote() << line;
  }
}

void BrowserPanel::markSimulationWorking(QTreeWidgetItem* item, const QString& study) {
  const bool on = !m_simulationWorking.isEmpty() && study == m_simulationWorking;
  const auto base = m_workingRowBase.find(item);
  if (base != m_workingRowBase.end()) {
    // Its own icon and tooltip back first: the words may have changed.
    item->setIcon(kName, base->first);
    item->setToolTip(kName, base->second);
    m_workingRowBase.erase(base);
  }
  if (!on) {
    return;
  }
  // Solve's icon as its badge, where a study that is not ready has the
  // warning's (the progress level has no icon of its own).
  m_workingRowBase.insert(item, {item->icon(kName), item->toolTip(kName)});
  item->setIcon(kName, QIcon(new LinkedIconEngine(item->icon(kName), themeIcon(QStringLiteral("simulate-solve")))));
  const QString tooltip = item->toolTip(kName);
  item->setToolTip(kName, tooltip.isEmpty() ? m_simulationWorkingText
                                            : QStringLiteral("%1. %2").arg(m_simulationWorkingText, tooltip));
}

BrowserNode BrowserPanel::nodeOfKey(const QString& key) const {
  if (key.isEmpty()) {
    return BrowserNode();
  }
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (keyOf(it.value()) == key) {
      return it.value();
    }
  }
  return BrowserNode();
}

void BrowserPanel::previewEye(const QString& key, bool shown) {
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (keyOf(it.value()) == key) {
      it.key()->setData(kName, kEyeRole, shown);
      it.key()->setData(kName, kEyeIsolatedRole, QVariant());
      it.key()->setData(kName, kEyeParentRole, QVariant());
      m_tree->viewport()->update();
      return;
    }
  }
}

void BrowserPanel::applySetEyes() {
  QVector<QTreeWidgetItem*> setRows;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (it.value().type == BrowserNode::Type::SelectionSet) {
      setRows.append(it.key());
    }
  }
  QStringList logged;
  for (QTreeWidgetItem* row : std::as_const(setRows)) {
    const QVector<BrowserNode> rows = setEyeRows(m_nodes.value(row).uid);
    if (rows.isEmpty()) {
      continue; // nothing to show or hide: no eye (mitcad#3263)
    }
    const auto shown = std::count_if(rows.begin(), rows.end(), &BrowserPanel::eyeShown);
    const bool all = shown == rows.size();
    BrowserNode& node = m_nodes[row];
    node.hasEye = true;
    node.visible = all;
    row->setData(kName, kEyeRole, all);
    row->setData(kName, kEyeTipRole, all          ? tr("Hide the set's items")
                                     : shown == 0 ? tr("Show the set's items")
                                                  : tr("Some of the set's items are hidden: click to show them"));
    logged << QStringLiteral("%1 %2 %3/%4")
                  .arg(node.uid, all ? QStringLiteral("on") : QStringLiteral("off"))
                  .arg(shown)
                  .arg(rows.size());
  }
  logged.sort();
  const QString line = logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral("; "));
  if (line != m_loggedSetEyes) {
    // The first rebuild of a design without a set eye logs nothing.
    if (!m_loggedSetEyes.isEmpty() || !logged.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Browser set eyes: %1").arg(line);
    }
    m_loggedSetEyes = line;
  }
}

QVector<BrowserNode> BrowserPanel::rowsToDelete(const QVector<BrowserNode>& selected, const BrowserNode& asked) {
  QVector<BrowserNode> rows;
  // On a set's own row the selected sets alone (mitcad#3030): a click on a
  // set's row selects its members' own rows too, which must not go with it.
  const bool sets = asked.type == BrowserNode::Type::SelectionSet;
  for (const BrowserNode& node : selected) {
    if (sets ? node.type == BrowserNode::Type::SelectionSet : node.selectionSet == asked.selectionSet) {
      rows.append(node);
    }
  }
  return rows;
}

QSet<QString> BrowserPanel::featureRowKeys(const QString& feature) const {
  QSet<QString> keys;
  for (const BrowserNode& node : nodesOfFeature(feature)) {
    keys.insert(keyOf(node));
  }
  // Its rows under the sketches it uses (mitcad#177).
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (it.value().type == BrowserNode::Type::Feature && it.value().uid == feature && !it.value().isSetMember()) {
      keys.insert(keyOf(it.value()));
    }
  }
  return keys;
}

QSet<QString> BrowserPanel::itemRowKeys(const SelectionItem& item) const {
  SelectionItem whole = item;
  if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex) {
    whole.kind = SelectKind::Body; // the body it is on
  }
  whole.name.clear();
  whole.geometry.clear();
  QSet<QString> keys;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    const SelectionItem row = it.value().item();
    // The item's own rows, not a selection set's links to it (mitcad#2192).
    if (row.isValid() && itemKey(row) == itemKey(whole) && !it.value().isSetMember()) {
      keys.insert(keyOf(it.value()));
    }
  }
  return keys;
}

bool BrowserPanel::reveal(const QString& feature) { return revealKeys(featureRowKeys(feature)); }

bool BrowserPanel::revealItem(const SelectionItem& item) { return revealKeys(itemRowKeys(item)); }

QSet<QString> BrowserPanel::featureRowKeysAt(const QString& feature, const QString& occurrence) const {
  const QSet<QString> all = featureRowKeys(feature);
  QSet<QString> placed;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    const QString key = keyOf(it.value());
    if (it.value().occurrence == occurrence && all.contains(key)) {
      placed.insert(key);
    }
  }
  return placed.isEmpty() ? all : placed;
}

bool BrowserPanel::revealFeatureAt(const QString& feature, const QString& occurrence) {
  return revealKeys(featureRowKeysAt(feature, occurrence));
}

bool BrowserPanel::hasFeatureRows(const QString& feature, const QString& occurrence) const {
  return !featureRowKeysAt(feature, occurrence).isEmpty();
}

bool BrowserPanel::revealSetMembers(const QString& set) {
  QSet<QString> keys;
  for (const BrowserNode& member : setMemberNodes(set)) {
    keys.unite(member.type == BrowserNode::Type::Feature ? featureRowKeys(member.uid) : itemRowKeys(member.item()));
  }
  return revealKeys(keys);
}

BrowserNode BrowserPanel::nodeOfItem(const SelectionItem& item) const {
  SelectionItem whole = item;
  if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge || item.kind == SelectKind::Vertex) {
    whole.kind = SelectKind::Body;
  }
  whole.name.clear();
  whole.geometry.clear();
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    const SelectionItem row = it.value().item();
    if (row.isValid() && itemKey(row) == itemKey(whole) && !it.value().isSetMember()) {
      return it.value();
    }
  }
  return BrowserNode();
}

QRect BrowserPanel::rowOnScreen(const std::function<bool(const BrowserNode&)>& is) const {
  const QWidget* const port = m_tree->viewport();
  if (!port->isVisible()) {
    return {};
  }
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (!is(it.value())) {
      continue;
    }
    // (Empty in a folded folder.)
    const QRect row = m_tree->visualItemRect(it.key());
    if (!row.isEmpty() && port->rect().contains(QPoint(0, row.center().y()))) {
      return QRect(port->mapToGlobal(QPoint(0, row.top())), QSize(port->width(), row.height()));
    }
  }
  return {};
}

bool BrowserPanel::revealKeys(const QSet<QString>& keys) {
  // The folded parents opened with the tree's signals (mitcad#3102): their
  // open state is remembered over rebuilds, the card's height, the Rows
  // background and the logged places follow, as for an arrow click.
  QVector<QTreeWidgetItem*> rows;
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (keys.contains(keyOf(it.value()))) {
      rows.append(it.key());
    }
  }
  for (QTreeWidgetItem* row : std::as_const(rows)) {
    for (QTreeWidgetItem* parent = row->parent(); parent != nullptr; parent = parent->parent()) {
      if (!parent->isExpanded()) {
        parent->setExpanded(true);
      }
    }
  }
  {
    const QSignalBlocker blocker(m_tree);
    m_tree->clearSelection();
    for (QTreeWidgetItem* row : std::as_const(rows)) {
      row->setSelected(true);
    }
  }
  if (rows.isEmpty()) {
    return false;
  }
  m_tree->scrollToItem(rows.first());
  selectionChanged();
  return true;
}

bool BrowserPanel::focusComponentRow(const QString& component, const QString& occurrence) {
  QTreeWidgetItem* const row = activationRowOf(component, occurrence);
  if (row == nullptr) {
    return false;
  }
  const BrowserNode node = nodeOf(row);
  // Current first: the selection's signal may rebuild the rows, which keeps
  // the current row by its key (`row` may be gone after it).
  m_tree->setCurrentItem(row, kName, QItemSelectionModel::NoUpdate);
  revealNode(node);
  if (m_presentationFocuser) {
    m_presentationFocuser(keyOf(node));
  } else if (m_tree->isVisible()) {
    m_tree->setFocus();
  }
  return true;
}

void BrowserPanel::startRename(const BrowserNode& node) {
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    if (keyOf(it.value()) == keyOf(node) && (it.key()->flags() & Qt::ItemIsEditable)) {
      // Logged by the row's own path: `node` may name the row by its key
      // alone (a folder made by Move to Folder › New Folder, mitcad#2103).
      const BrowserNode row = it.value();
      const QString logged = row.path.isEmpty() ? row.name : row.path;
      if (m_presentationRenamer) {
        if (m_presentationRenamer(keyOf(node))) {
          qDebug().noquote() << QStringLiteral("Renaming %1").arg(logged);
        }
        return;
      }
      m_tree->setFocus();
      m_tree->setCurrentItem(it.key(), kName);
      m_tree->scrollToItem(it.key());
      m_tree->editItem(it.key(), kName);
      qDebug().noquote() << QStringLiteral("Renaming %1").arg(logged);
      return;
    }
  }
}

bool BrowserPanel::isSlowRenameTarget(const BrowserNode& node) const {
  const QTreeWidgetItem* current = m_tree->currentItem();
  if (current == nullptr || !current->isSelected() || !(current->flags() & Qt::ItemIsEditable) ||
      m_tree->selectedItems().size() != 1) {
    return false;
  }
  return keyOf(nodeOf(current)) == keyOf(node);
}

bool BrowserPanel::cancelEditing() { return m_tree->cancelEdit(); }

void BrowserPanel::nameFormulaClicked(QTreeWidgetItem* item) {
  const BrowserNode node = nodeOf(item);
  if (!node.isValid()) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Browser rename fx %1").arg(node.path.isEmpty() ? node.name : node.path);
  // The editor goes without renaming; the Formula Editor opens after it.
  m_tree->cancelEdit();
  emit nameFormulaRequested(node);
}

void BrowserPanel::selectAgain(const QVector<BrowserNode>& rows) {
  const QSignalBlocker blocker(m_tree);
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    const BrowserNode& node = it.value();
    if (!it.key()->isSelected() && std::any_of(rows.begin(), rows.end(), [&node](const BrowserNode& row) {
          return row.type == node.type && row.uid == node.uid && row.path == node.path;
        })) {
      it.key()->setSelected(true);
    }
  }
}

QVector<BrowserNode> BrowserPanel::selectedNodes() const {
  QVector<BrowserNode> nodes;
  for (QTreeWidgetItemIterator it(m_tree, QTreeWidgetItemIterator::Selected); *it; ++it) {
    nodes.append(nodeOf(*it));
  }
  return nodes;
}

QStringList BrowserPanel::selectedPresentationKeys() const {
  QStringList keys;
  for (const BrowserNode& node : selectedNodes()) keys.append(keyOf(node));
  return keys;
}

void BrowserPanel::setPresentationSelection(const QStringList& keys) {
  const QSignalBlocker blocker(m_tree);
  m_tree->clearSelection();
  for (auto it = m_nodes.cbegin(); it != m_nodes.cend(); ++it) {
    it.key()->setSelected(keys.contains(keyOf(it.value())));
  }
}

void BrowserPanel::selectionChanged() {
  if (m_building) {
    return;
  }
  logSelection();
  Selection items;
  QStringList features;
  // Each once, by sets: every row of a large design selected (mitcad#1631).
  QSet<SelectionItem> taken;
  QSet<QString> takenFeatures;
  const auto take = [&](const BrowserNode& node) {
    if (node.type == BrowserNode::Type::Feature) {
      if (!takenFeatures.contains(node.uid)) {
        takenFeatures.insert(node.uid);
        features.append(node.uid);
      }
      return;
    }
    const SelectionItem item = node.item();
    if (item.isValid() && !taken.contains(item)) {
      taken.insert(item);
      items.append(item);
    }
  };
  for (QTreeWidgetItem* row : m_tree->selectedItems()) {
    const BrowserNode node = nodeOf(row);
    // A selection set's row selects every member (mitcad#2192).
    if (node.type == BrowserNode::Type::SelectionSet) {
      for (int index = 0; index < row->childCount(); ++index) {
        take(nodeOf(row->child(index)));
      }
      continue;
    }
    take(node);
  }
  // The CAM operation selected (mitcad#1013): its toolpath is the view's
  // current one.
  int camOperation = 0;
  for (QTreeWidgetItem* row : m_tree->selectedItems()) {
    const BrowserNode node = nodeOf(row);
    if (node.type == BrowserNode::Type::CamOperation) {
      camOperation = node.uid.toInt();
      break;
    }
  }
  emit camOperationSelected(camOperation);
  // The simulation study selected (mitcad#5712): its row or one of its
  // items' rows.
  QString study;
  for (QTreeWidgetItem* row : m_tree->selectedItems()) {
    const BrowserNode node = nodeOf(row);
    if (node.type == BrowserNode::Type::SimulationStudy) {
      // Not one that cannot be opened (mitcad#7998): no tab is its.
      study = node.unavailable ? QString() : node.uid;
    } else if (node.type == BrowserNode::Type::SimulationItem) {
      study = node.feature;
    }
    if (!study.isEmpty()) {
      break;
    }
  }
  if (!study.isEmpty()) {
    emit simulationStudySelected(study);
  }
  emit rowsPicked(items, features);
}

void BrowserPanel::itemEdited(QTreeWidgetItem* item, int column) {
  if (m_building || column != kName) {
    return;
  }
  const BrowserNode node = nodeOf(item);
  if (node.isValid() && !node.editName.isEmpty()) {
    // An occurrence row's editor held its component's name, a mount
    // frame's origin's its stored one (mitcad#7050), and gave the edited
    // one back in kEditNameRole (mitcad#2692): the label (`Bracket:2`,
    // `End A`) stays until the model's answer relabels the rows; the same
    // name, or none, is no rename.
    const QString edited = item->data(kName, kEditNameRole).toString();
    if (edited == node.editName) {
      return;
    }
    {
      const QSignalBlocker blocker(m_tree);
      item->setData(kName, kEditNameRole, node.editName);
    }
    const QString name = edited.trimmed();
    if (!name.isEmpty() && name != node.editName) {
      emit renamed(node, name);
    }
    return;
  }
  QString name = item->text(kName);
  // An occurrence's values kept per occurrence after its name (mitcad#2691)
  // are not part of it, and the name its row shows in place of its own (a
  // variant's family name and number) left as it was is no rename.
  const QStringList shown = item->data(kName, kValuesRole).toStringList();
  if (shown.size() == 2 && !shown.at(1).isEmpty() && name.endsWith(shown.at(1))) {
    name.chop(shown.at(1).size());
  }
  name = name.trimmed();
  if (shown.size() == 2 && name == shown.at(0)) {
    const QSignalBlocker blocker(m_tree);
    item->setText(kName, shown.at(0) + shown.at(1));
    return;
  }
  if (!node.isValid() || name == node.name) {
    return;
  }
  if (name.isEmpty()) {
    const QSignalBlocker blocker(m_tree);
    item->setText(kName, node.name);
    return;
  }
  // The rename's refresh rebuilds the rows (mitcad#2687): the row is to
  // stay the current one, its key perhaps changed with its name.
  m_renamed.key = keyOf(node);
  m_renamed.parentKey = item->parent() != nullptr ? keyOf(nodeOf(item->parent())) : QString();
  m_renamed.node = node;
  m_renamed.node.name = name;
  emit renamed(node, name);
}

bool BrowserPanel::scrollToPlace(const QRegularExpression& line) {
  // The parts logLayout places by the row's own path.
  static const QStringList parts{QString(),
                                 QStringLiteral("eye "),
                                 QStringLiteral("radio "),
                                 QStringLiteral("arrow "),
                                 QStringLiteral("fold edge "),
                                 QStringLiteral("gear "),
                                 QStringLiteral("fx badge "),
                                 QStringLiteral("isolated marker "),
                                 QStringLiteral("unselectable marker "),
                                 QStringLiteral("geometry link marker "),
                                 QStringLiteral("sketch list button ")};
  const QRect viewport = m_tree->viewport()->rect();
  QTreeWidgetItem* found = nullptr;
  for (QTreeWidgetItemIterator it(m_tree); *it != nullptr; ++it) {
    const QRect row = m_tree->visualItemRect(*it);
    if (row.isEmpty()) {
      continue; // in a folded folder
    }
    const bool inSight = viewport.contains(row.center());
    if (!inSight && found != nullptr) {
      continue;
    }
    const QString path = nodeOf(*it).path;
    const bool matches = std::any_of(parts.cbegin(), parts.cend(), [&line, &path](const QString& part) {
      return line.match(QStringLiteral("Browser %1%2 at 0,0").arg(part, path)).hasMatch();
    });
    if (matches && inSight) {
      return false; // its place is logged, or about to be
    }
    if (matches) {
      found = *it;
    }
  }
  if (found != nullptr) {
    m_tree->scrollToItem(found);
  }
  return found != nullptr;
}

void BrowserPanel::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible()) {
    return;
  }
  QStringList lines;
  QSet<QString> places;
  // The panel's width, and whether the rows need a horizontal scroll bar.
  lines << QStringLiteral("Browser width %1%2")
               .arg(width())
               .arg(m_tree->horizontalScrollBar()->isVisible() ? QStringLiteral(", scrolls sideways")
                                                               : QString());
  // The indentation per level, the same as the Projects panel's (mitcad#393).
  lines << QStringLiteral("Browser indentation %1").arg(m_tree->indentation());
  // Where the rows are scrolled to (mitcad#318: a pick in the tree keeps it).
  lines << QStringLiteral("Browser scroll %1").arg(m_tree->verticalScrollBar()->value());
  // Whether the rows overflow (mitcad#425: a floating card grows to the card
  // below it first), and the vertical scroll bar in sight: the tree's, or the
  // Rows background's at the left (setScrollBarOnLeft).
  lines << QStringLiteral("Browser scroll range %1").arg(m_tree->verticalScrollBar()->maximum());
  if (const QScrollBar* bar = (m_leftBar != nullptr && m_scrollBarLeft) ? m_leftBar : m_tree->verticalScrollBar();
      bar->isVisible()) {
    const QPoint at = GlassCard::mapToHost(bar, bar->rect().center());
    lines << QStringLiteral("Browser scroll bar at %1,%2").arg(at.x()).arg(at.y());
    places.insert(QStringLiteral("Browser scroll bar"));
  }
  const QRect viewport = m_tree->viewport()->rect();
  const auto place = [this, &lines, &places](const QString& what, const QRect& rect) {
    const QPoint point = GlassCard::mapToHost(m_tree->viewport(), rect.center());
    lines << QStringLiteral("%1 at %2,%3").arg(what).arg(point.x()).arg(point.y());
    places.insert(what);
  };
  // Where the Activate radio button and the Show eye are (mitcad#2223),
  // and while either is in the right column, the visible right edge of the
  // rows it lines up at: the viewport's last pixel column.
  // (The words of the settings' values, without BrowserPreferences.cpp,
  // which the panel's unit tests do not link.)
  const auto placeWord = [](BrowserControlPlace at) {
    return at == BrowserControlPlace::Right ? QStringLiteral("right") : QStringLiteral("classic");
  };
  lines << QStringLiteral("Browser controls: activate %1, eye %2")
               .arg(placeWord(m_activatePlace), placeWord(m_eyePlace));
  // The rows' spacing and the height it gives them (mitcad#2513).
  const auto spacingWord = [](BrowserRowSpacing spacing) {
    return spacing == BrowserRowSpacing::Compact       ? QStringLiteral("compact")
           : spacing == BrowserRowSpacing::Comfortable ? QStringLiteral("comfortable")
                                                       : QStringLiteral("standard");
  };
  lines << QStringLiteral("Browser row spacing %1: rows %2 px high").arg(spacingWord(m_rowSpacing)).arg(rowHeight());
  if (m_activatePlace == BrowserControlPlace::Right || m_eyePlace == BrowserControlPlace::Right) {
    place(QStringLiteral("Browser right edge"), QRect(viewport.right(), viewport.top(), 1, viewport.height()));
  }
  int elided = 0;
  // Only the rows in sight, from the first one down. Asked for every row of
  // the tree, the view searches all the rows it has laid out for each one in
  // a folded folder: 8 s each time on an assembly of 16 000 placed parts.
  for (QModelIndex index = m_tree->indexAt(QPoint(0, 0)); index.isValid(); index = m_tree->indexBelow(index)) {
    const QRect row = m_tree->visualRect(index);
    if (row.top() > viewport.bottom()) {
      break;
    }
    // A row cut by the view's edge so that its middle is not in the view: no
    // place to click.
    if (row.isEmpty() || !viewport.contains(row.center())) {
      continue;
    }
    QTreeWidgetItem* item = m_tree->itemFromIndex(index);
    const BrowserNode node = nodeOf(item);
    const BrowserDelegate::Parts parts = m_tree->partsOf(item);
    place(QStringLiteral("Browser %1").arg(node.path), parts.name);
    if (parts.elided) {
      // A name cut short for the room, and its tooltip's first line: the
      // name in full (mitcad#1932).
      ++elided;
      const QString tip = BrowserDelegate::elidedTip(item->text(kName), item->toolTip(kName));
      lines << QStringLiteral("Browser name elided %1: tooltip \"%2\"")
                   .arg(node.path, tip.section(QLatin1Char('\n'), 0, 0));
    }
    if (const QRect fold = m_tree->foldRectOf(item); !fold.isEmpty()) {
      // The disclosure arrow: the middle of the indentation before the row.
      place(QStringLiteral("Browser arrow %1").arg(node.path),
            QRect(row.left() - kIndentation, row.top(), kIndentation, row.height()));
      // Its fold control (mitcad#3257): a place one pixel in from its
      // outer edge, in the room it has beyond the indentation step (the top
      // row's, at the view's edge, has none), and its click area in the
      // viewport's logical pixels, as "Browser fold hover" logs the rect
      // its painting fills.
      place(QStringLiteral("Browser fold edge %1").arg(node.path),
            QRect(isRightToLeft() ? fold.right() - 2 : fold.left(), fold.top(), 3, fold.height()));
      lines << QStringLiteral("Browser fold area %1: %2,%3 %4 x %5, step %6")
                   .arg(node.path)
                   .arg(fold.left())
                   .arg(fold.top())
                   .arg(fold.width())
                   .arg(fold.height())
                   .arg(m_tree->indentation());
    }
    if (!parts.eye.isEmpty()) {
      place(QStringLiteral("Browser eye %1").arg(node.path), parts.eye);
    }
    // The isolated marker (mitcad#3243, mitcad#3604), and the spans of it,
    // the eye and the name across the row, in the window's x, so that a
    // test sees them apart ("Browser isolated marker Root/Bolt:1 spans
    // 40-55, eye 60-77, name 100-140"), and its tooltip ("Browser isolated
    // marker Root/Bodies/Body1 tooltip "Isolated body"").
    // A body's or a sketch's unselectable marker (mitcad#3244) the same:
    // "Browser unselectable marker Root/Bodies/Body1 at x,y"; left of the
    // isolated one on a row that has both.
    const auto span = [this](const QRect& rect) {
      const int left = GlassCard::mapToHost(m_tree->viewport(), rect.topLeft()).x();
      return QStringLiteral("%1-%2").arg(left).arg(left + rect.width() - 1);
    };
    const auto placeMarker = [&](const QString& marker, const QRect& rect, const QString& tip) {
      place(QStringLiteral("Browser %1 marker %2").arg(marker, node.path), rect);
      lines << QStringLiteral("Browser %1 marker %2 spans %3, eye %4, name %5")
                   .arg(marker, node.path, span(rect), span(parts.eye), span(parts.name));
      lines << QStringLiteral("Browser %1 marker %2 tooltip \"%3\"").arg(marker, node.path, tip);
    };
    if (!parts.isolated.isEmpty()) {
      placeMarker(QStringLiteral("isolated"), parts.isolated, isolatedMarkerTip([item](int role) { return item->data(kName, role); }));
    }
    if (!parts.unselectable.isEmpty()) {
      placeMarker(QStringLiteral("unselectable"), parts.unselectable,
                  unselectableMarkerTip(item->data(kName, kUnselectableRole)));
    }
    if (!parts.radio.isEmpty()) {
      place(QStringLiteral("Browser radio %1").arg(node.path), parts.radio);
    }
    if (!parts.board.isEmpty()) {
      place(QStringLiteral("Browser board badge %1").arg(node.path), parts.board);
    }
    if (!parts.fx.isEmpty()) {
      place(QStringLiteral("Browser fx badge %1").arg(node.path), parts.fx); // mitcad#862
    }
    if (!parts.gear.isEmpty()) {
      place(QStringLiteral("Browser gear %1").arg(node.path), parts.gear); // mitcad#2778
    }
    if (!parts.links.isEmpty()) {
      place(QStringLiteral("Browser geometry link marker %1").arg(node.path), parts.links); // mitcad#3288
    }
    if (!parts.comments.isEmpty()) {
      place(QStringLiteral("Browser comment mark %1").arg(node.path), parts.comments); // mitcad#7223
    }
    // The Root row's preset icon, which opens Design Policy for the root
    // (mitcad#3547), with the conditions of its click (clickPart), for the
    // UI test that clicks it (mitcad#3621): "Browser preset icon Root at x,y".
    if (item->parent() == nullptr && node.type == BrowserNode::Type::Component && node.uid == QLatin1String("C0") &&
        node.occurrence.isEmpty() && !parts.icon.isEmpty()) {
      place(QStringLiteral("Browser preset icon %1").arg(node.path), parts.icon);
    }
    // A feature row's sketch buttons (mitcad#3199): each by its sketch
    // row's path, or the list's button by the feature's; and which of the
    // two the row shows.
    if (!parts.sketches.isEmpty()) {
      QStringList names;
      for (int i = 0; i < parts.sketchCount && i < item->childCount(); ++i) {
        names << item->child(i)->text(kName);
        if (!parts.sketchList) {
          place(QStringLiteral("Browser sketch button %1").arg(nodeOf(item->child(i)).path), parts.sketches.at(i));
        }
      }
      if (parts.sketchList) {
        place(QStringLiteral("Browser sketch list button %1").arg(node.path), parts.sketches.first());
      }
      lines << QStringLiteral("Browser sketch buttons %1: %2%3")
                   .arg(node.path, names.join(QStringLiteral(", ")),
                        parts.sketchList ? QStringLiteral(" as a list") : QString());
    }
    // The Show eye after each button (mitcad#7398), by its sketch row's
    // path, and what each shows (dimmed: hidden by a parent or Isolate).
    if (!parts.sketchEyes.isEmpty()) {
      QStringList states;
      for (int i = 0; i < parts.sketchEyes.size() && i < item->childCount(); ++i) {
        const QTreeWidgetItem* sketch = item->child(i);
        place(QStringLiteral("Browser sketch eye %1").arg(nodeOf(sketch).path), parts.sketchEyes.at(i));
        const bool dimmed =
            sketch->data(kName, kEyeIsolatedRole).toBool() || sketch->data(kName, kEyeParentRole).isValid();
        states << QStringLiteral("%1 %2").arg(sketch->text(kName),
                                              dimmed                                    ? QStringLiteral("dimmed")
                                              : sketch->data(kName, kEyeRole).toBool() ? QStringLiteral("shown")
                                                                                        : QStringLiteral("hidden"));
      }
      lines << QStringLiteral("Browser sketch eyes %1: %2").arg(node.path, states.join(QStringLiteral(", ")));
    }
    // A feature row whose result is in another component (mitcad#177).
    if (const QString linked = item->data(kName, kLinkedRole).toString(); !linked.isEmpty()) {
      lines << QStringLiteral("Browser linked %1 to %2").arg(node.path, linked);
    }
    // A sketch several features use, under one of them: its shared mark
    // (mitcad#1699).
    if (const int users = item->data(kName, kSharedRole).toInt(); users > 1) {
      lines << QStringLiteral("Browser shared %1: used by %2 features").arg(node.path).arg(users);
    }
  }
  lines << QStringLiteral("Browser names elided: %1").arg(elided);
  if (m_rows) {
    // With the Rows background (mitcad#419): a place right of every row's
    // box, at the middle row in sight, where a click reaches the 3D view.
    int right = -1;
    std::vector<QRect> whole; // the boxes of rows whose middle is in sight
    std::vector<QRect> gaps;  // the gaps between boxes in sight (mitcad#2414)
    for (QModelIndex index = m_tree->indexAt(QPoint(0, 0)); index.isValid(); index = m_tree->indexBelow(index)) {
      const QRect row = m_tree->visualRect(index);
      if (row.top() > viewport.bottom()) {
        break;
      }
      const QRect box = m_tree->rowBox(index);
      right = std::max(right, box.right());
      if (viewport.contains(row.center())) {
        whole.push_back(box);
      }
      if (const QRect gap = m_tree->gapBelow(index); !gap.isEmpty() && viewport.contains(gap)) {
        gaps.push_back(gap);
      }
    }
    // A place between two rows' boxes, the middle one in sight, where the
    // wheel scrolls the rows (mitcad#2414).
    if (!gaps.empty()) {
      place(QStringLiteral("Browser between rows"), gaps[gaps.size() / 2]);
    }
    if (!whole.empty() && viewport.right() - right > 16) {
      const QRect middle = whole[whole.size() / 2];
      place(QStringLiteral("Browser view beside the rows"),
            QRect(QPoint(right + 1, middle.top()), QPoint(viewport.right(), middle.bottom())));
    }
  }
  const QString logged = lines.join(QLatin1Char('\n'));
  // The places that were valid and are not: logged once, in a fixed order.
  QStringList gone;
  for (const QString& was : std::as_const(m_loggedPlaces)) {
    if (!places.contains(was)) {
      gone << was;
    }
  }
  gone.sort();
  if (logged != m_logged || !gone.isEmpty()) {
    m_logged = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
    for (const QString& was : std::as_const(gone)) {
      qDebug().noquote() << QStringLiteral("%1 out of sight").arg(was);
    }
  }
  m_loggedPlaces = places;
}

} // namespace mitcad

namespace mitcad {

void BrowserPanel::setScrollBarOnLeft(bool left) {
  if (left == m_scrollBarLeft) {
    return;
  }
  m_scrollBarLeft = left;
  if (m_leftBar == nullptr) {
    // The tree's bar keeps the range and the value (the wheel and the keys
    // scroll it); this one mirrors it and scrolls it when dragged.
    m_leftBar = new QScrollBar(Qt::Vertical, this);
    m_leftBar->setObjectName(QStringLiteral("browserLeftScrollBar"));
    m_leftBar->hide();
    QScrollBar* tree = m_tree->verticalScrollBar();
    connect(tree, &QScrollBar::rangeChanged, this, &BrowserPanel::placeLeftScrollBar);
    connect(tree, &QScrollBar::valueChanged, m_leftBar, &QScrollBar::setValue);
    connect(m_leftBar, &QScrollBar::valueChanged, tree, &QScrollBar::setValue);
    new PlaceWatcher(m_tree, [this] { placeLeftScrollBar(); });
  }
  m_tree->setVerticalScrollBarPolicy(left ? Qt::ScrollBarAlwaysOff : Qt::ScrollBarAsNeeded);
  placeLeftScrollBar();
}

void BrowserPanel::placeLeftScrollBar() {
  if (m_leftBar == nullptr) {
    return;
  }
  const QScrollBar* tree = m_tree->verticalScrollBar();
  const bool shown = m_scrollBarLeft && tree->maximum() > tree->minimum();
  m_leftBar->setRange(tree->minimum(), tree->maximum());
  m_leftBar->setPageStep(tree->pageStep());
  m_leftBar->setSingleStep(tree->singleStep());
  m_leftBar->setValue(tree->value());
  const int width = m_leftBar->sizeHint().width();
  // The tree moves right of the bar while it is shown.
  const QMargins margins(shown ? width : 0, 0, 0, 0);
  if (layout()->contentsMargins() != margins) {
    layout()->setContentsMargins(margins);
  }
  if (shown) {
    m_leftBar->setGeometry(0, m_tree->y(), width, m_tree->height());
    m_leftBar->raise();
  }
  if (m_leftBar->isHidden() == shown) {
    m_leftBar->setVisible(shown);
  }
  queueRowsRegion();
  TestSync::singleShot(0, this, [this] { logLayout(); });
}

// The Browser's row painting for the History list (mitcad#2427,
// BrowserRows.hpp): the roles it reads are the rows' own.
static_assert(browserRows::kEyeRole == kEyeRole && browserRows::kBindingsRole == kBindingsRole &&
                  browserRows::kEyeTipRole == kEyeTipRole && browserRows::kTextRole == kTextRole &&
                  browserRows::kOwnerMarkRole == kOwnerMarkRole &&
                  browserRows::kComponentColorRole == kComponentColorRole &&
                  browserRows::kEditNameRole == kEditNameRole,
              "BrowserRows.hpp's roles are the browser rows' (mitcad#2427)");

QStyledItemDelegate* browserRows::installDelegate(QAbstractItemView* view) {
  BrowserDelegate* delegate = chromeStyle() == ChromeStyle::Floating
                                  ? static_cast<BrowserDelegate*>(new SidebarDelegate(view))
                                  : static_cast<BrowserDelegate*>(new PanelDelegate(view));
  view->setItemDelegate(delegate);
  return delegate;
}

void browserRows::setEyeRight(QStyledItemDelegate* delegate, bool right) {
  if (auto* rows = dynamic_cast<BrowserDelegate*>(delegate)) {
    rows->setPlaces(false, right);
  }
}

void browserRows::setSpacing(QStyledItemDelegate* delegate, BrowserRowSpacing spacing) {
  if (auto* rows = dynamic_cast<BrowserDelegate*>(delegate)) {
    rows->setSpacing(spacing); // mitcad#4121
  }
}

browserRows::RowParts browserRows::rowParts(const QStyledItemDelegate* delegate, const QStyleOptionViewItem& option,
                                            const QModelIndex& index) {
  const auto* rows = dynamic_cast<const BrowserDelegate*>(delegate);
  if (rows == nullptr) {
    return {};
  }
  const BrowserDelegate::Parts parts = rows->parts(option, index);
  return {parts.eye, parts.fx, parts.name};
}

QIcon browserRows::levelIcon(const QIcon& icon, NoticeLevel level) {
  return QIcon(new LinkedIconEngine(icon, noticeIcon(level)));
}

void browserRows::paintComponentBar(QPainter* painter, const QRect& cell, int indentation, const QColor& color) {
  if (!color.isValid() || cell.isEmpty()) {
    return;
  }
  const QRectF bar(cell.left() - indentation + kComponentBarLeft, cell.top() + kComponentBarInset,
                   kComponentBarWidth, std::max(0, cell.height() - 2 * kComponentBarInset));
  painter->save();
  painter->setRenderHint(QPainter::Antialiasing);
  painter->setPen(Qt::NoPen);
  painter->setBrush(color);
  painter->drawRoundedRect(bar, 1.25, 1.25);
  painter->restore();
}

} // namespace mitcad
