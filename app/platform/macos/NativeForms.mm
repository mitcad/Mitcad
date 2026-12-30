// SPDX-License-Identifier: MIT
#import <AppKit/AppKit.h>

#include "../NativeForms.hpp"
#include "../NativeDialogs.hpp"
#include "NativeControls.hpp"
#include "NativeKeys.hpp"

#include <algorithm>
#include <cmath>
#include <iterator>
#include <memory>
#include <vector>

#include <QAction>
#include <QBuffer>
#include <QCoreApplication>
#include <QHash>
#include <QJsonObject>
#include <QPointer>
#include <QTextDocument>
#include <QTimer>
#include <QWidget>
#include <QtLogging>

#include "../../framework/CommandSession.hpp"
#include "../../browser/LibraryPicker.hpp"
#include "../../framework/ChoiceDropDowns.hpp"
#include "../../framework/CutTargetsPanel.hpp"
#include "../../framework/Icons.hpp"
#include "../../framework/InputPicks.hpp"
#include "../../framework/FeatureNameField.hpp"
#include "../../framework/KeyNames.hpp"
#include "../../framework/NoticeLevel.hpp"
#include "../../framework/ResultRows.hpp"
#include "../../framework/Theme.hpp"
#include "../../framework/UiSizes.hpp"
#include "../../mcp/LogNames.hpp"
#include "NativeColors.hpp"
#include "../../framework/TestSync.hpp"

namespace mitcad {
class AppKitCommandForm;
}

@interface MitcadCommandFormTarget : NSObject <NSTextFieldDelegate, NSMenuDelegate> {
@public
  mitcad::AppKitCommandForm* form;
}
- (void)performAction:(id)sender;
// The form got another size (mitcad#6699): the name field beside the title
// or under it.
- (void)formResized:(NSNotification*)notification;
// A result row's Copy (mitcad#1354): its menu item's represented object is
// the row's key and value.
- (void)copyResult:(id)sender;
// The pointer came over the panel's message or left it (mitcad#1333).
- (void)messageHovered:(BOOL)on;
// The pointer came over a selection field's button or left it
// (mitcad#4636): the input's key.
- (void)field:(NSString*)key hovered:(BOOL)on;
// The wheel over a value field (mitcad#1350): YES when it stepped the value.
- (BOOL)valueField:(NSTextField*)field wheel:(NSEvent*)event;
@end

// A command form's value field (mitcad#1350): the wheel over it while it
// has the keyboard steps its value, as the shared panel's field does;
// otherwise the wheel is the panel's, which scrolls.
@interface MitcadCommandValueField : NSTextField {
@public
  MitcadCommandFormTarget* __weak target;
}
@end

// The command panel's message (mitcad#1333): the pointer over it paints the
// places its notices name until it leaves, as the shared panel's
// CommandMessage does, through the same presenter action
// (CommandPresenter::Actions::messageHovered).
@interface MitcadCommandMessageField : NSTextField {
@public
  MitcadCommandFormTarget* __weak target;
}
@end

// A selection field's button (mitcad#4636, GitHub mitcad/Mitcad#1520): the
// pointer over it draws the field's picks in its colour in the view until
// it leaves, as the shared panel's FieldHoverWatch does, through the same
// presenter action (CommandPresenter::Actions::fieldHovered).
@interface MitcadCommandSelectButton : NSButton {
@public
  MitcadCommandFormTarget* __weak formTarget;
  NSString* fieldKey;
}
@end

