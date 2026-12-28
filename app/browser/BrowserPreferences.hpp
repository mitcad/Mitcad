// SPDX-License-Identifier: MIT
#pragma once

// The Browser's preferences (mitcad#1699).

#include <algorithm>

#include <QObject>
#include <QString>

namespace mitcad {

// Preferences > General > "Show used sketches under their features"
// (settings "browser/consumeSketches"), off by default: while it is on,
// the Browser lists each component's features in a Features folder, with
// the sketches each uses under it (a sketch several features use under each
// of them), and keeps only the sketches no feature uses in the Sketches
// folder (BrowserPanel::setConsumeSketches). Off, the Browser is as before.
bool browserConsumeSketches();
// Saves the choice and tells every window's Browser, which rebuilds its
// rows at once.
void setBrowserConsumeSketches(bool on);

// Where a Browser row's Activate radio button or Show eye is (mitcad#2223,
// Preferences > Display > Browser Activate button and Browser Show eye):
// Classic, the default, keeps it where it always was (the radio button
// right after the component's name, the eye before the row's icon); Right
// puts it in one column at the right edge of the visible row, the same x on
// every row (BrowserPanel::setControlPlaces).
enum class BrowserControlPlace { Classic, Right };
// The place's settings value ("classic", "right") and back; an unknown
// value is Classic.
QString browserControlPlaceId(BrowserControlPlace place);
BrowserControlPlace browserControlPlaceFromId(const QString& id);
// The saved places (settings "browser/activateButtonPlace" and
// "browser/showEyePlace"), Classic without a saved choice.
BrowserControlPlace browserActivatePlace();
BrowserControlPlace browserEyePlace();
// Save a place and tell every window's Browser, which lays its rows out
// again at once; nothing when it is already the saved one. Restore Defaults
// saves Classic for both.
void setBrowserActivatePlace(BrowserControlPlace place);
void setBrowserEyePlace(BrowserControlPlace place);

// How the timeline is shown (mitcad#2427, GitHub mitcad/Mitcad#581,
// Preferences > Display > Timeline): Strip, the default, the bar of icons
// at the bottom; History list, a panel in the left column under the Browser
// with a row per timeline item, its name beside its icon, and the marker a
// bar between the rows (TimelineWidget::Presentation). Every window
// follows a change at once.
enum class TimelinePresentation { Strip, HistoryList };
// The choice's settings value ("strip", "list") and back; an unknown value
// is Strip.
QString timelinePresentationId(TimelinePresentation presentation);
TimelinePresentation timelinePresentationFromId(const QString& id);
// The saved choice (settings "timeline/presentation"), Strip without one.
TimelinePresentation timelinePresentation();
// Saves the choice and tells every window (timelinePresentationChanged)
// when it changed; Restore Defaults saves Strip.
void setTimelinePresentation(TimelinePresentation presentation);

// The room of the Browser's rows (mitcad#2513, GitHub mitcad/Mitcad#675,
// Preferences > Display > Browser row spacing): Standard, the default, the
// height each layout always had (Floating's sidebar rows, the Docked
// panel's rows); Compact shows more rows in a short panel; Comfortable
// gives roomier rows, easier to read and to click. Every window's Browser
// follows a change at once (BrowserPanel::setRowSpacing).
enum class BrowserRowSpacing { Compact, Standard, Comfortable };
// The choice's settings value ("compact", "standard", "comfortable") and
// back; an unknown value is Standard.
QString browserRowSpacingId(BrowserRowSpacing spacing);
BrowserRowSpacing browserRowSpacingFromId(const QString& id);
// The saved choice (settings "browser/rowSpacing"), Standard without one.
BrowserRowSpacing browserRowSpacing();
// Saves the choice and tells every window's Browser (rowSpacingChanged)
// when it changed; Restore Defaults saves Standard.
void setBrowserRowSpacing(BrowserRowSpacing spacing);

// A Browser row's height with `spacing` (inline: the panel's unit tests do
// not link BrowserPreferences.cpp). `standard` is the layout's own least
// row height (26 px for Floating's rows, panel::kRowHeight for Docked's),
// `content` the height the style gives the row's icon and name, `least`
// the least that keeps the icon, the name and the controls whole with a
// little air (the selection's band and the Rows background's box are inset
// from the row). Standard is the height as it always was, the larger of
// `standard` and `content`; Compact a fifth less, never below `content` or
// `least`; Comfortable a quarter more. Larger interface, text or icon sizes
// raise `content` and `least`, so that every spacing keeps the row whole.
inline int spacedBrowserRowHeight(BrowserRowSpacing spacing, int standard, int content, int least) {
  const int base = std::max(standard, content);
  switch (spacing) {
  case BrowserRowSpacing::Compact:
    return std::max({content, least, base - base / 5});
  case BrowserRowSpacing::Comfortable:
    return base + base / 4;
  case BrowserRowSpacing::Standard:
    break;
  }
  return base;
}

// The active component's header row tinted in its component's colour
// (mitcad#2618, GitHub mitcad/Mitcad#670, Preferences > Display >
// "Highlight the active component in the Browser"; settings
// "browser/highlightActiveComponent"), off by default: a cue to which
// component new features go into. Every window's Browser follows a change at
// once (BrowserPanel::setHighlightActive); Restore Defaults turns it off.
bool browserHighlightActive();
void setBrowserHighlightActive(bool on);
// The design policy's badges on the Browser's component rows (mitcad#4042,
// Preferences > General > "Show design policy in the Browser"; settings
// "browser/showDesignPolicy"), off by default: while on, each component's
// row and the Root row show its design policy (Hybrid, Component, Assembly,
// Custom). Every window's Browser follows a change at once
// (BrowserPanel::setShowDesignPolicy); Restore Defaults turns it off.
bool browserShowDesignPolicy();
void setBrowserShowDesignPolicy(bool on);

// Sketch buttons on feature rows (mitcad#3199, GitHub mitcad/Mitcad#676,
// Preferences > General > "Show sketch buttons on feature rows"; settings
// "browser/sketchButtons"), off by default: while Show used sketches under
// their features is on as well, a feature row of the Features folder ends
// with a button for each sketch listed under it (or one button with the
// list of them where the row has no room), which opens the sketch and has
// the sketch row's context menu, also while the feature's row is folded
// (BrowserPanel::setSketchButtons). Every window's Browser follows a change
// at once; Restore Defaults turns it off.
bool browserSketchButtons();
void setBrowserSketchButtons(bool on);
// The click that opens a sketch from its button (settings
// "browser/sketchButtonClick"): Double, the default, a double-click as on
// the sketch's own row; Single a single click, as the rows' other inline
// buttons (the eye, the gear) act. Neither selects a row.
enum class SketchButtonClick { Double, Single };
// The choice's settings value ("double", "single") and back; an unknown
// value is Double.
QString sketchButtonClickId(SketchButtonClick click);
SketchButtonClick sketchButtonClickFromId(const QString& id);
SketchButtonClick browserSketchButtonClick();
// Saves the choice and tells every window's Browser when it changed;
// Restore Defaults saves Double.
void setBrowserSketchButtonClick(SketchButtonClick click);
// The sketch's Show eye after each sketch button (mitcad#7398, GitHub
// mitcad/Mitcad#2016, Preferences > Browser and Timeline > "Show sketch
// eyes on feature rows"; settings "browser/sketchButtonEyes"), off by
// default: shows or hides the sketch with a click while the feature's row
// is folded (BrowserPanel::setSketchEyes). Only while the buttons are on;
// every window's Browser follows a change at once; Restore Defaults turns
// it off.
bool browserSketchButtonEyes();
void setBrowserSketchButtonEyes(bool on);

// Component activation action (mitcad#3417, GitHub mitcad/Mitcad#1151,
// Preferences > Assembly; settings "browser/componentActivationAction"):
// what the Browser folds and opens when the active component changes
// (BrowserPanel::foldForActivation). Previous is the component that was
// active, Target the one activated. None, the default, changes no row;
// a collapse folds the component's row and every row under it (the root's
// own row stays open); an expansion opens the row and every row under it.
// Read at each switch, so the next one follows a change at once; Restore
// Defaults saves None.
enum class ComponentActivationAction {
  None,
  CollapsePreviousCollapseTarget,
  CollapsePreviousExpandTarget,
  CollapseTarget,
  ExpandTarget,
};
// The choice's settings value ("none", "collapse-previous-collapse-target",
// "collapse-previous-expand-target", "collapse-target", "expand-target")
// and back; an unknown value is None.
QString componentActivationActionId(ComponentActivationAction action);
ComponentActivationAction componentActivationActionFromId(const QString& id);
// The saved choice, None without one.
ComponentActivationAction componentActivationAction();
// Saves the choice; false when it was already the saved one (written
// anyway over no saved choice, so that Restore Defaults leaves a value).
bool setComponentActivationAction(ComponentActivationAction action);
// What a choice does to each side (inline: the panel's unit tests use them
// without the settings).
inline bool activationCollapsesPrevious(ComponentActivationAction action) {
  return action == ComponentActivationAction::CollapsePreviousCollapseTarget ||
         action == ComponentActivationAction::CollapsePreviousExpandTarget;
}
inline bool activationCollapsesTarget(ComponentActivationAction action) {
  return action == ComponentActivationAction::CollapsePreviousCollapseTarget ||
         action == ComponentActivationAction::CollapseTarget;
}
inline bool activationExpandsTarget(ComponentActivationAction action) {
  return action == ComponentActivationAction::CollapsePreviousExpandTarget ||
         action == ComponentActivationAction::ExpandTarget;
}

// Edit linked components from the Browser (mitcad#3617, Preferences >
// Assembly > "Start Edit in Place from a linked component's row"; settings
// "browser/linkedRowEditInPlace"), off by default. Off, a linked
// component's row shows its Activate radio button disabled: a click on it
// neither activates the component nor loads its source, and its tooltip
// names the linked file and the source commands of its menu. On, that
// place shows the Edit in Place button, whose click starts Edit in Place,
// and a double-click on the row of a design whose preset is Assembly starts
// it too (BrowserController). Every window's Browser follows a change at
// once; Restore Defaults turns it off.
bool browserLinkedRowEditInPlace();
void setBrowserLinkedRowEditInPlace(bool on);

// The room of the History list's rows (mitcad#4121, GitHub
// mitcad/Mitcad#1384, Preferences > Display > History list row spacing),
// the same three heights as the Browser's rows (BrowserRowSpacing,
// spacedBrowserRowHeight) and independent of them: Standard, the default,
// the rows as they always were; Compact shows more rows in a short list;
// Comfortable gives roomier rows. Every window's History list follows a
// change at once (TimelineHistoryList::setRowSpacing). The settings value
// is the Browser's word ("compact", "standard", "comfortable"); an unknown
// value is Standard.
// The saved choice (settings "timeline/historyRowSpacing"), Standard
// without one.
BrowserRowSpacing historyRowSpacing();
// Saves the choice and tells every window's History list
// (historyRowSpacingChanged) when it changed; Restore Defaults saves
// Standard.
void setHistoryRowSpacing(BrowserRowSpacing spacing);

// Where a sketch's work steps show (mitcad#5214, GitHub mitcad/Mitcad#1705,
// Preferences › Display › Sketch steps): InPlace, the default, shows them
// in the timeline's place while a sketch is edited (the timeline out of
// sight meanwhile, as it always was); Above keeps the timeline in its place,
// the edited sketch marked in it, and shows the steps above it, and outside
// sketch mode shows a sketch's steps above its cell or row while the
// pointer rests on it or while it is the one sketch selected in the
// timeline (MainWindowSketchSteps.cpp). Every window follows a change at
// once.
enum class SketchStepsPlace { InPlace, Above };
// The choice's settings value ("in-place", "above") and back; an unknown
// value is InPlace.
QString sketchStepsPlaceId(SketchStepsPlace place);
SketchStepsPlace sketchStepsPlaceFromId(const QString& id);
// The saved choice (settings "timeline/sketchSteps"), InPlace without one.
SketchStepsPlace sketchStepsPlace();
// Saves the choice and tells every window (sketchStepsPlaceChanged) when it
// changed; Restore Defaults saves InPlace.
void setSketchStepsPlace(SketchStepsPlace place);

// Whether the Floating layout's Timeline strip is dragged out by its edge
// into a window of its own (mitcad#6989, Preferences › Browser and Timeline
// › Drag the Timeline out by its edge; settings "floating/timelineDragOut",
// beside "floating/timelineWindow/" and not in it, which Restore Default
// Layout forgets), on by default. Off, a drag on the strip's edge leaves it
// at the bottom; View › Panels › Timeline in Separate Window works either
// way (MainWindow::setUpTimelinePanel). Every window follows a change at
// once; Restore Defaults turns it on.
bool timelineDragOut();
// Saves the choice and tells every window (timelineDragOutChanged) when it
// changed.
void setTimelineDragOut(bool on);

// Tells the windows' Browsers that the preference changed.
class BrowserPreferencesNotifier : public QObject {
  Q_OBJECT

public:
  static BrowserPreferencesNotifier& instance();

signals:
  void consumeSketchesChanged(bool on);
  // The Activate radio button's or the Show eye's place changed
  // (mitcad#2223); both are read again.
  void controlPlacesChanged();
  // The timeline's presentation changed (mitcad#2427): Strip or History
  // list, read again with timelinePresentation().
  void timelinePresentationChanged();
  // The rows' spacing changed (mitcad#2513), read again with
  // browserRowSpacing().
  void rowSpacingChanged();
  // The active component's highlight was turned on or off (mitcad#2618),
  // read again with browserHighlightActive().
  void highlightActiveChanged();
  // The design policy's badges were turned on or off (mitcad#4042), read
  // again with browserShowDesignPolicy().
  void showDesignPolicyChanged();
  // The sketch buttons were turned on or off, or their click changed
  // (mitcad#3199), or their Show eyes were turned on or off (mitcad#7398):
  // all read again with browserSketchButtons(), browserSketchButtonClick()
  // and browserSketchButtonEyes().
  void sketchButtonsChanged();
  // Edit in Place from a linked component's row was turned on or off
  // (mitcad#3617), read again with browserLinkedRowEditInPlace().
  void linkedRowEditChanged();
  // The History list rows' spacing changed (mitcad#4121), read again with
  // historyRowSpacing().
  void historyRowSpacingChanged();
  // Where a sketch's work steps show changed (mitcad#5214), read again
  // with sketchStepsPlace().
  void sketchStepsPlaceChanged();
  // The Timeline strip's drag-out by its edge was turned on or off
  // (mitcad#6989), read again with timelineDragOut().
  void timelineDragOutChanged();
};

} // namespace mitcad