namespace mitcad {
namespace {

// The caption column's widest caption; a longer one wraps rather than
// squeezing the controls beside it (mitcad#815).
constexpr CGFloat kCaptionWidth = 110;

NSString* nativeString(const QString& value) {
  const QByteArray utf8 = value.toUtf8();
  return [[NSString alloc] initWithBytes:utf8.constData()
                                length:static_cast<NSUInteger>(utf8.size())
                              encoding:NSUTF8StringEncoding];
}

// The fill of an error's or a warning's highlight box (mitcad#1040): the
// shared table's light and dark values (NoticeLevel), following the
// appearance.
NSColor* noticeFillColor(NoticeLevel level) {
  return mac::roleColor(level == NoticeLevel::Error ? ColorRole::ErrorFill : ColorRole::WarningFill);
}

QString qtString(NSString* value) {
  return value == nil ? QString() : QString::fromUtf8(value.UTF8String);
}

// Shared CAD artwork at `points` logical points, drawn at twice that for
// Retina screens.
NSImage* iconImage(const QIcon& icon, int points, const QString& description) {
  if (icon.isNull()) { return nil; }
  QByteArray data;
  QBuffer buffer(&data);
  buffer.open(QIODevice::WriteOnly);
  icon.pixmap(points * 2, points * 2).save(&buffer, "PNG");
  NSImage* image = [[NSImage alloc] initWithData:[NSData dataWithBytes:data.constData()
                                                              length:static_cast<NSUInteger>(data.size())]];
  image.size = NSMakeSize(points, points);
  image.accessibilityDescription = nativeString(description);
  return image;
}

// The points of the form's own artwork: `points` as they are, or at Command
// panel icon size where one is chosen (mitcad#7665). The form does not follow
// Icon size.
int panelPoints(int points) { return panelIconSizeChosen() ? panelIconSize(points) : points; }

NSImage* choiceImage(const QString& name, const QString& description) {
  return iconImage(themeIcon(name), panelPoints(20), description);
}

// The least size of a button with 20-point artwork: 32 x 28, the artwork
// with the same room around it where it is larger.
CGFloat artworkButtonWidth() { return std::max(32, panelPoints(20) + 12); }
CGFloat artworkButtonHeight() { return std::max(28, panelPoints(20) + 8); }

// The room of the controls beside the captions in the narrowest card: its
// 300 points less the form's insets, the caption column and their spacing.
constexpr int kNarrowControls = 300 - 28 - 110 - 8;

// A system symbol at the form's small control size.
NSImage* symbolImage(NSString* name, const QString& description) {
  NSImage* image = [NSImage imageWithSystemSymbolName:name accessibilityDescription:nativeString(description)];
  NSImageSymbolConfiguration* configuration =
      [NSImageSymbolConfiguration configurationWithPointSize:12 weight:NSFontWeightRegular];
  return image != nil ? [image imageWithSymbolConfiguration:configuration] : nil;
}

// A selection input's colour on its button, as the shared panel's swatch.
NSImage* swatchImage(const QColor& color) {
  NSColor* fill = [NSColor colorWithSRGBRed:color.redF() green:color.greenF() blue:color.blueF() alpha:color.alphaF()];
  return [NSImage imageWithSize:NSMakeSize(12, 12) flipped:NO drawingHandler:^BOOL(NSRect rect) {
    [fill setFill];
    [[NSBezierPath bezierPathWithRoundedRect:NSInsetRect(rect, 0.5, 0.5) xRadius:3 yRadius:3] fill];
    return YES;
  }];
}

// A choice tile's picture (InputDef::choiceTile) within 48 points.
NSImage* tileImage(const QImage& picture) {
  if (picture.isNull()) { return nil; }
  QByteArray data;
  QBuffer buffer(&data);
  buffer.open(QIODevice::WriteOnly);
  picture.save(&buffer, "PNG");
  NSImage* image = [[NSImage alloc] initWithData:[NSData dataWithBytes:data.constData()
                                                              length:static_cast<NSUInteger>(data.size())]];
  const QSize fitted = picture.size().scaled(48, 48, Qt::KeepAspectRatio);
  image.size = NSMakeSize(fitted.width(), fitted.height());
  return image;
}

// The fx toggle's artwork (InputDef::fxToggle, mitcad#1066): "fx" in bold
// italic, a template image the button tints for its state and appearance.
NSImage* fxImage(const QString& description) {
  NSFont* bold = [NSFont boldSystemFontOfSize:[NSFont systemFontSize]];
  NSFont* italic = [NSFontManager.sharedFontManager convertFont:bold toHaveTrait:NSItalicFontMask];
  NSAttributedString* text = [[NSAttributedString alloc]
      initWithString:@"fx"
          attributes:@{NSFontAttributeName : italic, NSForegroundColorAttributeName : NSColor.blackColor}];
  const NSSize size = text.size;
  NSImage* image = [NSImage imageWithSize:NSMakeSize(std::ceil(size.width) + 2, std::ceil(size.height))
                                  flipped:NO
                           drawingHandler:^BOOL(NSRect rect) {
                             (void)rect;
                             [text drawAtPoint:NSMakePoint(1, 0)];
                             return YES;
                           }];
  [image setTemplate:YES]; // `template` is a C++ keyword
  image.accessibilityDescription = nativeString(description);
  return image;
}

// An option's picture in a drop-down (InputDef::choiceImage) at `points`
// logical points (InputDef::choiceImageSize: a material's swatch,
// mitcad#1066).
NSImage* optionImage(const QImage& picture, int points) {
  if (picture.isNull() || points <= 0) { return nil; }
  QByteArray data;
  QBuffer buffer(&data);
  buffer.open(QIODevice::WriteOnly);
  picture.save(&buffer, "PNG");
  NSImage* image = [[NSImage alloc] initWithData:[NSData dataWithBytes:data.constData()
                                                              length:static_cast<NSUInteger>(data.size())]];
  const QSize fitted = picture.size().scaled(points, points, Qt::KeepAspectRatio);
  image.size = NSMakeSize(fitted.width(), fitted.height());
  return image;
}

NSStackView* column() {
  NSStackView* stack = [[NSStackView alloc] initWithFrame:NSZeroRect];
  stack.orientation = NSUserInterfaceLayoutOrientationVertical;
  stack.alignment = NSLayoutAttributeLeading;
  stack.spacing = 6;
  stack.detachesHiddenViews = YES;
  stack.translatesAutoresizingMaskIntoConstraints = NO;
  return stack;
}

NSStackView* line() {
  NSStackView* stack = [[NSStackView alloc] initWithFrame:NSZeroRect];
  stack.orientation = NSUserInterfaceLayoutOrientationHorizontal;
  stack.alignment = NSLayoutAttributeCenterY;
  stack.spacing = 6;
  stack.translatesAutoresizingMaskIntoConstraints = NO;
  return stack;
}

// What takes a line's free width: the controls before it keep their size.
NSView* spring() {
  NSView* view = [[NSView alloc] initWithFrame:NSZeroRect];
  view.translatesAutoresizingMaskIntoConstraints = NO;
  [view setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
  [view setContentCompressionResistancePriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
  return view;
}

void addFullWidth(NSStackView* parent, NSView* child) {
  child.translatesAutoresizingMaskIntoConstraints = NO;
  [parent addArrangedSubview:child];
  [child.leadingAnchor constraintEqualToAnchor:parent.leadingAnchor
                                     constant:parent.edgeInsets.left].active = YES;
  [child.trailingAnchor constraintEqualToAnchor:parent.trailingAnchor
                                      constant:-parent.edgeInsets.right].active = YES;
}

// A wrapping label; `kind` an NSTextField subclass (the panel's message).
NSTextField* label(const QString& text, bool secondary = false, Class kind = nil) {
  NSTextField* field = [(kind != nil ? kind : NSTextField.class) wrappingLabelWithString:nativeString(text)];
  field.font = secondary ? [NSFont systemFontOfSize:[NSFont smallSystemFontSize]]
                         : [NSFont systemFontOfSize:[NSFont systemFontSize]];
  field.textColor = secondary ? NSColor.secondaryLabelColor : NSColor.labelColor;
  field.selectable = YES;
  [field setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                 forOrientation:NSLayoutConstraintOrientationHorizontal];
  return field;
}

// The caption beside an input, in the caption column (mitcad#815).
NSTextField* captionLabel(const QString& text, const QString& tooltip) {
  NSTextField* field = label(text);
  field.selectable = NO;
  field.toolTip = nativeString(tooltip);
  field.preferredMaxLayoutWidth = kCaptionWidth;
  field.translatesAutoresizingMaskIntoConstraints = NO;
  [field.widthAnchor constraintLessThanOrEqualToConstant:kCaptionWidth].active = YES;
  [field setContentHuggingPriority:NSLayoutPriorityDefaultHigh forOrientation:NSLayoutConstraintOrientationHorizontal];
  [field setContentCompressionResistancePriority:NSLayoutPriorityDefaultHigh
                                 forOrientation:NSLayoutConstraintOrientationHorizontal];
  return field;
}

void setHidden(NSView* view, bool hidden) {
  if (view != nil && static_cast<bool>(view.hidden) != hidden) { view.hidden = hidden; }
}

void setHidden(NSGridRow* row, bool hidden) {
  if (row != nil && static_cast<bool>(row.hidden) != hidden) { row.hidden = hidden; }
}

// The inputs: captions in the first column beside their controls in the
// second, which takes the rest of the width, as the shared panel's
// QFormLayout (mitcad#815). A hidden row takes no space, and no row's
// constraints depend on another row's views.
NSGridView* formGrid() {
  NSGridView* grid = [NSGridView gridViewWithNumberOfColumns:2 rows:0];
  grid.translatesAutoresizingMaskIntoConstraints = NO;
  grid.rowSpacing = 0;
  grid.columnSpacing = 8;
  grid.yPlacement = NSGridCellPlacementCenter;
  [grid columnAtIndex:0].xPlacement = NSGridCellPlacementLeading;
  [grid columnAtIndex:1].xPlacement = NSGridCellPlacementFill;
  return grid;
}

// A caption (none: an empty cell) and its controls.
NSGridRow* gridRow(NSGridView* grid, NSView* caption, NSView* field, CGFloat top, CGFloat bottom) {
  field.translatesAutoresizingMaskIntoConstraints = NO;
  NSView* first = NSGridCell.emptyContentView;
  if (caption != nil) {
    caption.translatesAutoresizingMaskIntoConstraints = NO;
    first = caption;
  }
  NSGridRow* row = [grid addRowWithViews:@[first, field]];
  row.topPadding = top;
  row.bottomPadding = bottom;
  return row;
}

// A row across both columns, as the shared form's spanning rows.
NSGridRow* spanningRow(NSGridView* grid, NSView* view, CGFloat top, CGFloat bottom) {
  view.translatesAutoresizingMaskIntoConstraints = NO;
  NSGridRow* row = [grid addRowWithViews:@[view, NSGridCell.emptyContentView]];
  [row mergeCellsInRange:NSMakeRange(0, 2)];
  [row cellAtIndex:0].xPlacement = NSGridCellPlacementFill;
  row.topPadding = top;
  row.bottomPadding = bottom;
  return row;
}

QString displaySelection(const InputDef& input, int count) {
  if (input.targetScope) {
    // An operation's target bodies, as the shared form's (mitcad#3545).
    return targetScopeText(count);
  }
  if (count == 0) {
    // Match the shared form: an optional single pick is none, while an
    // empty optional list can stand for all of its candidates.
    return input.min > 0 ? QObject::tr("Select") : input.max == 1 ? QObject::tr("None") : QObject::tr("None (all)");
  }
  return QObject::tr("%1 selected").arg(count);
}

// The title of a selection button: the input taking the picks says
// Selecting…, with its count while it has picks; the others their own
// title (the Qt panel's showSelectCaption, mitcad#3541).
QString selectionTitle(const InputDef& input, int count, bool active) {
  if (!active) {
    return displaySelection(input, count);
  }
  // An empty target scope keeps its words (every eligible body).
  return count == 0 && !input.targetScope ? QObject::tr("Selecting…")
                                          : QObject::tr("Selecting… (%1)").arg(displaySelection(input, count));
}

bool sameNote(const InputNote& a, const InputNote& b) {
  return a.text == b.text && a.actions == b.actions && a.icons == b.icons && a.oneLine == b.oneLine &&
         a.notice == b.notice && a.noticeLevel == b.noticeLevel;
}

} // namespace

class AppKitCommandForm final : public NativeCommandForm {
public:
  AppKitCommandForm(CommandSession& session, QWidget* parameterOwner)
      : m_session(&session), m_def(session.def()), m_state(session.state()),
        m_expressionHost(nativeExpressionHost(parameterOwner)) {
    m_logTimer.setSingleShot(true);
    m_logTimer.setInterval(0);
    QObject::connect(&m_logTimer, &QTimer::timeout, &session, [this] { logLayout(); });
    TestSync::watch(&m_logTimer);
    // The choices' icon buttons or lists as Preferences says, at once, as
    // the shared panel's (mitcad#7660).
    QObject::connect(&ChoiceDropDownsNotifier::instance(), &ChoiceDropDownsNotifier::choiceDropDownsChanged, &m_logTimer,
                     [this] { followChoiceDropDowns(); });
    m_target = [MitcadCommandFormTarget new];
    m_target->form = this;
    m_root = column();
    m_root.edgeInsets = NSEdgeInsetsMake(12, 14, 8, 14);
    m_root.spacing = 10;
    m_root.accessibilityIdentifier = @"commandPanel";
    // The title row, as the shared panel's: the command's CAD artwork, its
    // name, then its commands (addHeaderAction).
    m_header = line();
    m_header.spacing = 8;
    m_header.distribution = NSStackViewDistributionFill;
    if (NSImage* artwork = iconImage(themeIcon(m_def.icon), panelPoints(24), m_def.name)) {
      NSImageView* icon = [NSImageView imageViewWithImage:artwork];
      icon.translatesAutoresizingMaskIntoConstraints = NO;
      icon.accessibilityIdentifier = @"commandIcon";
      [icon.widthAnchor constraintEqualToConstant:panelPoints(24)].active = YES;
      [icon.heightAnchor constraintEqualToConstant:panelPoints(24)].active = YES;
      [m_header addArrangedSubview:icon];
    }
    NSTextField* title = label(m_def.name + (session.isEditing() ? QObject::tr(" (edit)") : QString()));
    title.font = [NSFont systemFontOfSize:[NSFont systemFontSize] weight:NSFontWeightSemibold];
    title.accessibilityIdentifier = @"commandTitle";
    [title setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
    [m_header addArrangedSubview:title];
    m_title = title;
    addFullWidth(m_root, m_header);
    m_fields = column();
    addFullWidth(m_root, m_fields);
    // An inspection's answer as rows of names and values right under the
    // picks (mitcad#1354), as the shared panel's ResultRows: in a rounded,
    // lightly tinted box, hidden while there are none.
    m_resultBox = [[NSView alloc] initWithFrame:NSZeroRect];
    m_resultBox.translatesAutoresizingMaskIntoConstraints = NO;
    m_resultBox.accessibilityIdentifier = @"commandResultRows";
    m_resultBox.hidden = YES;
    NSBox* tint = [[NSBox alloc] initWithFrame:NSZeroRect];
    tint.boxType = NSBoxCustom;
    tint.borderWidth = 0;
    tint.cornerRadius = 8;
    tint.fillColor = NSColor.quaternaryLabelColor;
    tint.translatesAutoresizingMaskIntoConstraints = NO;
    [m_resultBox addSubview:tint];
    m_resultRows = column();
    m_resultRows.spacing = 4;
    [m_resultBox addSubview:m_resultRows];
    [NSLayoutConstraint activateConstraints:@[
      [tint.leadingAnchor constraintEqualToAnchor:m_resultBox.leadingAnchor],
      [tint.trailingAnchor constraintEqualToAnchor:m_resultBox.trailingAnchor],
      [tint.topAnchor constraintEqualToAnchor:m_resultBox.topAnchor],
      [tint.bottomAnchor constraintEqualToAnchor:m_resultBox.bottomAnchor],
      [m_resultRows.leadingAnchor constraintEqualToAnchor:m_resultBox.leadingAnchor constant:8],
      [m_resultRows.trailingAnchor constraintEqualToAnchor:m_resultBox.trailingAnchor constant:-8],
      [m_resultRows.topAnchor constraintEqualToAnchor:m_resultBox.topAnchor constant:6],
      [m_resultRows.bottomAnchor constraintEqualToAnchor:m_resultBox.bottomAnchor constant:-6]
    ]];
    addFullWidth(m_root, m_resultBox);
    m_sections = column();
    m_sections.accessibilityIdentifier = @"commandSections";
    m_sections.hidden = YES;
    addFullWidth(m_root, m_sections);
    m_result = label(QString());
    m_result.accessibilityIdentifier = @"commandResult";
    m_result.hidden = YES;
    addFullWidth(m_root, m_result);
    // The pointer over it paints the places its notices name (mitcad#1333).
    m_message = (MitcadCommandMessageField*)label(QString(), true, MitcadCommandMessageField.class);
    m_message->target = m_target;
    m_message.accessibilityIdentifier = @"commandMessage";
    m_message.hidden = YES;
    addFullWidth(m_root, m_message);
    // OK and Cancel apart from the inputs (nativeFooterView): the window
    // keeps them in view under the inputs, which scroll above them.
    m_footer = line();
    m_footer.distribution = NSStackViewDistributionFill;
    m_footer.edgeInsets = NSEdgeInsetsMake(6, 14, 12, 14);
    m_footer.accessibilityIdentifier = @"commandButtons";
    [m_footer addArrangedSubview:spring()];
    // A command that repeats (BUILD's Place, mitcad#375) keeps what it
    // applied: its Cancel only closes it.
    NSButton* cancel = button(m_def.repeats ? QObject::tr("Close") : QObject::tr("Cancel"), QStringLiteral("cancel"));
    cancel.accessibilityIdentifier = @"commandCancel";
    // A command's Escape hook belongs to the document responder chain
    // (3D Print's bed face choice, mitcad#857). Its Cancel button remains
    // an unconditional rejection, including when activated with Space.
    cancel.keyEquivalent = m_def.escape ? @"" : @"\033";
    cancel.toolTip = nativeString((m_def.repeats ? QObject::tr("Close; what was placed stays (%1)")
                                                 : QObject::tr("Close without changes (%1)"))
                                      .arg(nativeKeyText(Qt::Key_Escape)));
    m_ok = button(m_def.apply               ? (m_def.okLabel.isEmpty() ? QObject::tr("OK") : m_def.okLabel)
                  : m_def.inspect           ? QObject::tr("Close")
                  : m_def.okLabel.isEmpty() ? QObject::tr("OK")
                                            : m_def.okLabel,
                  QStringLiteral("accept"));
    m_ok.accessibilityIdentifier = @"commandOk";
    m_ok.keyEquivalent = @"\r";
    if (okAgain()) {
      // Its Shift + click (mitcad#2670), said as the Qt panel says it.
      m_ok.toolTip = nativeString(
          session.isEditing() ? m_def.editCopy.tooltip
                              : QObject::tr("Create the feature (%1; %2-click: create it and start another)")
                                    .arg(nativeKeyText(Qt::Key_Return), nativeModifierText(Qt::ShiftModifier)));
    }
    for (NSButton* control in @[cancel, m_ok]) {
      [control setContentHuggingPriority:NSLayoutPriorityDefaultHigh
                          forOrientation:NSLayoutConstraintOrientationHorizontal];
      [control.widthAnchor constraintGreaterThanOrEqualToConstant:64].active = YES;
      [m_footer addArrangedSubview:control];
      // A horizontal stack's optional centre alignment can discard its
      // vertical padding. Preserve the whole button frame within the
      // declared insets, including AppKit's alignment outsets (mitcad#993).
      const NSEdgeInsets alignment = control.alignmentRectInsets;
      [NSLayoutConstraint activateConstraints:@[
        [control.topAnchor constraintGreaterThanOrEqualToAnchor:m_footer.topAnchor
                                                       constant:m_footer.edgeInsets.top + alignment.top],
        [control.bottomAnchor constraintLessThanOrEqualToAnchor:m_footer.bottomAnchor
                                                      constant:-(m_footer.edgeInsets.bottom + alignment.bottom)]
      ]];
    }
    refreshInputColors(m_def, m_state);
    rebuildFields();
    session.setPresenter(*this);
  }

  ~AppKitCommandForm() override {
    // AppKit's target and delegates are non-owning. Clear the controller's
    // back pointer before any retained view can send another event.
    m_target->form = nullptr;
    [NSNotificationCenter.defaultCenter removeObserver:m_target];
    m_name.delegate = nil;
    if (m_picker != nullptr) { m_picker->close(); }
    for (const Row& row : m_rows) {
      row.edit.delegate = nil;
    }
  }

  void* nativeView() const override { return (__bridge void*)m_root; }
  void* nativeFooterView() const override { return (__bridge void*)m_footer; }

  void addSection(QWidget* section) override {
    if (section == nullptr) return;
    Section added;
    // Keep the retained presenter an embedded widget, not a hidden top-level
    // window with window-sized Qt layout constraints. This host is never shown.
    section->setParent(m_sectionHost.get());
    section->setProperty("nativeCompactPanel", true);
    added.presenter.reset(section);
    added.view = createNativeWidgetView(section);
    addFullWidth(m_sections, (__bridge NSView*)added.view->nativeView());
    m_sections.hidden = NO;
    m_auxiliary.push_back(std::move(added));
    requestLayout();
  }

  void editBecameNew() override {
    // No longer an edit (mitcad#7314): its title, and OK's Shift + click is
    // a new one's.
    m_title.stringValue = nativeString(m_def.name);
    m_ok.toolTip = nativeString(QObject::tr("Create the feature (%1; %2-click: create it and start another)")
                                    .arg(nativeKeyText(Qt::Key_Return), nativeModifierText(Qt::ShiftModifier)));
  }

  // The feature's name after the command's name in the title row, or on a
  // line of its own under it while the row has no room (mitcad#6699), as the
  // shared panel's (TitleRowField); logged as the shared panel logs it.
  void setFeatureName(const FeatureName& name) override {
    if (m_name == nil) {
      if (!name.shown) { return; }
      m_name = [NSTextField textFieldWithString:@""];
      m_name.translatesAutoresizingMaskIntoConstraints = NO;
      m_name.identifier = @"featureName";
      m_name.accessibilityIdentifier = @"commandFeatureName";
      m_name.font = [NSFont systemFontOfSize:[NSFont systemFontSize]];
      m_name.cell.scrollable = YES;
      m_name.cell.usesSingleLineMode = YES;
      m_name.delegate = m_target;
      [m_name setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
      [m_name setContentCompressionResistancePriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
      m_root.postsFrameChangedNotifications = YES;
      [NSNotificationCenter.defaultCenter addObserver:m_target
                                             selector:@selector(formResized:)
                                                 name:NSViewFrameDidChangeNotification
                                               object:m_root];
      putName(true);
    }
    // Several features: it keeps its place, empty and disabled.
    setHidden(m_name, !name.shown && !name.several);
    m_name.enabled = name.shown;
    if (const QString text = name.shown ? name.text() : QString(); qtString(m_name.stringValue) != text) {
      m_name.stringValue = nativeString(text);
    }
    m_name.placeholderString =
        nativeString(name.shown ? name.defaultName : FeatureNameField::tr("Default names"));
    const QString tip = FeatureNameField::tooltipOf(name);
    m_name.toolTip = nativeString(tip);
    m_name.accessibilityLabel = nativeString(FeatureNameField::accessibleNameOf(name));
    m_name.accessibilityHelp = nativeString(tip);
    placeName();
    requestLayout();
    if (const QString shown = name.shown ? name.name : QString(); !name.typed && shown != m_loggedName) {
      m_loggedName = shown;
      qDebug().noquote() << QStringLiteral("Panel %1 name: %2").arg(m_def.name, shown);
    }
  }

  // Beside the title while the title, whole on one line, the icon and the
  // row's buttons leave the field room to read a default name (Extrude10).
  // Not while it is typed in: moving it would end the typing.
  void placeName() {
    if (m_name == nil || m_name.currentEditor != nil) { return; }
    const CGFloat room = NSWidth(m_root.bounds) - m_root.edgeInsets.left - m_root.edgeInsets.right;
    if (room <= 0) { return; }
    CGFloat taken = 0;
    for (NSView* view in m_header.arrangedSubviews) {
      if (view == m_name || view.hidden) { continue; }
      taken += (view == m_title ? std::ceil(m_title.attributedStringValue.size.width) + 4 : view.fittingSize.width) +
               m_header.spacing;
    }
    const CGFloat wanted = std::ceil([@"Extrude10" sizeWithAttributes:@{NSFontAttributeName : m_name.font}].width) + 16;
    const bool beside = m_name.hidden || taken + wanted <= room;
    if (beside != m_nameBeside) { putName(beside); }
  }

  void addHeaderAction(QAction* action) override {
    if (action == nullptr) {
      return;
    }
    // "command_solid.parameters": "parameters", as the shared header's.
    const QString id = action->objectName().section(QLatin1Char('.'), -1);
    const QString name = QString(action->text()).remove(QLatin1Char('&'));
    const QString kind = QStringLiteral("header|%1").arg(m_headerActions.size());
    NSImage* image = iconImage(action->icon(), panelPoints(18), name);
    NSButton* control = image != nil ? iconButton(image, name, kind) : button(name, kind);
    control.accessibilityIdentifier = nativeString(QStringLiteral("commandHeader_") + id);
    control.accessibilityLabel = nativeString(name);
    control.toolTip = nativeString(action->toolTip().isEmpty() ? name : action->toolTip());
    control.enabled = action->isEnabled();
    [m_header addArrangedSubview:control];
    m_headerActions.push_back({QPointer<QAction>(action), control});
    placeName(); // less room for the name field (mitcad#6699)
  }

  void refresh(const CommandState& state) override {
    m_state = state;
    refreshInputColors(m_def, state);
    bool structureChanged = false;
    for (const InputDef& input : m_def.inputs) {
      if (input.type == InputDef::Type::List && m_counts.value(input.id, -1) != state.rows(input.id)) {
        structureChanged = true;
      }
    }
    if (structureChanged) {
      rebuildFields();
    }
    for (Row& row : m_rows) {
      const CommandState scope = row.list.isEmpty() ? state : state.row(row.list, row.index);
      const InputDef& input = *row.input;
      bool visible = !input.visible || input.visible(scope);
      if (!row.list.isEmpty()) {
        const InputDef& owner = m_def.inputs[m_def.inputIndex(row.list)];
        visible = visible && (!owner.visible || owner.visible(state));
      }
      // A label that follows other inputs (a pattern's Spacing or Extent).
      if (row.caption != nil && input.labelFor) {
        const QString text = input.labelFor(scope);
        if (qtString(row.caption.stringValue) != text) {
          row.caption.stringValue = nativeString(text);
          // As the shared panel logs it (the tools' rows, mitcad#1066).
          qDebug().noquote() << QStringLiteral("Panel %1 label %2: %3").arg(m_def.name, row.key, text);
        }
      }
      switch (input.type) {
      case InputDef::Type::Value:
      case InputDef::Type::Text:
        if (qtString(row.edit.stringValue) != scope.text(input.id)) {
          row.edit.stringValue = nativeString(scope.text(input.id));
        }
        if (row.mark != nil) {
          refreshMark(row, input.markFor(scope));
        }
        // What the feature's own parameter is, as a sketch dimension's
        // tooltip says (mitcad#250).
        if (input.type == InputDef::Type::Value && !scope.parameterTooltip(input.id).isEmpty()) {
          row.edit.toolTip = nativeString(ParameterField::stepTooltip(
              scope.parameterTooltip(input.id) + QLatin1Char('\n') +
              QObject::tr("Type name = value to rename it; a click on a dimension "
                          "or a value in the view inserts its name")));
        }
        break;
      case InputDef::Type::Choice:
        refreshChoices(row, scope);
        break;
      case InputDef::Type::Check:
      case InputDef::Type::Flip:
        row.check.state = scope.checked(input.id) ? NSControlStateValueOn : NSControlStateValueOff;
        if (input.disclosure) {
          row.check.accessibilityValue = nativeString(scope.checked(input.id) ? QObject::tr("Expanded")
                                                                              : QObject::tr("Collapsed"));
        }
        break;
      case InputDef::Type::Selection: {
        const QColor swatch = colorOf(row.key);
        if (row.swatch != swatch) {
          row.swatch = swatch;
          row.select.image = swatchImage(swatch);
        }
        const Selection& items = scope.items(input.id);
        row.selectCount = static_cast<int>(items.size());
        showSelectState(row);
        row.clear.enabled = !items.isEmpty();
        if (row.order != nil) {
          refreshOrder(row, items);
        }
        if (row.targetList != nil) {
          refreshTargetList(row, scope);
        }
        break;
      }
      case InputDef::Type::CutTargets:
        row.targets->setScope(scope.object(input.id));
        break;
      case InputDef::Type::Note: {
        const InputNote note = input.noteFor ? input.noteFor(scope) : InputNote();
        visible = visible && !note.isEmpty();
        refreshNote(row, note);
        break;
      }
      case InputDef::Type::List:
        break;
      }
      setRowShown(row, visible);
      updateNote(row);
    }
    for (const HeaderAction& header : m_headerActions) {
      header.button.enabled = !header.action.isNull() && header.action->isEnabled();
    }
    for (const Section& section : m_auxiliary) section.view->refresh();
    refreshControlAvailability();
    // The row of a value arrow the pointer is on, as the rows show now
    // (made again, shown or hidden; mitcad#3833).
    if (!m_highlightedInput.isEmpty()) {
      if (Row* row = findRow(m_highlightedInput)) {
        paintRowHover(*row, shown(*row));
      }
    }
    requestLayout();
  }

  // The row of the input whose arrow the pointer is on in the 3D view
  // (mitcad#3833), as the shared panel's band: HoverFill of the control
  // radius behind its caption and its controls while the row shows;
  // nothing unfolds, scrolls or changes size. Logged as the shared panel
  // logs it.
  void setInputHighlighted(const QString& key) override {
    if (key == m_highlightedInput) {
      return;
    }
    if (Row* old = m_highlightedInput.isEmpty() ? nullptr : findRow(m_highlightedInput)) {
      paintRowHover(*old, false);
    }
    m_highlightedInput = key;
    Row* row = key.isEmpty() ? nullptr : findRow(key);
    const bool on = row != nullptr && shown(*row);
    if (on) {
      paintRowHover(*row, true);
    }
    qDebug().noquote() << (key.isEmpty() ? QStringLiteral("Panel %1 input highlight none").arg(m_def.name)
                           : on          ? QStringLiteral("Panel %1 input %2 highlighted").arg(m_def.name, key)
                                         : QStringLiteral("Panel %1 input %2 highlighted, its row not shown")
                                               .arg(m_def.name, key));
  }

  void paintRowHover(Row& row, bool on) {
    NSColor* fill = mac::roleColor(ColorRole::HoverFill);
    NSView* __strong views[] = {row.caption, row.box};
    for (NSView* view : views) {
      if (view == nil) {
        continue;
      }
      view.wantsLayer = YES;
      view.layer.cornerRadius = on ? kControlRadius : 0;
      view.layer.backgroundColor = on ? fill.CGColor : nil;
    }
  }

  void setPreviewReport(const QJsonObject& report) override {
    for (Row& row : m_rows) {
      if (row.targets) {
        // The whole report, as the Qt panel's (mitcad#2118).
        row.targets->setPreviewResult(report);
        row.targetsView->refresh();
      }
    }
  }

  void inputActionApplied(const QString& key) override {
    m_pendingStructure.remove(key);
    refreshControlAvailability();
  }

  bool inputEnabled(const QString& key) const override {
    for (auto pending = m_pendingStructure.cbegin(); pending != m_pendingStructure.cend(); ++pending) {
      if (key == pending.value() || key.startsWith(pending.value() + QLatin1Char('.'))) {
        return false;
      }
    }
    return true;
  }

  void setActiveSelection(const QString& key) override {
    m_active = key;
    for (Row& row : m_rows) {
      if (row.select != nil) {
        showSelectState(row);
      }
    }
  }

  void setInputError(const QString& key, const QString& text) override {
    m_notes[key].first = text;
    if (Row* row = findRow(key)) {
      updateNote(*row);
      requestLayout();
    }
  }

  void setValueHint(const QString& key, const QString& text) override {
    m_notes[key].second = text;
    if (Row* row = findRow(key)) {
      updateNote(*row);
      requestLayout();
    }
  }

  void setNoteTip(const QString& key, const QString& tip) override {
    m_noteTips[key] = tip;
    if (Row* row = findRow(key)) {
      updateNote(*row);
    }
  }

  // An empty value the model works out (InputDef::autoText, mitcad#656).
  void setPlaceholder(const QString& key, const QString& text) override {
    if (Row* row = findRow(key); row != nullptr && row->edit != nil) {
      row->edit.placeholderString = nativeString(text);
    }
  }

  void setMessage(const QString& text, NoticeLevel level) override {
    // As the Qt panel shows it (mitcad#1040): an error or a warning in a
    // highlight box the panel's width, in the level's fill, with its symbol
    // and word, kept until the next message replaces it; hints, progress
    // and information as plain secondary text.
    const bool changed = text != m_messageText || level != m_messageLevel;
    m_messageText = text;
    m_messageLevel = level;
    const bool boxed = isProblem(level) && !text.isEmpty();
    m_message.wantsLayer = YES;
    m_message.layer.cornerRadius = boxed ? 6 : 0;
    m_message.drawsBackground = boxed;
    m_message.backgroundColor = boxed ? noticeFillColor(level) : NSColor.clearColor;
    m_message.accessibilityValue = nativeString(noticeLevelName(level));
    if (boxed) {
      NSColor* tint = mac::noticeTint(level); // the system's red or yellow (mitcad#1041)
      NSMutableAttributedString* shown = [[NSMutableAttributedString alloc] init];
      NSImage* image = [NSImage imageWithSystemSymbolName:nativeString(noticeSymbolName(level))
                                 accessibilityDescription:nativeString(noticeLevelWord(level))];
      if (image != nil) {
        NSTextAttachment* attachment = [[NSTextAttachment alloc] init];
        attachment.image = [image imageWithSymbolConfiguration:[NSImageSymbolConfiguration
                                                                   configurationWithPaletteColors:@[ tint ]]];
        [shown appendAttributedString:[NSAttributedString attributedStringWithAttachment:attachment]];
        [shown appendAttributedString:[[NSAttributedString alloc] initWithString:@" "]];
      }
      NSFont* font = m_message.font != nil ? m_message.font : [NSFont systemFontOfSize:NSFont.smallSystemFontSize];
      NSFont* bold = [NSFontManager.sharedFontManager convertFont:font toHaveTrait:NSBoldFontMask];
      [shown appendAttributedString:[[NSAttributedString alloc]
                                        initWithString:nativeString(noticeLevelWord(level) + QStringLiteral(": "))
                                            attributes:@{NSFontAttributeName : bold, NSForegroundColorAttributeName : tint}]];
      [shown appendAttributedString:[[NSAttributedString alloc]
                                        initWithString:nativeString(text)
                                            attributes:@{NSFontAttributeName : font, NSForegroundColorAttributeName : NSColor.labelColor}]];
      m_message.attributedStringValue = shown;
    } else {
      m_message.stringValue = nativeString(text);
      m_message.textColor = NSColor.secondaryLabelColor;
    }
    m_message.hidden = text.isEmpty();
    // A message taken away is no longer under the pointer (mitcad#1333).
    if (text.isEmpty()) { messageHovered(false); }
    // Refresh the appearance above, but log and lay out only a changed
    // message, as the shared Qt panel does.
    if (!changed) return;
    if (boxed) {
      qDebug().noquote() << QStringLiteral("Panel %1 message box: %2: %3")
                                .arg(m_def.name, noticeLevelName(level), logname::text(text));
    }
    requestLayout();
  }

  void setResult(const QString& text) override {
    Inspection result;
    result.text = text;
    setInspection(result);
  }

  // An inspection's answer (mitcad#1354): its rows of names and values
  // where it has them (Measure's Distance, Δx, Δy, Δz, then a group for
  // each pick), as the shared panel's ResultRows shows them, else its text.
  void setInspection(const Inspection& result) override {
    const bool rows = !result.values.empty() || !result.groups.empty();
    // The command definitions return simple HTML. AppKit labels preserve
    // readable paragraphs without routing the result through a Qt widget.
    // The text all the same: the panel's state for live MCP (shownState).
    QTextDocument document;
    document.setHtml(result.text);
    m_result.stringValue = nativeString(document.toPlainText());
    m_result.hidden = rows || result.text.isEmpty();
    if (rows || !m_resultBox.hidden) {
      setResultRows(result);
    }
    requestLayout();
  }

  void setOkEnabled(bool enabled) override { m_ok.enabled = enabled; }

  // What the controls show, for live MCP (mitcad#265).
  QJsonObject shownState() const override {
    QJsonObject notes;
    for (auto it = m_notes.cbegin(); it != m_notes.cend(); ++it) {
      if (!it.value().first.isEmpty()) {
        notes.insert(it.key(), QJsonObject{{QStringLiteral("error"), it.value().first}});
      } else if (!it.value().second.isEmpty()) {
        notes.insert(it.key(), QJsonObject{{QStringLiteral("hint"), it.value().second}});
      }
    }
    return {{QStringLiteral("message"), m_message.hidden ? QString() : m_messageText},
            {QStringLiteral("message_level"), noticeLevelName(m_messageLevel)},
            {QStringLiteral("result"), qtString(m_result.stringValue)},
            {QStringLiteral("ok_enabled"), static_cast<bool>(m_ok.enabled)},
            {QStringLiteral("notes"), notes}};
  }

  bool focusFirstValue() override {
    // A value marked to take the keyboard first (mitcad#2098), else the
    // first shown one.
    for (const bool marked : {true, false}) {
      for (const Row& row : m_rows) {
        if (row.input->type == InputDef::Type::Value && (!marked || row.input->keyboardFirst) && shown(row)) {
          return focusValue(row.key);
        }
      }
    }
    return false;
  }

  bool focusValue(const QString& key) override {
    const Row* row = findRow(key);
    if (row == nullptr || row->edit == nil || !shown(*row) || m_root.window == nil) {
      return false;
    }
    [m_root.window makeFirstResponder:row->edit];
    [row->edit selectText:nil];
    editing(key, true);
    return true;
  }

  bool insertIntoValue(const QString& key, const QString& text) override {
    const Row* row = findRow(key);
    if (row == nullptr || row->edit == nil || !shown(*row) || m_root.window == nil) {
      return false;
    }
    // The field takes the keyboard back; the name goes at the end of its
    // text (AppKit selects all of it when it takes the keyboard).
    NSTextField* field = row->edit;
    [m_root.window makeFirstResponder:field];
    NSText* editor = field.currentEditor;
    if (editor == nil) {
      return false;
    }
    editor.selectedRange = NSMakeRange(editor.string.length, 0);
    [editor replaceCharactersInRange:editor.selectedRange withString:nativeString(text)];
    editing(key, true);
    qDebug().noquote() << QStringLiteral("Panel %1 input %2: inserted %3, now %4")
                              .arg(m_def.name, key, text, qtString(field.stringValue));
    textChanged(field);
    return true;
  }

  void logLayout() const override {
    [m_root layoutSubtreeIfNeeded];
    for (const Row& row : m_rows) {
      NSView* control = row.edit != nil ? static_cast<NSView*>(row.edit)
                          : row.select != nil ? static_cast<NSView*>(row.select)
                          : row.picker != nil ? static_cast<NSView*>(row.picker)
                          : row.popup != nil ? static_cast<NSView*>(row.popup)
                          : row.check != nil ? static_cast<NSView*>(row.check)
                          : row.tile != nil ? static_cast<NSView*>(row.tile)
                                             : static_cast<NSView*>(row.box);
      const NSPoint at = [control convertPoint:NSMakePoint(NSMidX(control.bounds), NSMidY(control.bounds))
                                        toView:nil];
      NSView* content = m_root.window.contentView;
      const int x = static_cast<int>(at.x);
      const int y = static_cast<int>(content.bounds.size.height - at.y);
      qDebug().noquote() << QStringLiteral("Panel %1 input %2 at %3,%4%5")
                                .arg(m_def.name, row.key).arg(x).arg(y)
                                .arg(shown(row) ? QString() : QStringLiteral(" (hidden)"));
      if (row.mark != nil && !row.mark.hidden && shown(row)) {
        // A value field's mark (mitcad#980).
        const NSPoint point = [row.mark convertPoint:NSMakePoint(NSMidX(row.mark.bounds), NSMidY(row.mark.bounds))
                                              toView:nil];
        qDebug().noquote() << QStringLiteral("Panel %1 mark %2 at %3,%4")
                                  .arg(m_def.name, row.key)
                                  .arg(static_cast<int>(point.x))
                                  .arg(static_cast<int>(content.bounds.size.height - point.y));
      }
      for (NSButton* button in row.choiceButtons) {
        const NSPoint point = [button convertPoint:NSMakePoint(NSMidX(button.bounds), NSMidY(button.bounds))
                                            toView:nil];
        qDebug().noquote() << QStringLiteral("Panel %1 input %2=%3 at %4,%5%6")
                                  .arg(m_def.name, row.key, qtString(button.identifier).section(QLatin1Char('|'), 2))
                                  .arg(static_cast<int>(point.x))
                                  .arg(static_cast<int>(content.bounds.size.height - point.y))
                                  .arg(shown(row) ? QString() : QStringLiteral(" (hidden)"));
      }
    }
    logColumns();
    if (m_name != nil && !m_name.hiddenOrHasHiddenAncestor) {
      // The name field (mitcad#6699), as the shared panel logs it.
      const NSPoint at = [m_name convertPoint:NSMakePoint(NSMidX(m_name.bounds), NSMidY(m_name.bounds)) toView:nil];
      qDebug().noquote() << QStringLiteral("Panel %1 name at %2,%3")
                                .arg(m_def.name)
                                .arg(static_cast<int>(at.x))
                                .arg(static_cast<int>(m_root.window.contentView.bounds.size.height - at.y));
    }
    // The result rows' places, as the shared rows log them (mitcad#1354).
    NSView* content = m_root.window.contentView;
    const auto place = [content](NSView* view) {
      const NSPoint at = [view convertPoint:NSMakePoint(NSMidX(view.bounds), NSMidY(view.bounds)) toView:nil];
      return QStringLiteral("%1,%2")
          .arg(static_cast<int>(at.x))
          .arg(static_cast<int>(content.bounds.size.height - at.y));
    };
    if (!m_resultBox.hidden) {
      for (const ResultView& row : m_resultViews) {
        const QString name = QStringLiteral("Panel %1 result %2").arg(m_def.name, row.key);
        qDebug().noquote() << (row.value.hiddenOrHasHiddenAncestor ? name + QStringLiteral(" out of sight")
                                                                   : QStringLiteral("%1 at %2").arg(name, place(row.value)));
      }
      for (std::size_t g = 0; g < m_resultHeaders.size(); ++g) {
        qDebug().noquote() << QStringLiteral("Panel %1 result group %2 at %3%4")
                                  .arg(m_def.name)
                                  .arg(g + 1)
                                  .arg(place(m_resultHeaders[g]),
                                       g < m_resultFolded.size() && m_resultFolded[g] ? QStringLiteral(" (folded)")
                                                                                      : QString());
      }
    }
  }

  // The captions' column (mitcad#1354): as wide as its widest shown
  // caption; a check box with its text beside it (InputDef::textBeside)
  // has none there but a row across the form, which does not widen it.
  void logColumns() const {
    CGFloat column = -1;
    CGFloat widest = 0;
    QString widestKey;
    for (const Row& row : m_rows) {
      if (!row.list.isEmpty() || !shown(row)) {
        continue;
      }
      if (row.caption != nil) {
        // The controls' column starts after the captions' and the gap.
        column = std::max(column, NSMinX(row.box.frame) - m_grid.columnSpacing);
        if (NSWidth(row.caption.frame) > widest) {
          widest = NSWidth(row.caption.frame);
          widestKey = row.key;
        }
      } else if (row.check != nil && row.check.title.length > 0 && row.input->type == InputDef::Type::Check) {
        qDebug().noquote() << QStringLiteral("Panel %1 input %2: a check box with its text across the form, %3 wide")
                                  .arg(m_def.name, row.key)
                                  .arg(static_cast<int>(std::lround(NSWidth(row.check.frame))));
      }
    }
    if (!widestKey.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Panel %1 captions column: %2 wide, its widest caption %3 %4 wide")
                                .arg(m_def.name)
                                .arg(static_cast<int>(std::lround(column)))
                                .arg(widestKey)
                                .arg(static_cast<int>(std::lround(widest)));
    }
  }

  void action(NSControl* sender) {
    // Copy the callback before invoking it: accepting a command may cause
    // the controller to remove the form and destroy its session.
    const QStringList parts = qtString(sender.identifier).split(QLatin1Char('|'));
    if (parts.isEmpty()) {
      return;
    }
    const QString key = parts.value(1);
    const QString& kind = parts[0];
    if (kind == QStringLiteral("header")) {
      // A command of the title row (Change Parameters, mitcad#564).
      const int index = key.toInt();
      if (index >= 0 && index < static_cast<int>(m_headerActions.size())) {
        const QPointer<QAction> header = m_headerActions[static_cast<std::size_t>(index)].action;
        if (!header.isNull() && header->isEnabled()) {
          header->trigger();
        }
      }
      return;
    }
    if (kind == QStringLiteral("resultGroup")) {
      // A result group's header folds or unfolds it (mitcad#1354).
      const int index = key.toInt();
      if (index >= 0 && static_cast<std::size_t>(index) < m_resultFolded.size()) {
        const bool open = m_resultFolded[static_cast<std::size_t>(index)];
        foldResultGroup(index, !open);
        qDebug().noquote() << QStringLiteral("Panel %1 result group %2 %3")
                                  .arg(m_def.name)
                                  .arg(index + 1)
                                  .arg(open ? QStringLiteral("unfolded") : QStringLiteral("folded"));
        requestLayout();
      }
      return;
    }
    if (!key.isEmpty() && !inputEnabled(key)) { return; }
    const bool structural = kind == QStringLiteral("add") || kind == QStringLiteral("removeRow") ||
        kind == QStringLiteral("move") || kind == QStringLiteral("removeItem") ||
        kind == QStringLiteral("clear");
    if (structural) {
      if (![sender.window makeFirstResponder:nil]) { return; }
      const Row* row = findRow(key);
      const QString group = row && !row->list.isEmpty() ? row->list : key;
      m_pendingStructure.insert(key, group);
      refreshControlAvailability();
    }
    if (kind == QStringLiteral("accept")) {
      // A Shift + click on OK starts the next one (CommandDef::okAgain,
      // mitcad#2670); Return (the button's key) and a plain click end the
      // command as before.
      NSEvent* event = NSApp.currentEvent;
      const bool shiftClick = okAgain() && event != nil && event.type == NSEventTypeLeftMouseUp &&
                              (event.modifierFlags & NSEventModifierFlagShift) != 0;
      auto call = shiftClick ? actions().acceptedAgain : actions().accepted;
      if (call) { call(); }
    } else if (kind == QStringLiteral("cancel")) {
      auto call = actions().rejected;
      if (call) { call(); }
    } else if (kind == QStringLiteral("select")) {
      auto call = actions().selectionActivated;
      if (call) { call(key); }
    } else if (kind == QStringLiteral("clear")) {
      auto call = actions().selectionCleared;
      if (call) { call(key); }
    } else if (kind == QStringLiteral("targetPicks")) {
      // The list of an operation's target bodies opened or closed
      // (mitcad#3545); the other inputs' lists stay as they are.
      const bool shown = m_picksState.toggle(true);
      qDebug().noquote() << QStringLiteral("Panel %1 picks %2 list %3")
                                .arg(m_def.name, key, shown ? QStringLiteral("opened") : QStringLiteral("closed"));
      for (Row& row : m_rows) {
        if (row.targetList != nil) {
          refreshTargetList(row, row.list.isEmpty() ? m_state : m_state.row(row.list, row.index));
        }
      }
    } else if (kind == QStringLiteral("iconChoice")) {
      const QString value = parts.value(2);
      auto call = actions().choiceChanged;
      if (call) { call(key, value); }
    } else if (kind == QStringLiteral("picker")) {
      openPicker(key);
    } else if (kind == QStringLiteral("choice")) {
      NSPopUpButton* popup = static_cast<NSPopUpButton*>(sender);
      const QString value = qtString(static_cast<NSString*>(popup.selectedItem.representedObject));
      auto call = actions().choiceChanged;
      if (call) { call(key, value); }
    } else if (kind == QStringLiteral("check")) {
      const bool checked = static_cast<NSButton*>(sender).state == NSControlStateValueOn;
      auto call = actions().checkChanged;
      if (call) { call(key, checked); }
    } else if (kind == QStringLiteral("button")) {
      // The button beside a choice (InputDef::onButton).
      auto call = actions().buttonClicked;
      if (call) { call(key); }
    } else if (kind == QStringLiteral("add")) {
      auto call = actions().rowAdded;
      if (call) { call(key); }
    } else if (kind == QStringLiteral("removeRow")) {
      auto call = actions().rowRemoved;
      if (call) { call(key, parts.value(2).toInt()); }
    } else if (kind == QStringLiteral("removeItem")) {
      auto call = actions().itemRemoved;
      if (call) { call(key, parts.value(2).toInt()); }
    } else if (kind == QStringLiteral("move")) {
      auto call = actions().itemMoved;
      if (call) { call(key, parts.value(2).toInt(), parts.value(3).toInt()); }
    } else if (kind == QStringLiteral("note")) {
      auto call = actions().noteAction;
      if (call) { call(key, parts.value(2).toInt()); }
    } else if (kind == QStringLiteral("mark")) {
      // A value field's mark (InputDef::onMark, mitcad#980: Reset to size).
      auto call = actions().markClicked;
      if (call) { call(key); }
    } else if (kind == QStringLiteral("tile")) {
      // The choice tile's button (InputDef::onButton): BUILD's part picker.
      auto call = actions().buttonClicked;
      if (call) { call(key); }
    }
  }

  // The pointer came over the message or left it (mitcad#1333): while it
  // stays over a message, the session paints the places its notices name,
  // as the shared panel's CommandMessage::hovered does; an empty message
  // is never hovered.
  void messageHovered(bool on) {
    on = on && !m_message.hidden && !m_messageText.isEmpty();
    if (on == m_messageHovered) { return; }
    m_messageHovered = on;
    auto call = actions().messageHovered;
    if (call) { call(on); }
  }

  // The pointer came over a selection field's button or left it
  // (mitcad#4636): the session draws the field's picks in its colour while
  // it stays, logged as the shared panel logs it.
  void fieldHovered(const QString& key, bool on) {
    if (on ? key == m_hoveredField : key != m_hoveredField) { return; }
    if (on && !m_hoveredField.isEmpty()) { fieldHovered(m_hoveredField, false); }
    m_hoveredField = on ? key : QString();
    if (on) {
      const Row* row = findRow(key);
      const QString text = row != nullptr && row->select != nil ? qtString(row->select.title) : QString();
      qDebug().noquote() << QStringLiteral("Panel %1 pick %2 hovered: field %3").arg(m_def.name, key, text);
    } else {
      qDebug().noquote() << QStringLiteral("Panel %1 pick %2 left").arg(m_def.name, key);
    }
    auto call = actions().fieldHovered;
    if (call) { call(key, on); }
  }

  // A result row's Copy (mitcad#1354): its value, number and unit, on the
  // clipboard, as the shared panel's row menu does.
  void copyResult(const QString& key, const QString& value) {
    NSPasteboard* board = NSPasteboard.generalPasteboard;
    [board clearContents];
    [board setString:nativeString(value) forType:NSPasteboardTypeString];
    qDebug().noquote() << QStringLiteral("Panel %1 result copied %2: %3").arg(m_def.name, key, value);
  }

  void textChanged(NSTextField* field) {
    if (field == m_name) {
      auto call = actions().nameTyped; // mitcad#6699
      if (call) { call(qtString(field.stringValue)); }
      return;
    }
    if (!inputEnabled(qtString(field.identifier))) { return; }
    // AppKit tells of a field's editing as it is typed in: the first edit
    // is when it took the keyboard (mitcad#250).
    if (m_editingKey != qtString(field.identifier)) { editing(qtString(field.identifier), true); }
    auto call = actions().textEdited;
    if (call) { call(qtString(field.identifier), qtString(field.stringValue)); }
  }

  void valueCommitted(NSTextField* field) {
    if (field == m_name) { return; } // what was typed is the session's already
    if (!inputEnabled(qtString(field.identifier))) { return; }
    auto call = actions().valueCommitted;
    if (call) { call(qtString(field.identifier)); }
    if (m_editingKey == qtString(field.identifier)) { editing(m_editingKey, false); }
  }

  // A value field took the keyboard or lost it (mitcad#250).
  void editing(QString key, bool focused) {
    if (m_editingKey != key || !focused) {
      m_wheel = 0; // a touchpad's turns add up in one field only
    }
    m_editingKey = focused ? key : QString();
    auto call = actions().valueFocused;
    if (call) { call(key, focused); }
  }

  // Whether a Shift + click on OK starts the next one (CommandDef::okAgain,
  // mitcad#2670): a new feature's, or an edit's that offers a copy
  // (CommandDef::editCopy, mitcad#7314).
  bool okAgain() const { return m_session && m_session->takesOkAgain(); }

  bool textCommand(NSTextField* field, SEL command) {
    if (stepKey(field, command)) {
      return true;
    }
    if (command == @selector(insertNewline:)) {
      valueCommitted(field);
      auto call = actions().accepted;
      if (call) { call(); }
      return true;
    }
    if (command == @selector(cancelOperation:)) {
      if (m_session && m_session->escape()) { return true; }
      auto call = actions().rejected;
      if (call) { call(); }
      return true;
    }
    return false;
  }

  // AppKit's completion in a value field (F5 or Option-Esc): the
  // parameters the field can take; nil for a field without expressions.
  NSArray<NSString*>* completions(NSTextField* field, NSTextView* text, NSRange range) {
    for (const Row& row : m_rows) {
      if (row.edit == field && row.expression) {
        return row.expression->completions(qtString(text.string), static_cast<int>(NSMaxRange(range)));
      }
    }
    return nil;
  }

  // Up and Down in a value field step its plain value (mitcad#1350), by
  // the shared panel's rules (ParameterField::keyStep, ValueStep.hpp): 1 in
  // the unit it shows, Shift 10, Option 0.1, down to the input's minimum;
  // an expression is left as it is. AppKit gives the arrow keys to the
  // field as move commands, Option's as two of them (moveBackward: and
  // moveToBeginningOfParagraph:): one key event is one step. Other
  // modifiers keep AppKit's own moves (Cmd+Up to the start).
  bool stepKey(NSTextField* field, SEL command) {
    NSEvent* event = NSApp.currentEvent;
    const Row* row = valueRow(field);
    if (row == nullptr || event.type != NSEventTypeKeyDown || ![NSStringFromSelector(command) hasPrefix:@"move"]) {
      return false;
    }
    if (event == m_steppedKey) {
      return true;
    }
    const QKeySequence pressed = mac::keySequence(event);
    if (pressed.isEmpty()) {
      return false;
    }
    QString how;
    const double by = ParameterField::keyStep(pressed[0].key(), pressed[0].keyboardModifiers(), &how);
    if (by == 0.0) {
      return false;
    }
    m_steppedKey = event;
    stepValue(*row, by, how);
    return true;
  }

  // The wheel over a value field while it has the keyboard steps its value
  // (mitcad#1350), a notch a step, a touchpad's turns adding up, with the
  // keys' modifiers (ParameterField::wheelStep); over any other field it is
  // the panel's, which scrolls, and no value changes.
  bool wheel(NSTextField* field, NSEvent* event) {
    const Row* row = valueRow(field);
    NSText* editor = field.currentEditor;
    if (row == nullptr || editor == nil || field.window.firstResponder != editor) {
      return false;
    }
    const std::optional<double> by =
        ParameterField::wheelStep(mac::qtWheelAngle(event), mac::qtKeyModifiers(event.modifierFlags), m_wheel);
    if (!by) {
      return false;
    }
    if (*by != 0.0) {
      stepValue(*row, *by, QStringLiteral("wheel"));
    }
    return true;
  }

private:
  // The name field in the title row after the title, which then keeps its
  // own width, or in a line of its own under the row.
  void putName(bool beside) {
    m_nameBeside = beside;
    if (m_name.superview != nil) {
      [static_cast<NSStackView*>(m_name.superview) removeArrangedSubview:m_name];
      [m_name removeFromSuperview]; // its constraints to the old row go with it
    }
    if (beside) {
      const NSUInteger after = [m_header.arrangedSubviews indexOfObject:m_title];
      [m_header insertArrangedSubview:m_name atIndex:after == NSNotFound ? m_header.arrangedSubviews.count : after + 1];
    } else {
      [m_root insertArrangedSubview:m_name atIndex:1];
      [m_name.leadingAnchor constraintEqualToAnchor:m_root.leadingAnchor constant:m_root.edgeInsets.left].active = YES;
      [m_name.trailingAnchor constraintEqualToAnchor:m_root.trailingAnchor constant:-m_root.edgeInsets.right].active = YES;
    }
    [m_title setContentHuggingPriority:beside ? NSLayoutPriorityDefaultHigh : 1
                        forOrientation:NSLayoutConstraintOrientationHorizontal];
    [m_title setContentCompressionResistancePriority:beside ? NSLayoutPriorityDefaultHigh : NSLayoutPriorityDefaultLow
                                      forOrientation:NSLayoutConstraintOrientationHorizontal];
  }

  void requestLayout() {
    [m_root layoutSubtreeIfNeeded];
    // The enclosing card measures the form and applies its height cap.
    // Messages and results can change that height after an input refresh.
    m_root.window.contentView.needsLayout = YES;
    m_logTimer.start();
  }

  struct Row {
    const InputDef* input = nullptr;
    QString key;
    QString list;
    int index = -1;
    // The input's controls in the second column (row_<key>), or across
    // both; the grid rows of its heading, controls and note.
    NSView* __strong box = nil;
    NSTextField* __strong caption = nil;
    NSTextField* __strong heading = nil;
    NSGridRow* __strong headingRow = nil;
    NSGridRow* __strong mainRow = nil;
    NSGridRow* __strong noteRow = nil;
    NSTextField* __strong note = nil;
    NSTextField* __strong edit = nil;
    NSPopUpButton* __strong popup = nil;
    NSButton* __strong picker = nil;
    QString pickerShown;
    NSButton* __strong button = nil; // beside a choice (InputDef::onButton)
    NSMutableArray<NSButton*>* __strong choiceButtons = nil;
    bool choiceList = false; // the popup stands in for icon buttons by the preference (mitcad#7660)
    NSButton* __strong check = nil;
    NSButton* __strong select = nil;
    QColor swatch;
    int selectCount = 0; // its picks, for its title in setActiveSelection
    NSButton* __strong clear = nil;
    NSStackView* __strong order = nil;
    QStringList orderDescriptions;
    // An operation's target bodies (InputDef::targetScope, mitcad#3545): the
    // ▸ beside the chip and the list it opens under the row, with the rows
    // it shows (the automatic scope, or the picks by name).
    NSButton* __strong picksToggle = nil;
    NSStackView* __strong targetList = nil;
    QStringList targetRows;
    std::shared_ptr<CutTargetsPanel> targets;
    // A note row (InputDef::Type::Note, mitcad#655): what it shows, made
    // again when its text or buttons change.
    NSStackView* __strong noteContent = nil;
    InputNote shownNote;
    bool noteBuilt = false;
    std::shared_ptr<NativeWidgetView> targetsView;
    // A value field's fx tools (mitcad#815).
    std::shared_ptr<NativeExpressionField> expression;
    // A value field's mark (InputDef::markFor, mitcad#980) beside it, and
    // the mark it shows.
    NSButton* __strong mark = nil;
    FieldMark shownMark;
    // A choice shown as a tile (InputDef::choiceTile with onButton,
    // mitcad#819): the chosen option's picture, name and detail.
    NSButton* __strong tile = nil;
    QString tileText;
    qint64 tilePicture = 0;
  };

  struct HeaderAction {
    QPointer<QAction> action;
    NSButton* __strong button = nil;
  };

  NSButton* button(const QString& text, const QString& action) {
    NSButton* control = [NSButton buttonWithTitle:nativeString(text)
                                           target:m_target
                                           action:@selector(performAction:)];
    control.identifier = nativeString(action);
    control.accessibilityIdentifier = nativeString(QStringLiteral("native.action.") + action);
    control.bezelStyle = NSBezelStyleRounded;
    return control;
  }

  // A selection field's button, as `button` makes one, that tells the
  // pointer's coming and going (MitcadCommandSelectButton, mitcad#4636).
  NSButton* selectButton(const QString& key) {
    const QString action = QStringLiteral("select|") + key;
    MitcadCommandSelectButton* control = [[MitcadCommandSelectButton alloc] initWithFrame:NSZeroRect];
    control.title = @"";
    control.target = m_target;
    control.action = @selector(performAction:);
    control.identifier = nativeString(action);
    control.accessibilityIdentifier = nativeString(QStringLiteral("native.action.") + action);
    control.bezelStyle = NSBezelStyleRounded;
    control->formTarget = m_target;
    control->fieldKey = nativeString(key);
    return control;
  }

  // A compact borderless control with an image only (the shared panel's
  // small tool buttons: clear, remove, edit), its text the tooltip.
  NSButton* iconButton(NSImage* image, const QString& tooltip, const QString& action) {
    NSButton* control = button(QString(), action);
    control.bordered = NO;
    control.image = image;
    control.imagePosition = NSImageOnly;
    control.imageScaling = NSImageScaleProportionallyDown;
    control.toolTip = nativeString(tooltip);
    control.accessibilityLabel = nativeString(tooltip);
    control.translatesAutoresizingMaskIntoConstraints = NO;
    const CGFloat side = std::max(22, panelPoints(18) + 4);
    [control.widthAnchor constraintEqualToConstant:side].active = YES;
    [control.heightAnchor constraintEqualToConstant:side].active = YES;
    return control;
  }

  // A link in a note (linkActionIcon(), mitcad#655): underlined in the link
  // colour, elided rather than wider than the card.
  NSButton* linkButton(const QString& text, const QString& action) {
    NSButton* control = button(text, action);
    control.bordered = NO;
    control.attributedTitle = [[NSAttributedString alloc]
        initWithString:nativeString(text)
            attributes:@{NSForegroundColorAttributeName : NSColor.linkColor,
                         NSUnderlineStyleAttributeName : @(NSUnderlineStyleSingle),
                         NSFontAttributeName : [NSFont systemFontOfSize:[NSFont systemFontSize]]}];
    control.lineBreakMode = NSLineBreakByTruncatingTail;
    control.toolTip = nativeString(text);
    control.accessibilityLabel = nativeString(text);
    [control setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                      forOrientation:NSLayoutConstraintOrientationHorizontal];
    return control;
  }

  void refreshControlAvailability() {
    for (const Row& row : m_rows) {
      // A list owner's view contains all its row fields and actions.
      // Visiting children separately could undo their owner's lock.
      if (row.list.isEmpty() && !row.targets) {
        // Rows a state disables (mitcad#655: 3D Print's Printer with STL).
        const bool enabled = !row.input->enabled || row.input->enabled(m_state);
        setControlAvailability(row.box, inputEnabled(row.key) && enabled);
      }
    }
  }

  void setControlAvailability(NSView* view, bool groupEnabled) {
    if (view == nil) {
      return;
    }
    if ([view isKindOfClass:[NSControl class]]) {
      NSControl* control = static_cast<NSControl*>(view);
      const QStringList parts = qtString(control.identifier).split(QLatin1Char('|'));
      const QString kind = parts.value(0);
      const QString key = parts.value(1);
      bool enabled = groupEnabled;
      if (kind == QStringLiteral("clear")) {
        enabled = enabled && !m_state.items(key).isEmpty();
      } else if (kind == QStringLiteral("removeRow")) {
        const int index = m_def.inputIndex(key);
        enabled = enabled && index >= 0 && m_state.rows(key) > m_def.inputs[index].minRows;
      } else if (kind == QStringLiteral("move") || kind == QStringLiteral("removeItem")) {
        const int count = m_state.items(key).size();
        const int from = parts.value(2).toInt();
        enabled = enabled && from >= 0 && from < count;
        if (kind == QStringLiteral("move")) {
          const int to = parts.value(3).toInt();
          enabled = enabled && to >= 0 && to < count;
        }
      } else if (kind == QStringLiteral("button") || kind == QStringLiteral("tile")) {
        // Edit on Slicer default has nothing to edit (mitcad#655).
        const Row* owner = findRow(key);
        enabled = enabled && owner != nullptr &&
                  (!owner->input->buttonEnabled || owner->input->buttonEnabled(m_state));
      }
      control.enabled = enabled;
    }
    for (NSView* child in view.subviews) {
      setControlAvailability(child, groupEnabled);
    }
  }

  void rebuildFields() {
    // A row-count change may remove an active field editor. End editing
    // before removing its view, then restore the same key when it survives.
    QString focused;
    for (const Row& row : m_rows) {
      if (row.edit != nil && row.edit.currentEditor != nil) {
        focused = row.key;
        row.edit.delegate = nil;
      }
    }
    if (!focused.isEmpty()) {
      [m_root.window makeFirstResponder:nil];
    }
    // The hovered field's button goes without telling that the pointer
    // left it (mitcad#4636).
    if (!m_hoveredField.isEmpty()) {
      fieldHovered(m_hoveredField, false);
    }
    m_rows.clear();
    m_counts.clear();
    if (m_grid != nil) {
      [m_fields removeArrangedSubview:m_grid];
      [m_grid removeFromSuperview];
    }
    m_grid = formGrid();
    m_grid.accessibilityIdentifier = @"commandInputs";
    for (const InputDef& input : m_def.inputs) {
      if (input.type == InputDef::Type::List) {
        createList(input);
      } else {
        createField(input, input.id, QString(), -1, m_grid);
      }
    }
    addFullWidth(m_fields, m_grid);
    if (!focused.isEmpty()) {
      focusValue(focused);
    }
  }

  // A list's rows (fillet sets, hole positions) take the whole width under
  // its name; each row's inputs are a form of their own.
  void createList(const InputDef& input) {
    Row owner;
    owner.input = &input;
    owner.key = input.id;
    owner.heading = label(input.label);
    owner.heading.font = [NSFont systemFontOfSize:[NSFont systemFontSize] weight:NSFontWeightSemibold];
    owner.heading.toolTip = nativeString(input.tooltip);
    owner.headingRow = spanningRow(m_grid, owner.heading, 8, 2);
    NSStackView* groups = column();
    groups.spacing = 6;
    groups.accessibilityIdentifier = nativeString(QStringLiteral("row_") + input.id);
    owner.box = groups;
    owner.mainRow = spanningRow(m_grid, groups, 0, 3);
    m_rows.push_back(owner);
    const int count = m_state.rows(input.id);
    m_counts.insert(input.id, count);
    for (int index = 0; index < count; ++index) {
      NSStackView* group = column();
      group.spacing = 2;
      group.edgeInsets = NSEdgeInsetsMake(0, 8, 4, 0);
      NSStackView* header = line();
      header.distribution = NSStackViewDistributionFill;
      NSTextField* name = label(input.rowLabel.arg(index + 1), true);
      [name setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
      [header addArrangedSubview:name];
      NSButton* remove = iconButton(symbolImage(@"xmark", QObject::tr("Remove")),
                                    QObject::tr("Remove %1").arg(input.rowLabel.arg(index + 1)),
                                    QStringLiteral("removeRow|%1|%2").arg(input.id).arg(index));
      remove.enabled = count > input.minRows;
      [header addArrangedSubview:remove];
      addFullWidth(group, header);
      NSGridView* grid = formGrid();
      for (const InputDef& child : input.children) {
        createField(child, CommandState::rowKey(input.id, index, child.id), input.id, index, grid);
      }
      addFullWidth(group, grid);
      addFullWidth(groups, group);
    }
    if (!input.addLabel.isEmpty()) {
      NSButton* add = button(input.addLabel, QStringLiteral("add|") + input.id);
      add.accessibilityIdentifier = nativeString(QStringLiteral("add_") + input.id);
      add.image = symbolImage(@"plus", input.addLabel);
      add.imagePosition = NSImageLeading;
      [groups addArrangedSubview:add];
    }
  }

  // What the value field `key` is for its expression tools, as the shared
  // panel attaches them (CommandPanel::createRow).
  ParameterFieldOptions expressionOptions(const QString& key) const {
    ParameterFieldOptions options;
    const Row* row = findRow(key);
    if (row == nullptr) {
      return options;
    }
    const InputDef& input = *row->input;
    options.kind = input.valueKind == ValueKind::Angle      ? ParameterKind::Angle
                   : input.valueKind == ValueKind::Unitless ? ParameterKind::Unitless
                   : input.valueKind == ValueKind::Ratio    ? ParameterKind::Ratio
                                                            : ParameterKind::Length;
    const CommandState scope = row->list.isEmpty() ? m_state : m_state.row(row->list, row->index);
    options.own = scope.parameterName(input.id);
    options.label = QStringLiteral("%1 %2").arg(m_def.name, input.label);
    options.naming = true;
    // Up, Down and the wheel step a plain value (mitcad#1254, mitcad#1350),
    // down to the input's minimum, as CommandPanel::createRow sets them.
    options.steps = input.type == InputDef::Type::Value;
    options.stepLimit.minimum = input.stepMinimum;
    options.stepLimit.above = input.stepAboveIn(scope); // (mitcad#3850)
    return options;
  }

  void createField(const InputDef& input, const QString& key, const QString& list, int index, NSGridView* grid) {
    Row row;
    row.input = &input;
    row.key = key;
    row.list = list;
    row.index = index;
    if (!input.heading.isEmpty()) {
      // The heading of a group of inputs, a row of its own above, hidden
      // with the input.
      row.heading = label(input.heading);
      row.heading.font = [NSFont boldSystemFontOfSize:[NSFont systemFontSize]];
      row.headingRow = spanningRow(grid, row.heading, 8, 2);
    }
    // Across both columns, as the shared form's spanning rows: a cut scope
    // under its name, a note without a label of its own.
    bool spanning = false;
    NSView* field = nil;
    switch (input.type) {
    case InputDef::Type::Value:
    case InputDef::Type::Text: {
      if (input.type == InputDef::Type::Value) {
        // Its wheel steps the value while it has the keyboard (mitcad#1350).
        MitcadCommandValueField* value = [[MitcadCommandValueField alloc] initWithFrame:NSZeroRect];
        value->target = m_target;
        row.edit = value;
      } else {
        row.edit = [[NSTextField alloc] initWithFrame:NSZeroRect];
      }
      row.edit.editable = YES;
      row.edit.selectable = YES;
      row.edit.bezeled = YES;
      row.edit.bezelStyle = NSTextFieldRoundedBezel;
      row.edit.font = [NSFont systemFontOfSize:[NSFont systemFontSize]];
      row.edit.identifier = nativeString(key);
      row.edit.accessibilityIdentifier = nativeString(QStringLiteral("input_") + key);
      row.edit.accessibilityLabel = nativeString(input.label);
      row.edit.delegate = m_target;
      // A value field's says how Up and Down step it (mitcad#1350).
      row.edit.toolTip = nativeString(input.type != InputDef::Type::Value ? input.tooltip
                                      : ParameterField::stepTooltip(input.tooltip.isEmpty()
                                            ? QObject::tr("A value or an expression, such as 20, 2 in or d1 * 2")
                                            : input.tooltip));
      if (input.type == InputDef::Type::Value && input.autoText) {
        // Empty: the model works it out (mitcad#656).
        row.edit.placeholderString = nativeString(QObject::tr("Auto"));
      }
      [row.edit setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                         forOrientation:NSLayoutConstraintOrientationHorizontal];
      [row.edit setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
      NSStackView* controls = line();
      controls.spacing = 2;
      controls.distribution = NSStackViewDistributionFill;
      [controls addArrangedSubview:row.edit];
      if (input.type == InputDef::Type::Value && input.markFor) {
        // A mark beside the field (mitcad#980: a Hole field that no longer
        // follows the screw size), as the shared panel's in it: hidden until
        // refreshMark shows one; a click does its action.
        row.mark = iconButton(nil, QString(), QStringLiteral("mark|") + key);
        row.mark.accessibilityIdentifier = nativeString(QStringLiteral("mark_") + key);
        row.mark.hidden = YES;
        [controls addArrangedSubview:row.mark];
      }
      if (input.type == InputDef::Type::Value && !m_expressionHost.isNull()) {
        // The shared expression tools beside the field (mitcad#815).
        row.expression = std::make_shared<NativeExpressionField>(m_expressionHost.data(), row.edit,
                                                                 [this, key] { return expressionOptions(key); });
        NSButton* fx = row.expression->button();
        fx.identifier = nativeString(QStringLiteral("fx|") + key);
        fx.accessibilityIdentifier = nativeString(QStringLiteral("fx_") + key);
        [controls addArrangedSubview:fx];
      }
      field = controls;
      break;
    }
    case InputDef::Type::Choice: {
      NSStackView* controls = line();
      controls.spacing = 4;
      controls.distribution = NSStackViewDistributionFill;
      if (input.choiceTile && input.onButton) {
        // A tile, as the shared panel shows it: a click on it (or Space)
        // does what its button does, here BUILD's part picker (mitcad#819).
        row.tile = button(QString(), QStringLiteral("tile|") + key);
        row.tile.bezelStyle = NSBezelStyleSmallSquare;
        row.tile.alignment = NSTextAlignmentLeft;
        row.tile.imagePosition = NSImageLeading;
        row.tile.imageScaling = NSImageScaleProportionallyDown;
        row.tile.imageHugsTitle = YES;
        row.tile.cell.wraps = YES;
        row.tile.cell.lineBreakMode = NSLineBreakByWordWrapping;
        row.tile.toolTip = nativeString(input.buttonTooltip.isEmpty() ? input.tooltip : input.buttonTooltip);
        row.tile.accessibilityIdentifier = nativeString(QStringLiteral("input_") + key);
        row.tile.accessibilityLabel = nativeString(input.label);
        [row.tile.heightAnchor constraintGreaterThanOrEqualToConstant:56].active = YES;
        // Its name wraps within the field column rather than widening the card.
        [row.tile setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                           forOrientation:NSLayoutConstraintOrientationHorizontal];
        [row.tile setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
        // In a line of its own: the row's identifier is the line's, the
        // tile keeps the input's (input_<key>).
        [controls addArrangedSubview:row.tile];
        field = controls;
        break;
      }
      // The drop-down instead where the preference asks for it (mitcad#5705,
      // every icon choice since mitcad#7660).
      row.choiceList = input.iconChoice() && choiceDropDownsPreferred();
      if (!input.choiceIcons.isEmpty() && !input.choicesFor && !row.choiceList) {
        row.choiceButtons = [NSMutableArray array];
        // With a size chosen for the panel's icons, as many to a line as the
        // narrowest card holds, the rest on lines under it (mitcad#7665).
        const int perLine = panelIconSizeChosen()
                                ? std::max(1, (kNarrowControls + 4) / (static_cast<int>(artworkButtonWidth()) + 4))
                                : static_cast<int>(input.choices.size());
        NSStackView* lines = perLine < input.choices.size() ? column() : nil;
        lines.spacing = 4;
        int onLine = 0;
        for (const auto& option : input.choices) {
          if (lines != nil && onLine == perLine) {
            [controls addArrangedSubview:spring()];
            addFullWidth(lines, controls);
            controls = line();
            controls.spacing = 4;
            controls.distribution = NSStackViewDistributionFill;
            onLine = 0;
          }
          ++onLine;
          NSButton* choice = button(QString(), QStringLiteral("iconChoice|%1|%2").arg(key, option.first));
          [choice setButtonType:NSButtonTypePushOnPushOff];
          choice.bezelStyle = NSBezelStyleSmallSquare;
          choice.image = choiceImage(input.choiceIcons.value(option.first), option.second);
          choice.imagePosition = choice.image == nil ? NSNoImage : NSImageOnly;
          if (choice.image == nil) { choice.title = nativeString(option.second); }
          choice.accessibilityIdentifier = nativeString(QStringLiteral("input_%1_%2").arg(key, option.first));
          choice.accessibilityLabel = nativeString(option.second);
          choice.toolTip = nativeString(input.tooltip.isEmpty() ? option.second
                                      : QStringLiteral("%1: %2").arg(option.second, input.tooltip));
          [choice.widthAnchor constraintGreaterThanOrEqualToConstant:artworkButtonWidth()].active = YES;
          [choice.heightAnchor constraintGreaterThanOrEqualToConstant:artworkButtonHeight()].active = YES;
          [choice setContentHuggingPriority:NSLayoutPriorityDefaultHigh
                             forOrientation:NSLayoutConstraintOrientationHorizontal];
          [controls addArrangedSubview:choice];
          [row.choiceButtons addObject:choice];
        }
        [controls addArrangedSubview:spring()];
        if (lines != nil) { addFullWidth(lines, controls); }
        field = lines != nil ? lines : controls;
        break;
      }
      if (input.choicePicker) {
        row.picker = button(QString(), QStringLiteral("picker|") + key);
        row.picker.image = symbolImage(@"chevron.down", input.label);
        row.picker.imagePosition = NSImageTrailing;
        row.picker.alignment = NSTextAlignmentLeft;
        row.picker.lineBreakMode = NSLineBreakByTruncatingMiddle;
        row.picker.accessibilityIdentifier = nativeString(QStringLiteral("input_") + key);
        row.picker.accessibilityLabel = nativeString(input.label);
        [row.picker setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                            forOrientation:NSLayoutConstraintOrientationHorizontal];
        [row.picker setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
        [controls addArrangedSubview:row.picker];
      } else {
        row.popup = [[NSPopUpButton alloc] initWithFrame:NSZeroRect pullsDown:NO];
        row.popup.identifier = nativeString(QStringLiteral("choice|") + key);
        row.popup.accessibilityIdentifier = nativeString(QStringLiteral("input_") + key);
        row.popup.accessibilityLabel = nativeString(input.label);
        row.popup.toolTip = nativeString(input.tooltip);
        row.popup.target = m_target;
        row.popup.action = @selector(performAction:);
        // A long option is elided, never wider than the card (mitcad#655).
        [row.popup setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                            forOrientation:NSLayoutConstraintOrientationHorizontal];
        [row.popup setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
        [controls addArrangedSubview:row.popup];
        if (row.choiceList) {
          // Its room kept while it is hidden (refreshChoiceList).
          controls.detachesHiddenViews = NO;
        }
      }
      if (input.onButton) {
        // The button beside the drop-down (InputDef::onButton; mitcad#655:
        // its small icon when it has one, its text the accessible name).
        // Send to Slicer's Printer and Process have none (mitcad#1134).
        NSImage* image = input.buttonIcon.isEmpty() ? nil : iconImage(themeIcon(input.buttonIcon), panelPoints(16), input.buttonText);
        const QString kind = QStringLiteral("button|") + key;
        row.button = image != nil ? iconButton(image, input.buttonText, kind) : button(input.buttonText, kind);
        row.button.accessibilityIdentifier = nativeString(QStringLiteral("button_") + key);
        row.button.accessibilityLabel = nativeString(input.buttonText);
        if (!input.buttonTooltip.isEmpty()) {
          row.button.toolTip = nativeString(input.buttonTooltip);
        }
        [row.button setContentHuggingPriority:NSLayoutPriorityDefaultHigh
                               forOrientation:NSLayoutConstraintOrientationHorizontal];
        [controls addArrangedSubview:row.button];
      }
      field = controls;
      break;
    }
    case InputDef::Type::Check:
    case InputDef::Type::Flip: {
      if (input.fxToggle && input.besidePrevious && placeBesidePrevious(row, list, index)) {
        // On the previous input's line, as the shared panel's fx button
        // (the Material and Appearance tools' picker, mitcad#1066).
        m_rows.push_back(std::move(row));
        return;
      }
      NSStackView* controls = line();
      controls.distribution = NSStackViewDistributionFill;
      row.check = button(QString(), QStringLiteral("check|") + key);
      if (input.disclosure) {
        // Never initialise this cell as a switch: AppKit keeps the switch's
        // checkbox artwork when only its type and bezel style change later.
        [row.check setButtonType:NSButtonTypePushOnPushOff];
        row.check.bezelStyle = NSBezelStyleDisclosure;
        row.check.image = nil;
        row.check.alternateImage = nil;
        row.check.title = @"";
        row.check.toolTip = nativeString(input.tooltip);
        [controls addArrangedSubview:row.check];
        [controls addArrangedSubview:label(input.label)];
      } else if (input.type == InputDef::Type::Flip) {
        // A compact toggle with the shared flip artwork, as the shared
        // panel's, not a text button (mitcad#815).
        [row.check setButtonType:NSButtonTypePushOnPushOff];
        row.check.bezelStyle = NSBezelStyleSmallSquare;
        NSImage* image = iconImage(themeIcon(QStringLiteral("flip")), panelPoints(20), input.label);
        row.check.image = image != nil ? image : symbolImage(@"arrow.up.arrow.down", input.label);
        row.check.imagePosition = NSImageOnly;
        row.check.toolTip = nativeString(input.tooltip.isEmpty() ? QObject::tr("Flip the direction") : input.tooltip);
        [row.check.widthAnchor constraintGreaterThanOrEqualToConstant:artworkButtonWidth()].active = YES;
        [row.check.heightAnchor constraintGreaterThanOrEqualToConstant:artworkButtonHeight()].active = YES;
        [controls addArrangedSubview:row.check];
      } else if (input.type == InputDef::Type::Check && input.textBeside && list.isEmpty() && !input.fxToggle) {
        // The box carries its label, a row across the panel, none in the
        // captions' column (InputDef::textBeside, mitcad#1162, mitcad#1354):
        // a long label does not widen that column and narrow every field;
        // a click on the text toggles it too. It wraps rather than widening
        // the card. A list's row keeps its caption, as the shared panel's.
        row.check.identifier = nativeString(QStringLiteral("check|%1|text").arg(key));
        [row.check setButtonType:NSButtonTypeSwitch];
        row.check.title = nativeString(input.label);
        row.check.cell.wraps = YES;
        row.check.cell.lineBreakMode = NSLineBreakByWordWrapping;
        row.check.toolTip = nativeString(input.tooltip);
        [row.check setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                            forOrientation:NSLayoutConstraintOrientationHorizontal];
        [controls addArrangedSubview:row.check];
        spanning = true;
      } else {
        // The caption names it; the box alone takes the click, as the
        // shared panel's check box.
        [row.check setButtonType:NSButtonTypeSwitch];
        row.check.title = @"";
        row.check.toolTip = nativeString(input.tooltip);
        [controls addArrangedSubview:row.check];
      }
      row.check.accessibilityIdentifier = nativeString(QStringLiteral("input_") + key);
      row.check.accessibilityLabel = nativeString(input.label);
      [row.check setContentHuggingPriority:NSLayoutPriorityDefaultHigh
                            forOrientation:NSLayoutConstraintOrientationHorizontal];
      [controls addArrangedSubview:spring()];
      field = controls;
      break;
    }
    case InputDef::Type::Selection: {
      NSStackView* selection = line();
      selection.spacing = 2;
      selection.distribution = NSStackViewDistributionFill;
      row.select = selectButton(key);
      [row.select setButtonType:NSButtonTypePushOnPushOff];
      row.swatch = colorOf(key);
      row.select.image = swatchImage(row.swatch);
      row.select.imagePosition = NSImageLeading;
      row.select.toolTip = nativeString(input.tooltip.isEmpty() ? QObject::tr("Click to pick %1").arg(input.label)
                                                               : input.tooltip);
      row.select.accessibilityIdentifier = nativeString(QStringLiteral("input_") + key);
      row.select.accessibilityLabel = nativeString(input.label);
      [row.select setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                           forOrientation:NSLayoutConstraintOrientationHorizontal];
      [row.select setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
      [selection addArrangedSubview:row.select];
      // A compact clear control, as the shared panel's ✕ (mitcad#815).
      row.clear = iconButton(symbolImage(@"xmark", QObject::tr("Clear")), QObject::tr("Clear the selection"),
                             QStringLiteral("clear|") + key);
      row.clear.accessibilityLabel = nativeString(QObject::tr("Clear %1").arg(input.label));
      if (input.targetScope && !input.ordered) {
        // An operation's target bodies (mitcad#3545), as the shared form's:
        // a ▸ between the chip and its clear control opens this row's own
        // list under it, the automatic scope or the picks by name, each
        // pick with its remove control.
        row.picksToggle = button(m_picksState.shown(true) ? QStringLiteral("▾") : QStringLiteral("▸"),
                                 QStringLiteral("targetPicks|") + key);
        row.picksToggle.bordered = NO;
        row.picksToggle.toolTip = nativeString(QObject::tr("List the target bodies"));
        row.picksToggle.accessibilityLabel = nativeString(QObject::tr("List the target bodies"));
        [selection addArrangedSubview:row.picksToggle];
      }
      [selection addArrangedSubview:row.clear];
      field = selection;
      if (row.picksToggle != nil) {
        NSStackView* scoped = column();
        scoped.spacing = 4;
        addFullWidth(scoped, selection);
        row.targetList = column();
        row.targetList.spacing = 2;
        row.targetList.hidden = !m_picksState.shown(true);
        addFullWidth(scoped, row.targetList);
        field = scoped;
      }
      if (input.ordered) {
        NSStackView* ordered = column();
        ordered.spacing = 4;
        addFullWidth(ordered, selection);
        row.order = column();
        row.order.spacing = 4;
        addFullWidth(ordered, row.order);
        field = ordered;
      }
      break;
    }
    case InputDef::Type::CutTargets: {
      row.targets = std::make_shared<CutTargetsPanel>();
      row.targets->setObjectName(QStringLiteral("input_") + key);
      row.targets->setScope(m_state.object(key));
      QObject::connect(row.targets.get(), &CutTargetsPanel::scopeChanged, row.targets.get(),
                       [this, key](const QJsonObject& value) {
        auto call = actions().objectChanged;
        if (call) { call(key, value); }
      });
      QObject::connect(row.targets.get(), &CutTargetsPanel::highlightChanged, row.targets.get(),
                       [this](const Selection& items) {
        auto call = actions().highlightRequested;
        if (call) { call(items); }
      });
      row.targetsView = createNativeWidgetView(row.targets.get());
      // Under its name in bold, as the shared panel's cut scope.
      if (row.heading == nil) {
        row.heading = label(input.label);
        row.heading.font = [NSFont boldSystemFontOfSize:[NSFont systemFontSize]];
        row.heading.toolTip = nativeString(input.tooltip);
        row.headingRow = spanningRow(grid, row.heading, 6, 2);
      }
      NSStackView* box = column();
      addFullWidth(box, (__bridge NSView*)row.targetsView->nativeView());
      field = box;
      spanning = true;
      break;
    }
    case InputDef::Type::List:
      // Declarative lists contain fields; nesting is not supported by the
      // shared CommandState row representation either.
      return;
    case InputDef::Type::Note:
      // A line of text and its buttons, made by refresh (mitcad#655).
      row.noteContent = column();
      row.noteContent.spacing = 2;
      field = row.noteContent;
      spanning = input.label.isEmpty() && !input.fieldColumn;
      break;
    }
    if (field == nil) {
      return;
    }
    row.box = field;
    row.box.accessibilityIdentifier = nativeString(QStringLiteral("row_") + key);
    if (spanning) {
      row.mainRow = spanningRow(grid, field, 3, 3);
    } else {
      // A disclosure carries its label itself; a note in the field column
      // (InputDef::fieldColumn) has none.
      // A label that follows the state (InputDef::labelFor: the tools' rows
      // named by their option's value, mitcad#1066) has a caption too.
      if (!input.disclosure &&
          (!input.label.isEmpty() || (input.labelFor && input.type != InputDef::Type::Note))) {
        row.caption = captionLabel(input.label, input.tooltip);
        row.caption.accessibilityIdentifier = nativeString(QStringLiteral("caption_") + key);
      }
      row.mainRow = gridRow(grid, row.caption, field, 3, 3);
    }
    row.note = label(QString(), true);
    row.note.hidden = YES;
    row.noteRow = gridRow(grid, nil, row.note, 0, 3);
    row.noteRow.hidden = YES;
    m_rows.push_back(std::move(row));
  }

  void refreshChoices(Row& row, const CommandState& scope) {
    if (row.picker != nil) {
      const QString value = scope.choice(row.input->id);
      QString full;
      for (const auto& option : row.input->choicesIn(scope)) {
        if (option.first == value) { full = option.second; break; }
      }
      if (full.isEmpty()) { full = value; }
      QString text = full;
      for (const ChoicePickerRow& option : row.input->choicePicker(scope)) {
        if (option.value == value && !option.shortLabel.isEmpty()) { text = option.shortLabel; break; }
      }
      row.picker.title = nativeString(text);
      row.picker.toolTip = nativeString(full);
      row.picker.accessibilityValue = nativeString(text);
      if (row.pickerShown != text) {
        row.pickerShown = text;
        qDebug().noquote() << QStringLiteral("Panel %1 input %2 shows: %3").arg(m_def.name, row.key, text);
      }
      return;
    }
    if (row.tile != nil) {
      refreshTile(row, scope);
      return;
    }
    if (row.choiceButtons != nil) {
      const QString value = scope.choice(row.input->id);
      for (NSButton* button in row.choiceButtons) {
        button.state = qtString(button.identifier).section(QLatin1Char('|'), 2) == value
                           ? NSControlStateValueOn : NSControlStateValueOff;
      }
      return;
    }
    if (row.choiceList) {
      refreshChoiceList(row, scope);
      return;
    }
    QVector<QPair<QString, QString>> options = row.input->choicesIn(scope);
    const QString value = scope.choice(row.input->id);
    if (!value.isEmpty() && std::none_of(options.cbegin(), options.cend(), [&value](const auto& option) {
          return option.first == value;
        })) {
      options.append({value, value});
    }
    bool same = row.popup.numberOfItems == options.size();
    for (int index = 0; same && index < options.size(); ++index) {
      NSMenuItem* item = [row.popup itemAtIndex:static_cast<NSInteger>(index)];
      same = (item.isSeparatorItem || qtString(item.title) == options[index].second) &&
             qtString(static_cast<NSString*>(item.representedObject)) == options[index].first;
    }
    if (!same) {
      [row.popup removeAllItems];
      QStringList labels;
      int pictures = 0;
      // Headings among the options stay disabled: only such a drop-down
      // leaves its items' enabled state to them.
      row.popup.autoenablesItems = std::none_of(options.cbegin(), options.cend(), [](const auto& option) {
        return option.first.startsWith(choiceHeadingPrefix());
      });
      for (const auto& option : options) {
        if (isChoiceSeparator(option.first)) {
          // A line between the options (mitcad#828), not choosable.
          NSMenuItem* line = [NSMenuItem separatorItem];
          line.representedObject = nativeString(option.first);
          [row.popup.menu addItem:line];
          labels.append(QStringLiteral("---"));
          continue;
        }
        NSMenuItem* item = [[NSMenuItem alloc] initWithTitle:nativeString(option.second)
                                                   action:nil keyEquivalent:@""];
        item.representedObject = nativeString(option.first);
        if (option.first.startsWith(choiceHeadingPrefix())) {
          // A heading of the options after it (mitcad#655): small, bold, not
          // a choice, as the shared drop-down's.
          item.enabled = NO;
          item.attributedTitle = [[NSAttributedString alloc]
              initWithString:nativeString(option.second)
                  attributes:@{NSFontAttributeName : [NSFont boldSystemFontOfSize:[NSFont smallSystemFontSize]],
                               NSForegroundColorAttributeName : NSColor.secondaryLabelColor}];
        } else if (row.input->choiceImage) {
          // The option's picture beside it (a material's or an appearance's
          // swatch, mitcad#1066).
          item.image = optionImage(row.input->choiceImage(option.first), row.input->choiceImageSize);
          if (item.image != nil && row.input->choiceImageMask) {
            // A mask (mitcad#2758: a font's sample): a template image,
            // which AppKit draws in the menu's and the selected row's text
            // colour on either appearance. (`template` is a C++ keyword.)
            [item.image setTemplate:YES];
          }
          pictures += item.image != nil ? 1 : 0;
        }
        [row.popup.menu addItem:item];
        labels.append(option.second);
      }
      qDebug().noquote() << QStringLiteral("Panel %1 options %2: %3")
                                .arg(m_def.name, row.key, labels.join(QStringLiteral(" | ")));
      if (row.input->choiceImage) {
        qDebug().noquote() << QStringLiteral("Panel %1 option pictures %2: %3 of %4")
                                  .arg(m_def.name, row.key)
                                  .arg(pictures)
                                  .arg(options.size());
      }
    }
    NSInteger selected = 0;
    for (int index = 0; index < options.size(); ++index) {
      if (options[index].first == value) {
        selected = static_cast<NSInteger>(index);
        break;
      }
    }
    if (!options.isEmpty()) {
      [row.popup selectItemAtIndex:selected];
    }
  }

  // A list instead of icon buttons (mitcad#7660), as the shared panel's
  // (CommandPanel::refreshChoiceList): the options the state offers by
  // their names, the ones that cannot be chosen now disabled with why as
  // their tooltip, nothing shown while none is chosen.
  void refreshChoiceList(Row& row, const CommandState& scope) {
    const QVector<ChoiceListEntry> entries = choiceListEntries(*row.input, scope);
    bool same = row.popup.numberOfItems == entries.size();
    for (int index = 0; same && index < entries.size(); ++index) {
      NSMenuItem* item = [row.popup itemAtIndex:static_cast<NSInteger>(index)];
      same = qtString(item.title) == choiceName(entries[index].name) &&
             qtString(static_cast<NSString*>(item.representedObject)) == entries[index].value;
    }
    if (!same) {
      [row.popup removeAllItems];
      row.popup.autoenablesItems = NO; // the refused ones stay disabled
      QStringList names;
      for (const ChoiceListEntry& entry : entries) {
        NSMenuItem* item = [[NSMenuItem alloc] initWithTitle:nativeString(choiceName(entry.name))
                                                      action:nil
                                               keyEquivalent:@""];
        item.representedObject = nativeString(entry.value);
        [row.popup.menu addItem:item];
        names.append(choiceName(entry.name));
      }
      qDebug().noquote() << QStringLiteral("Panel %1 options %2: %3")
                                .arg(m_def.name, row.key, names.join(QStringLiteral(" | ")));
    }
    for (int index = 0; index < entries.size(); ++index) {
      const ChoiceListEntry& entry = entries[index];
      NSMenuItem* item = [row.popup itemAtIndex:static_cast<NSInteger>(index)];
      item.enabled = entry.refused.isEmpty() ? YES : NO;
      item.toolTip = !entry.refused.isEmpty()   ? nativeString(entry.refused)
                     : entry.label != entry.name ? nativeString(choiceName(entry.label))
                                                 : nil;
    }
    // Nothing to choose: no list, only the button beside it.
    row.popup.hidden = entries.isEmpty() ? YES : NO;
    [row.popup selectItemAtIndex:static_cast<NSInteger>(choiceListIndex(*row.input, entries, scope))];
  }

  // A fixed choice's label or name in the interface language, as the shared
  // panel's choiceLabel.
  static QString choiceName(const QString& source) {
    return QCoreApplication::translate("Choice", source.toUtf8().constData());
  }

  // The preference changed while the form is open: its fields made again
  // with their values, the keyboard back in the choice's new list or its
  // chosen button when it was in the row's old one.
  void followChoiceDropDowns() {
    if (std::none_of(m_rows.begin(), m_rows.end(), [](const Row& row) { return row.input->iconChoice(); })) {
      return;
    }
    QString keyboard;
    NSResponder* responder = m_root.window.firstResponder;
    for (const Row& row : m_rows) {
      if (responder != nil && ((row.popup != nil && responder == row.popup) ||
                               (row.choiceButtons != nil && [row.choiceButtons containsObject:responder]))) {
        keyboard = row.key;
      }
    }
    rebuildFields();
    refresh(m_state);
    if (const Row* row = keyboard.isEmpty() ? nullptr : findRow(keyboard)) {
      NSView* target = row->popup;
      for (NSButton* button in row->choiceButtons) {
        if (target == nil || button.state == NSControlStateValueOn) {
          target = button;
        }
      }
      if (target != nil && !target.hidden) {
        [m_root.window makeFirstResponder:target];
      }
    }
    qDebug().noquote() << QStringLiteral("Panel %1 choices: %2 (preference)")
                              .arg(m_def.name, choiceDropDownsPreferred() ? QStringLiteral("drop-downs")
                                                                          : QStringLiteral("icon buttons"));
  }

  void openPicker(const QString& key) {
    Row* row = findRow(key);
    if (row == nullptr || row->picker == nil || (m_picker != nullptr && m_picker->isVisible())) { return; }
    const CommandState scope = row->list.isEmpty() ? m_state : m_state.row(row->list, row->index);
    const QString current = scope.choice(row->input->id);
    QHash<QString, ChoicePickerRow> details;
    for (const ChoicePickerRow& option : row->input->choicePicker(scope)) { details.insert(option.value, option); }
    QVector<PickerEntry> entries;
    bool separator = false;
    for (const auto& option : row->input->choicesIn(scope)) {
      if (isChoiceSeparator(option.first)) { separator = true; continue; }
      if (option.first.startsWith(choiceHeadingPrefix())) { continue; }
      const ChoicePickerRow detail = details.value(option.first);
      PickerEntry entry;
      entry.value = option.first;
      entry.name = detail.shortLabel.isEmpty() ? option.second : detail.shortLabel;
      entry.section = detail.heading;
      // The option's picture as its swatch (mitcad#1141).
      entry.swatch = row->input->choiceImage ? row->input->choiceImage(option.first) : QImage();
      entry.tooltip = option.second;
      entry.tag = detail.tag;
      entry.search = QStringList{option.second, detail.heading, detail.search}.join(QLatin1Char(' '));
      entry.checked = option.first == current;
      entry.lineBefore = separator;
      separator = false;
      entries.append(entry);
    }
    const auto changed = actions().choiceChanged;
    const QPointer<CommandSession> session = m_session;
    m_picker = LibraryPicker::open(m_sectionHost.get(), QObject::tr("%1 Picker").arg(row->input->label),
                                  QStringLiteral("%1 picker").arg(row->input->label), entries, current, QPoint(),
                                  [session, changed, key](const QString& value) {
                                    if (session != nullptr && changed) { changed(key, value); }
                                  }, QStringLiteral("input_") + key);
  }

  // The chosen option's picture, name and detail on its tile (TileButton).
  void refreshTile(Row& row, const CommandState& scope) {
    const ChoiceTile tile = row.input->choiceTile(scope);
    const QString text = tile.detail.isEmpty() ? tile.title : tile.title + QLatin1Char('\n') + tile.detail;
    if (text == row.tileText && tile.image.cacheKey() == row.tilePicture) {
      return;
    }
    row.tileText = text;
    row.tilePicture = tile.image.cacheKey();
    row.tile.image = tileImage(tile.image);
    row.tile.imagePosition = row.tile.image == nil ? NSNoImage : NSImageLeading;
    NSMutableAttributedString* title = [[NSMutableAttributedString alloc]
        initWithString:nativeString(tile.title)
            attributes:@{NSFontAttributeName : [NSFont systemFontOfSize:[NSFont systemFontSize]],
                         NSForegroundColorAttributeName : NSColor.labelColor}];
    if (!tile.detail.isEmpty()) {
      [title appendAttributedString:[[NSAttributedString alloc]
                                        initWithString:nativeString(QLatin1Char('\n') + tile.detail)
                                            attributes:@{NSFontAttributeName : [NSFont systemFontOfSize:[NSFont smallSystemFontSize]],
                                                         NSForegroundColorAttributeName : NSColor.secondaryLabelColor}]];
    }
    row.tile.attributedTitle = title;
    row.tile.accessibilityValue = nativeString(tile.title);
    // As the shared panel logs it, its detail in parentheses (mitcad#1066).
    qDebug().noquote() << QStringLiteral("Panel %1 tile %2: %3%4")
                              .arg(m_def.name, row.key, tile.title,
                                   tile.detail.isEmpty() ? QString() : QStringLiteral(" (%1)").arg(tile.detail));
  }

  // A selection button's state, title and accessibility value from the
  // input taking the picks (m_active): switching inputs, by click, key or
  // the session moving on after a pick, changes the titles as the checked
  // state (mitcad#3541).
  void showSelectState(Row& row) {
    const bool active = !m_active.isEmpty() && row.key == m_active;
    row.select.state = active ? NSControlStateValueOn : NSControlStateValueOff;
    row.select.title = nativeString(selectionTitle(*row.input, row.selectCount, active));
    row.select.accessibilityValue =
        nativeString(active ? QObject::tr("Active selection input") : QObject::tr("Inactive selection input"));
  }

  void refreshOrder(Row& row, const Selection& items) {
    QStringList descriptions;
    for (const SelectionItem& item : items) {
      descriptions.append(item.describe());
    }
    if (descriptions == row.orderDescriptions) {
      return;
    }
    row.orderDescriptions = descriptions;
    for (NSView* child in [row.order.arrangedSubviews copy]) {
      [row.order removeArrangedSubview:child];
      [child removeFromSuperview];
    }
    for (int index = 0; index < descriptions.size(); ++index) {
      NSStackView* item = line();
      NSTextField* text = label(QStringLiteral("%1. %2").arg(index + 1).arg(descriptions[index]), true);
      [item addArrangedSubview:text];
      for (int direction : {-1, 1}) {
        NSButton* move = button(direction < 0 ? QStringLiteral("↑") : QStringLiteral("↓"),
                                QStringLiteral("move|%1|%2|%3").arg(row.key).arg(index).arg(index + direction));
        move.enabled = index + direction >= 0 && index + direction < descriptions.size();
        move.accessibilityLabel = nativeString(direction < 0 ? QObject::tr("Move %1 up").arg(descriptions[index])
                                                           : QObject::tr("Move %1 down").arg(descriptions[index]));
        [item addArrangedSubview:move];
      }
      NSButton* remove = button(QStringLiteral("−"), QStringLiteral("removeItem|%1|%2").arg(row.key).arg(index));
      remove.accessibilityLabel = nativeString(QObject::tr("Remove %1").arg(descriptions[index]));
      [item addArrangedSubview:remove];
      addFullWidth(row.order, item);
    }
  }

  // An operation's target bodies (InputDef::targetScope, mitcad#3545), as
  // the shared form's list: the automatic scope in secondary text while
  // none is picked, else each pick by name with its remove control; shown
  // while this form's target lists are open (m_picksState, mitcad#4783).
  void refreshTargetList(Row& row, const CommandState& scope) {
    const Selection& items = scope.items(row.input->id);
    // As the shared form (mitcad#3823): each body by its Browser name, its
    // kind until the session has named it.
    const QStringList words = pickRowWords(items, scope.itemWords(row.input->id));
    const QStringList rows = targetPickRows(words);
    const bool open = m_picksState.shown(true);
    row.picksToggle.title = nativeString(open ? QStringLiteral("▾") : QStringLiteral("▸"));
    row.picksToggle.accessibilityValue = nativeString(open ? QObject::tr("Expanded") : QObject::tr("Collapsed"));
    const bool wasHidden = row.targetList.hidden;
    row.targetList.hidden = !open;
    if (rows == row.targetRows) {
      if (wasHidden != row.targetList.hidden) {
        requestLayout();
      }
      return;
    }
    row.targetRows = rows;
    for (NSView* child in [row.targetList.arrangedSubviews copy]) {
      [row.targetList removeArrangedSubview:child];
      [child removeFromSuperview];
    }
    if (items.isEmpty()) {
      NSTextField* text = label(rows.value(0), true);
      text.toolTip = nativeString(QObject::tr("The operation acts on every eligible body while none is picked"));
      addFullWidth(row.targetList, text);
    } else {
      for (int index = 0; index < rows.size(); ++index) {
        NSStackView* item = line();
        [item addArrangedSubview:label(rows[index])];
        NSButton* remove = button(QStringLiteral("−"), QStringLiteral("removeItem|%1|%2").arg(row.key).arg(index));
        remove.accessibilityLabel = nativeString(QObject::tr("Remove %1").arg(words.value(index)));
        [item addArrangedSubview:remove];
        addFullWidth(row.targetList, item);
      }
    }
    if (open) {
      // As the shared form logs it.
      qDebug().noquote() << QStringLiteral("Panel %1 picks %2 shown: %3")
                                .arg(m_def.name, row.key, rows.join(QStringLiteral("; ")));
    }
    requestLayout();
  }

  // A value field's mark (InputDef::markFor, mitcad#980): its icon, the
  // tooltip saying why and what a click does.
  void refreshMark(Row& row, const FieldMark& mark) {
    if (mark == row.shownMark) {
      return;
    }
    row.shownMark = mark;
    row.mark.hidden = mark.isEmpty();
    if (mark.isEmpty()) {
      return;
    }
    const QString tip =
        mark.action.isEmpty() ? mark.tooltip : QObject::tr("%1\nClick: %2").arg(mark.tooltip, mark.action);
    if (NSImage* image = iconImage(themeIcon(mark.icon), panelPoints(16), tip)) {
      row.mark.image = image;
    }
    row.mark.toolTip = nativeString(tip);
    row.mark.accessibilityLabel = nativeString(mark.action.isEmpty() ? mark.tooltip : mark.action);
  }

  // A note row's text and buttons (NoteRow, mitcad#655): the text and the
  // icon buttons on a line, the text buttons under it, each link on a line
  // of its own. Made again only when the note changes.
  void refreshNote(Row& row, const InputNote& note) {
    if (row.noteContent == nil || (row.noteBuilt && sameNote(note, row.shownNote))) {
      return;
    }
    row.shownNote = note;
    row.noteBuilt = true;
    for (NSView* child in [row.noteContent.arrangedSubviews copy]) {
      [row.noteContent removeArrangedSubview:child];
      [child removeFromSuperview];
    }
    NSStackView* textLine = line();
    textLine.spacing = 4;
    textLine.distribution = NSStackViewDistributionFill;
    if (!note.text.isEmpty()) {
      NSTextField* text = label(note.text);
      text.accessibilityIdentifier = nativeString(QStringLiteral("note_") + row.key);
      if (note.oneLine) {
        // On one line, elided in the middle, the whole text its tooltip.
        text.maximumNumberOfLines = 1;
        text.lineBreakMode = NSLineBreakByTruncatingMiddle;
        text.toolTip = nativeString(note.text);
      }
      [text setContentHuggingPriority:1 forOrientation:NSLayoutConstraintOrientationHorizontal];
      [textLine addArrangedSubview:text];
    } else {
      [textLine addArrangedSubview:spring()];
    }
    bool icons = false;
    NSStackView* buttons = line();
    NSMutableArray<NSButton*>* links = [NSMutableArray array];
    for (int i = 0; i < note.actions.size(); ++i) {
      const QString icon = note.icons.value(i);
      const QString text = note.actions.at(i);
      const QString kind = QStringLiteral("note|%1|%2").arg(row.key).arg(i);
      if (icon == linkActionIcon()) {
        [links addObject:linkButton(text, kind)];
      } else if (!icon.isEmpty()) {
        NSImage* image = iconImage(themeIcon(icon), panelPoints(16), text);
        [textLine addArrangedSubview:image != nil ? iconButton(image, text, kind) : button(text, kind)];
        icons = true;
      } else {
        // Elided rather than wider than the card (Import from Slicer…).
        NSButton* control = button(text, kind);
        [control setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                          forOrientation:NSLayoutConstraintOrientationHorizontal];
        [buttons addArrangedSubview:control];
      }
    }
    if (!note.text.isEmpty() || icons) {
      addFullWidth(row.noteContent, textLine);
    }
    if (!note.notice.isEmpty()) {
      // The notice under the text's line (mitcad#1062), as the Qt note row
      // shows it: an error or a warning with its word in the level's fill,
      // another level as secondary text.
      const bool boxed = isProblem(note.noticeLevel);
      NSTextField* notice = label(noticeLevelText(note.noticeLevel, note.notice), !boxed);
      notice.accessibilityIdentifier = nativeString(QStringLiteral("note_notice_") + row.key);
      notice.accessibilityValue = nativeString(noticeLevelName(note.noticeLevel));
      if (boxed) {
        notice.drawsBackground = YES;
        notice.backgroundColor = noticeFillColor(note.noticeLevel);
      }
      addFullWidth(row.noteContent, notice);
    }
    if (buttons.arrangedSubviews.count > 0) {
      [row.noteContent addArrangedSubview:buttons];
    }
    for (NSButton* link in links) {
      addFullWidth(row.noteContent, link);
    }
  }

  // Shows or hides an input's grid rows and views together.
  // An fx toggle beside the input before it (InputDef::fxToggle with
  // besidePrevious, mitcad#1059, mitcad#1066): a small "fx" button at the
  // end of that input's line, pressed while its value varies with an
  // option, as the shared panel's. False when the input before it has no
  // line in the same form (it is then a row of its own).
  bool placeBesidePrevious(Row& row, const QString& list, int index) {
    if (m_rows.empty()) {
      return false;
    }
    NSView* previous = m_rows.back().box;
    if (m_rows.back().list != list || m_rows.back().index != index ||
        ![previous isKindOfClass:[NSStackView class]] ||
        static_cast<NSStackView*>(previous).orientation != NSUserInterfaceLayoutOrientationHorizontal) {
      return false;
    }
    const InputDef& input = *row.input;
    row.check = button(QString(), QStringLiteral("check|") + row.key);
    [row.check setButtonType:NSButtonTypePushOnPushOff];
    row.check.bezelStyle = NSBezelStyleSmallSquare;
    // A compact control as the form's other toggles: the fx as an image,
    // no title (expect-native-command-layout).
    row.check.title = @"";
    row.check.image = fxImage(input.label);
    row.check.imagePosition = NSImageOnly;
    row.check.toolTip = nativeString(input.tooltip.isEmpty() ? input.label : input.tooltip);
    row.check.accessibilityIdentifier = nativeString(QStringLiteral("input_") + row.key);
    row.check.accessibilityLabel = nativeString(input.label);
    row.check.translatesAutoresizingMaskIntoConstraints = NO;
    [row.check.widthAnchor constraintGreaterThanOrEqualToConstant:32].active = YES;
    [row.check.heightAnchor constraintGreaterThanOrEqualToConstant:28].active = YES;
    [row.check setContentHuggingPriority:NSLayoutPriorityRequired
                          forOrientation:NSLayoutConstraintOrientationHorizontal];
    [row.check setContentCompressionResistancePriority:NSLayoutPriorityRequired
                                        forOrientation:NSLayoutConstraintOrientationHorizontal];
    [static_cast<NSStackView*>(previous) addArrangedSubview:row.check];
    row.box = row.check;
    return true;
  }

  void setRowShown(Row& row, bool shown) {
    setHidden(row.box, !shown);
    setHidden(row.caption, !shown);
    setHidden(row.heading, !shown);
    setHidden(row.headingRow, !shown);
    setHidden(row.mainRow, !shown);
  }

  void updateNote(Row& row) {
    if (row.note == nil) {
      return;
    }
    const auto texts = m_notes.value(row.key);
    const bool error = !texts.first.isEmpty();
    const QString text = error ? texts.first : texts.second;
    row.note.stringValue = nativeString(text);
    const QString tip = error ? QString() : m_noteTips.value(row.key);
    row.note.toolTip = tip.isEmpty() ? nil : nativeString(tip);
    row.note.textColor = error ? NSColor.systemRedColor : NSColor.secondaryLabelColor;
    const bool noteShown = !text.isEmpty() && row.box != nil && !row.box.hidden;
    setHidden(row.note, !noteShown);
    setHidden(row.noteRow, !noteShown);
    row.box.accessibilityHelp = nativeString(text);
    if (row.edit != nil) {
      row.edit.accessibilityHelp = nativeString(text);
    }
  }

  bool shown(const Row& row) const {
    return !row.box.hidden && !row.box.hiddenOrHasHiddenAncestor;
  }

  Row* findRow(const QString& key) {
    const auto row = std::find_if(m_rows.begin(), m_rows.end(), [&key](const Row& candidate) {
      return candidate.key == key;
    });
    return row == m_rows.end() ? nullptr : &*row;
  }

  const Row* findRow(const QString& key) const {
    const auto row = std::find_if(m_rows.cbegin(), m_rows.cend(), [&key](const Row& candidate) {
      return candidate.key == key;
    });
    return row == m_rows.cend() ? nullptr : &*row;
  }

  // The shown, enabled value input whose field `field` is.
  const Row* valueRow(NSTextField* field) const {
    for (const Row& row : m_rows) {
      if (row.edit == field && field != nil && row.input->type == InputDef::Type::Value) {
        return inputEnabled(row.key) && shown(row) ? &row : nullptr;
      }
    }
    return nullptr;
  }

  // The value field's text stepped by `by` (ParameterField::stepText: the
  // shared rules and log line), in its field editor as typed: the field's
  // own undo, and the text notification that carries it to the session
  // (textChanged), which evaluates it and previews at once.
  void stepValue(const Row& row, double by, const QString& how) {
    NSText* current = row.edit.currentEditor;
    NSTextView* editor = [current isKindOfClass:NSTextView.class] ? (NSTextView*)current : nil;
    if (editor == nil) {
      return;
    }
    ParameterField::stepText(qtString(editor.string), expressionOptions(row.key), by, how, m_expressionHost.data(),
                             [editor](const QString& after) {
                               NSString* text = nativeString(after);
                               const NSRange all = NSMakeRange(0, editor.string.length);
                               if ([editor shouldChangeTextInRange:all replacementString:text]) {
                                 [editor replaceCharactersInRange:all withString:text];
                                 [editor didChangeText];
                               }
                             });
  }

  // An inspection's rows (mitcad#1354), as the shared panel's ResultRows
  // shows them: the pair's values first, the main one (Distance) bold in a
  // larger type, then a group for each pick under a header that folds it
  // (kept folded for the next answers); each row its name in its group's
  // column and its value beside it, a value too long for the panel's width
  // wrapping under it rather than being cut; a row's tooltip says what does
  // not fit (the points a distance is measured between), its menu has
  // Copy. Logged as the shared rows are (ResultRows::logRows).
  void setResultRows(const Inspection& result) {
    for (NSView* child in [m_resultRows.arrangedSubviews copy]) {
      [m_resultRows removeArrangedSubview:child];
      [child removeFromSuperview];
    }
    m_resultViews.clear();
    m_resultHeaders.clear();
    m_resultBodies.clear();
    if (result.values.empty() && result.groups.empty()) {
      m_resultBox.hidden = YES;
      return;
    }
    if (!result.values.empty()) {
      addFullWidth(m_resultRows, resultGrid(result.values, -1));
    }
    for (std::size_t g = 0; g < result.groups.size(); ++g) {
      const Inspection::Group& group = result.groups[g];
      const int index = static_cast<int>(g);
      if (m_resultFolded.size() <= g) {
        m_resultFolded.resize(g + 1, false);
      }
      // The header: its title in bold beside an arrow; a click anywhere on
      // it folds or unfolds the group.
      NSButton* header = button(QString(), QStringLiteral("resultGroup|%1").arg(index));
      header.bordered = NO;
      header.imagePosition = NSImageLeading;
      header.alignment = NSTextAlignmentLeft;
      header.attributedTitle = [[NSAttributedString alloc]
          initWithString:nativeString(group.title)
              attributes:@{NSFontAttributeName : [NSFont boldSystemFontOfSize:[NSFont systemFontSize]],
                           NSForegroundColorAttributeName : NSColor.labelColor}];
      header.accessibilityIdentifier = nativeString(QStringLiteral("commandResultGroup%1").arg(index + 1));
      header.accessibilityLabel = nativeString(group.title);
      [header setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                       forOrientation:NSLayoutConstraintOrientationHorizontal];
      [m_resultRows addArrangedSubview:header];
      // Indented under its header's arrow.
      NSStackView* body = column();
      body.edgeInsets = NSEdgeInsetsMake(0, 18, 0, 0);
      addFullWidth(body, resultGrid(group.values, index));
      addFullWidth(m_resultRows, body);
      m_resultHeaders.push_back(header);
      m_resultBodies.push_back(body);
      foldResultGroup(index, m_resultFolded[g]);
    }
    m_resultBox.hidden = NO;
    ResultRows::logRows(m_def.name, result);
  }

  // Rows of names and values, the names in one column (group -1: the pair's
  // values; a group's rows are keyed "<n> <name>" as the shared rows').
  NSGridView* resultGrid(const std::vector<Inspection::Value>& values, int group) {
    NSGridView* grid = [NSGridView gridViewWithNumberOfColumns:2 rows:0];
    grid.translatesAutoresizingMaskIntoConstraints = NO;
    grid.rowSpacing = 2;
    grid.columnSpacing = 12;
    grid.yPlacement = NSGridCellPlacementTop;
    [grid columnAtIndex:0].xPlacement = NSGridCellPlacementLeading;
    [grid columnAtIndex:1].xPlacement = NSGridCellPlacementFill;
    for (const Inspection::Value& value : values) {
      const QString key = group < 0 ? value.name : QStringLiteral("%1 %2").arg(group + 1).arg(value.name);
      const int number = static_cast<int>(m_resultViews.size()) + 1;
      NSTextField* name = [NSTextField labelWithString:nativeString(value.name)];
      NSTextField* text = [NSTextField wrappingLabelWithString:nativeString(value.value)];
      NSFont* font = [NSFont systemFontOfSize:[NSFont systemFontSize]];
      name.font = value.main ? [NSFont boldSystemFontOfSize:[NSFont systemFontSize]] : font;
      // The main value in a larger type.
      text.font = value.main ? [NSFont boldSystemFontOfSize:std::round([NSFont systemFontSize] * 1.35)] : font;
      text.lineBreakMode = NSLineBreakByCharWrapping;
      [text setContentCompressionResistancePriority:NSLayoutPriorityDefaultLow
                                     forOrientation:NSLayoutConstraintOrientationHorizontal];
      [name setContentHuggingPriority:NSLayoutPriorityDefaultHigh forOrientation:NSLayoutConstraintOrientationHorizontal];
      name.accessibilityIdentifier = nativeString(QStringLiteral("commandResultName%1").arg(number));
      text.accessibilityIdentifier = nativeString(QStringLiteral("commandResultValue%1").arg(number));
      text.accessibilityLabel = nativeString(value.name);
      // Copy in the row's menu (its value's number and unit).
      NSMenu* menu = [[NSMenu alloc] initWithTitle:@""];
      menu.delegate = m_target;
      NSMenuItem* copy = [menu addItemWithTitle:nativeString(QObject::tr("Copy"))
                                         action:@selector(copyResult:)
                                  keyEquivalent:@""];
      copy.target = m_target;
      copy.representedObject = @[ nativeString(key), nativeString(value.value) ];
      for (NSTextField* part in @[ name, text ]) {
        part.selectable = NO;
        part.menu = menu;
        part.translatesAutoresizingMaskIntoConstraints = NO;
        if (!value.tip.isEmpty()) {
          part.toolTip = nativeString(value.tip);
        }
      }
      [grid addRowWithViews:@[ name, text ]];
      m_resultViews.push_back({key, text});
    }
    return grid;
  }

  // A result group's rows shown or folded away under its header.
  void foldResultGroup(int group, bool folded) {
    const auto index = static_cast<std::size_t>(group);
    if (index >= m_resultHeaders.size() || index >= m_resultFolded.size()) {
      return;
    }
    m_resultFolded[index] = folded;
    m_resultHeaders[index].image = symbolImage(folded ? @"chevron.right" : @"chevron.down",
                                               folded ? QObject::tr("Unfold") : QObject::tr("Fold"));
    m_resultHeaders[index].accessibilityValue = nativeString(folded ? QObject::tr("Collapsed") : QObject::tr("Expanded"));
    m_resultBodies[index].hidden = folded;
  }

  QPointer<CommandSession> m_session;
  const CommandDef m_def;
  CommandState m_state;
  // Whether this form's lists of target bodies are open (mitcad#4783):
  // closed when the form is made, not remembered, not shared.
  PanelPicksState m_picksState;
  QPointer<QWidget> m_expressionHost; // the fx tools' window (nativeExpressionHost)
  QPointer<LibraryPicker> m_picker;
  MitcadCommandFormTarget* __strong m_target;
  NSStackView* __strong m_root;
  NSStackView* __strong m_header;
  // The title and the feature's name field (setFeatureName, mitcad#6699);
  // none in a panel that names nothing.
  NSTextField* __strong m_title = nil;
  NSTextField* __strong m_name = nil;
  bool m_nameBeside = true;
  QString m_loggedName;
  NSStackView* __strong m_fields;
  NSStackView* __strong m_sections;
  NSGridView* __strong m_grid = nil;
  NSTextField* __strong m_result;
  // An inspection's rows (mitcad#1354): their box, its column, each row's
  // key and value, the groups' headers and rows, folded by group.
  NSView* __strong m_resultBox;
  NSStackView* __strong m_resultRows;
  struct ResultView {
    QString key; // "Distance", or "1 Radius" in the first pick's group
    NSTextField* __strong value = nil;
  };
  std::vector<ResultView> m_resultViews;
  std::vector<NSButton* __strong> m_resultHeaders;
  std::vector<NSStackView* __strong> m_resultBodies;
  std::vector<bool> m_resultFolded;
  MitcadCommandMessageField* __strong m_message;
  // The message as given and its level (mitcad#1040).
  QString m_messageText;
  NoticeLevel m_messageLevel = NoticeLevel::Hint;
  // The pointer is over the message (mitcad#1333).
  bool m_messageHovered = false;
  // The selection field whose button the pointer is over (mitcad#4636);
  // empty: none.
  QString m_hoveredField;
  NSStackView* __strong m_footer;
  NSButton* __strong m_ok;
  std::vector<Row> m_rows;
  QString m_highlightedInput; // setInputHighlighted (mitcad#3833)
  std::vector<HeaderAction> m_headerActions;
  // Declaration order keeps the presenter alive until its native adapter
  // has disconnected all callbacks, including queued model refreshes.
  struct Section {
    std::unique_ptr<QWidget> presenter;
    std::unique_ptr<NativeWidgetView> view;
  };
  std::unique_ptr<QWidget> m_sectionHost = std::make_unique<QWidget>();
  std::vector<Section> m_auxiliary;
  QHash<QString, int> m_counts;
  QHash<QString, QString> m_pendingStructure;
  QHash<QString, QPair<QString, QString>> m_notes;
  QHash<QString, QString> m_noteTips; // mitcad#7662
  QString m_active;
  QString m_editingKey; // the value field AppKit edits (mitcad#250)
  // The key event that stepped a value last, whose further move commands
  // are the same key's (mitcad#1350), and the wheel's turn not yet a step.
  NSEvent* __strong m_steppedKey = nil;
  int m_wheel = 0;
  QTimer m_logTimer;
};

std::unique_ptr<NativeCommandForm> createNativeCommandForm(CommandSession& session, QWidget* parameterOwner) {
  return std::make_unique<AppKitCommandForm>(session, parameterOwner);
}

} // namespace mitcad

@implementation MitcadCommandFormTarget
- (void)formResized:(NSNotification*)notification {
  (void)notification;
  if (form != nullptr) {
    form->placeName();
  }
}
- (void)performAction:(id)sender {
  if (form != nullptr && [sender isKindOfClass:[NSControl class]]) {
    form->action(static_cast<NSControl*>(sender));
  }
}
- (void)messageHovered:(BOOL)on {
  if (form != nullptr) {
    form->messageHovered(on);
  }
}
- (void)field:(NSString*)key hovered:(BOOL)on {
  if (form != nullptr && key != nil) {
    form->fieldHovered(mitcad::qtString(key), on);
  }
}
- (BOOL)valueField:(NSTextField*)field wheel:(NSEvent*)event {
  return form != nullptr && form->wheel(field, event);
}
- (void)copyResult:(id)sender {
  if (form == nullptr || ![sender isKindOfClass:NSMenuItem.class]) {
    return;
  }
  NSArray* row = ((NSMenuItem*)sender).representedObject;
  if ([row isKindOfClass:NSArray.class] && row.count == 2) {
    form->copyResult(mitcad::qtString(row[0]), mitcad::qtString(row[1]));
  }
}
// A result row's menu opens (mitcad#1354), as the shared row's logs it.
- (void)menuWillOpen:(NSMenu*)menu {
  (void)menu;
  qDebug().noquote() << QStringLiteral("Context menu: Copy");
}
- (void)controlTextDidChange:(NSNotification*)notification {
  if (form != nullptr) {
    form->textChanged(static_cast<NSTextField*>(notification.object));
  }
}
- (void)controlTextDidEndEditing:(NSNotification*)notification {
  if (form != nullptr) {
    form->valueCommitted(static_cast<NSTextField*>(notification.object));
  }
}
- (BOOL)control:(NSControl*)control textView:(NSTextView*)textView doCommandBySelector:(SEL)command {
  (void)textView;
  return form != nullptr && form->textCommand(static_cast<NSTextField*>(control), command);
}
// AppKit's completion (F5 or Option-Esc) offers a value field's parameters.
- (NSArray<NSString*>*)control:(NSControl*)control
                      textView:(NSTextView*)textView
                   completions:(NSArray<NSString*>*)words
           forPartialWordRange:(NSRange)charRange
           indexOfSelectedItem:(NSInteger*)index {
  NSArray<NSString*>* names =
      form != nullptr && [control isKindOfClass:NSTextField.class]
          ? form->completions(static_cast<NSTextField*>(control), textView, charRange)
          : nil;
  if (names == nil) {
    return words;
  }
  if (index != nullptr) {
    *index = names.count > 0 ? 0 : -1;
  }
  return names;
}
@end

@implementation MitcadCommandMessageField {
  NSTrackingArea* hoverTracking;
}
// The pointer's coming and going over the shown message (mitcad#1333).
- (void)updateTrackingAreas {
  [super updateTrackingAreas];
  if (hoverTracking == nil) {
    hoverTracking = [[NSTrackingArea alloc]
        initWithRect:NSZeroRect
             options:NSTrackingMouseEnteredAndExited | NSTrackingActiveInActiveApp | NSTrackingInVisibleRect
               owner:self
            userInfo:nil];
    [self addTrackingArea:hoverTracking];
  }
}
- (void)mouseEntered:(NSEvent*)event {
  (void)event;
  [target messageHovered:YES];
}
- (void)mouseExited:(NSEvent*)event {
  (void)event;
  [target messageHovered:NO];
}
// A message cleared ends the hover (AppKitCommandForm::setMessage); the
// command's end takes its places away (MainWindow::updateIdleView).
@end

@implementation MitcadCommandSelectButton {
  NSTrackingArea* hoverTracking;
}
// The pointer's coming and going over the field's button (mitcad#4636).
- (void)updateTrackingAreas {
  [super updateTrackingAreas];
  if (hoverTracking == nil) {
    hoverTracking = [[NSTrackingArea alloc]
        initWithRect:NSZeroRect
             options:NSTrackingMouseEnteredAndExited | NSTrackingActiveInActiveApp | NSTrackingInVisibleRect
               owner:self
            userInfo:nil];
    [self addTrackingArea:hoverTracking];
  }
}
- (void)mouseEntered:(NSEvent*)event {
  (void)event;
  [formTarget field:fieldKey hovered:YES];
}
- (void)mouseExited:(NSEvent*)event {
  (void)event;
  [formTarget field:fieldKey hovered:NO];
}
// Rebuilt rows end the hover (AppKitCommandForm::rebuildFields).
@end

@implementation MitcadCommandValueField
// The wheel steps the value while the field has the keyboard (mitcad#1350);
// AppKit's field editor passes the wheel up to the field it edits.
- (void)scrollWheel:(NSEvent*)event {
  MitcadCommandFormTarget* owner = target;
  if (owner != nil && [owner valueField:self wheel:event]) {
    return;
  }
  [super scrollWheel:event];
}
@end
