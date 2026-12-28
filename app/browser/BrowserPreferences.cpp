// SPDX-License-Identifier: MIT
#include "BrowserPreferences.hpp"

#include <QLatin1String>
#include <QSettings>

namespace mitcad {

namespace {

const char* const kConsumeSketchesSetting = "browser/consumeSketches";
const char* const kActivatePlaceSetting = "browser/activateButtonPlace";
const char* const kEyePlaceSetting = "browser/showEyePlace";

BrowserControlPlace savedPlace(const char* key) {
  return browserControlPlaceFromId(QSettings().value(QLatin1String(key)).toString());
}

void savePlace(const char* key, BrowserControlPlace place) {
  const bool same = QSettings().contains(QLatin1String(key)) && savedPlace(key) == place;
  if (same) {
    return;
  }
  const bool changed = savedPlace(key) != place;
  QSettings().setValue(QLatin1String(key), browserControlPlaceId(place));
  if (changed) {
    emit BrowserPreferencesNotifier::instance().controlPlacesChanged();
  }
}

} // namespace

bool browserConsumeSketches() {
  return QSettings().value(QLatin1String(kConsumeSketchesSetting), false).toBool();
}

void setBrowserConsumeSketches(bool on) {
  if (on == browserConsumeSketches()) {
    return;
  }
  QSettings().setValue(QLatin1String(kConsumeSketchesSetting), on);
  emit BrowserPreferencesNotifier::instance().consumeSketchesChanged(on);
}

QString browserControlPlaceId(BrowserControlPlace place) {
  return place == BrowserControlPlace::Right ? QStringLiteral("right") : QStringLiteral("classic");
}

BrowserControlPlace browserControlPlaceFromId(const QString& id) {
  return id == QLatin1String("right") ? BrowserControlPlace::Right : BrowserControlPlace::Classic;
}

BrowserControlPlace browserActivatePlace() { return savedPlace(kActivatePlaceSetting); }

BrowserControlPlace browserEyePlace() { return savedPlace(kEyePlaceSetting); }

void setBrowserActivatePlace(BrowserControlPlace place) { savePlace(kActivatePlaceSetting, place); }

void setBrowserEyePlace(BrowserControlPlace place) { savePlace(kEyePlaceSetting, place); }

// The timeline's presentation (mitcad#2427).
namespace {
const char* const kTimelinePresentationSetting = "timeline/presentation";
} // namespace

QString timelinePresentationId(TimelinePresentation presentation) {
  return presentation == TimelinePresentation::HistoryList ? QStringLiteral("list") : QStringLiteral("strip");
}

TimelinePresentation timelinePresentationFromId(const QString& id) {
  return id == QLatin1String("list") ? TimelinePresentation::HistoryList : TimelinePresentation::Strip;
}

TimelinePresentation timelinePresentation() {
  return timelinePresentationFromId(QSettings().value(QLatin1String(kTimelinePresentationSetting)).toString());
}

void setTimelinePresentation(TimelinePresentation presentation) {
  const QString key = QLatin1String(kTimelinePresentationSetting);
  if (QSettings().contains(key) && timelinePresentation() == presentation) {
    return;
  }
  const bool changed = timelinePresentation() != presentation;
  QSettings().setValue(key, timelinePresentationId(presentation));
  if (changed) {
    emit BrowserPreferencesNotifier::instance().timelinePresentationChanged();
  }
}

// The Browser rows' spacing (mitcad#2513).
namespace {
const char* const kRowSpacingSetting = "browser/rowSpacing";
} // namespace

QString browserRowSpacingId(BrowserRowSpacing spacing) {
  switch (spacing) {
  case BrowserRowSpacing::Compact:
    return QStringLiteral("compact");
  case BrowserRowSpacing::Comfortable:
    return QStringLiteral("comfortable");
  case BrowserRowSpacing::Standard:
    break;
  }
  return QStringLiteral("standard");
}

BrowserRowSpacing browserRowSpacingFromId(const QString& id) {
  if (id == QLatin1String("compact")) {
    return BrowserRowSpacing::Compact;
  }
  if (id == QLatin1String("comfortable")) {
    return BrowserRowSpacing::Comfortable;
  }
  return BrowserRowSpacing::Standard;
}

BrowserRowSpacing browserRowSpacing() {
  return browserRowSpacingFromId(QSettings().value(QLatin1String(kRowSpacingSetting)).toString());
}

void setBrowserRowSpacing(BrowserRowSpacing spacing) {
  const QString key = QLatin1String(kRowSpacingSetting);
  if (QSettings().contains(key) && browserRowSpacing() == spacing) {
    return;
  }
  const bool changed = browserRowSpacing() != spacing;
  QSettings().setValue(key, browserRowSpacingId(spacing));
  if (changed) {
    emit BrowserPreferencesNotifier::instance().rowSpacingChanged();
  }
}

// The active component's highlight (mitcad#2618).
namespace {
const char* const kHighlightActiveSetting = "browser/highlightActiveComponent";
} // namespace

bool browserHighlightActive() {
  return QSettings().value(QLatin1String(kHighlightActiveSetting), false).toBool();
}

void setBrowserHighlightActive(bool on) {
  const QString key = QLatin1String(kHighlightActiveSetting);
  if (QSettings().contains(key) && browserHighlightActive() == on) {
    return;
  }
  const bool changed = browserHighlightActive() != on;
  QSettings().setValue(key, on);
  if (changed) {
    emit BrowserPreferencesNotifier::instance().highlightActiveChanged();
  }
}

// The design policy's badges (mitcad#4042).
namespace {
const char* const kShowDesignPolicySetting = "browser/showDesignPolicy";
} // namespace

bool browserShowDesignPolicy() {
  return QSettings().value(QLatin1String(kShowDesignPolicySetting), false).toBool();
}

void setBrowserShowDesignPolicy(bool on) {
  const QString key = QLatin1String(kShowDesignPolicySetting);
  if (QSettings().contains(key) && browserShowDesignPolicy() == on) {
    return;
  }
  const bool changed = browserShowDesignPolicy() != on;
  QSettings().setValue(key, on);
  if (changed) {
    emit BrowserPreferencesNotifier::instance().showDesignPolicyChanged();
  }
}

// The sketch buttons on feature rows (mitcad#3199).
namespace {
const char* const kSketchButtonsSetting = "browser/sketchButtons";
const char* const kSketchButtonClickSetting = "browser/sketchButtonClick";
const char* const kSketchButtonEyesSetting = "browser/sketchButtonEyes"; // mitcad#7398
} // namespace

bool browserSketchButtons() {
  return QSettings().value(QLatin1String(kSketchButtonsSetting), false).toBool();
}

void setBrowserSketchButtons(bool on) {
  const QString key = QLatin1String(kSketchButtonsSetting);
  if (QSettings().contains(key) && browserSketchButtons() == on) {
    return;
  }
  const bool changed = browserSketchButtons() != on;
  QSettings().setValue(key, on);
  if (changed) {
    emit BrowserPreferencesNotifier::instance().sketchButtonsChanged();
  }
}

QString sketchButtonClickId(SketchButtonClick click) {
  return click == SketchButtonClick::Single ? QStringLiteral("single") : QStringLiteral("double");
}

SketchButtonClick sketchButtonClickFromId(const QString& id) {
  return id == QLatin1String("single") ? SketchButtonClick::Single : SketchButtonClick::Double;
}

SketchButtonClick browserSketchButtonClick() {
  return sketchButtonClickFromId(QSettings().value(QLatin1String(kSketchButtonClickSetting)).toString());
}

void setBrowserSketchButtonClick(SketchButtonClick click) {
  const QString key = QLatin1String(kSketchButtonClickSetting);
  if (QSettings().contains(key) && browserSketchButtonClick() == click) {
    return;
  }
  const bool changed = browserSketchButtonClick() != click;
  QSettings().setValue(key, sketchButtonClickId(click));
  if (changed) {
    emit BrowserPreferencesNotifier::instance().sketchButtonsChanged();
  }
}

bool browserSketchButtonEyes() {
  return QSettings().value(QLatin1String(kSketchButtonEyesSetting), false).toBool();
}

void setBrowserSketchButtonEyes(bool on) {
  const QString key = QLatin1String(kSketchButtonEyesSetting);
  if (QSettings().contains(key) && browserSketchButtonEyes() == on) {
    return;
  }
  const bool changed = browserSketchButtonEyes() != on;
  QSettings().setValue(key, on);
  if (changed) {
    emit BrowserPreferencesNotifier::instance().sketchButtonsChanged();
  }
}

// Edit in Place from a linked component's row (mitcad#3617).
namespace {
const char* const kLinkedRowEditSetting = "browser/linkedRowEditInPlace";
} // namespace

bool browserLinkedRowEditInPlace() { return QSettings().value(QLatin1String(kLinkedRowEditSetting), false).toBool(); }

void setBrowserLinkedRowEditInPlace(bool on) {
  const QString key = QLatin1String(kLinkedRowEditSetting);
  if (QSettings().contains(key) && browserLinkedRowEditInPlace() == on) {
    return;
  }
  const bool changed = browserLinkedRowEditInPlace() != on;
  QSettings().setValue(key, on);
  if (changed) {
    emit BrowserPreferencesNotifier::instance().linkedRowEditChanged();
  }
}

// The Browser's folds when the active component changes (mitcad#3417).
namespace {
const char* const kComponentActivationActionSetting = "browser/componentActivationAction";
} // namespace

QString componentActivationActionId(ComponentActivationAction action) {
  switch (action) {
  case ComponentActivationAction::CollapsePreviousCollapseTarget:
    return QStringLiteral("collapse-previous-collapse-target");
  case ComponentActivationAction::CollapsePreviousExpandTarget:
    return QStringLiteral("collapse-previous-expand-target");
  case ComponentActivationAction::CollapseTarget:
    return QStringLiteral("collapse-target");
  case ComponentActivationAction::ExpandTarget:
    return QStringLiteral("expand-target");
  case ComponentActivationAction::None:
    break;
  }
  return QStringLiteral("none");
}

ComponentActivationAction componentActivationActionFromId(const QString& id) {
  for (const ComponentActivationAction action :
       {ComponentActivationAction::CollapsePreviousCollapseTarget, ComponentActivationAction::CollapsePreviousExpandTarget,
        ComponentActivationAction::CollapseTarget, ComponentActivationAction::ExpandTarget}) {
    if (id == componentActivationActionId(action)) {
      return action;
    }
  }
  return ComponentActivationAction::None;
}

ComponentActivationAction componentActivationAction() {
  return componentActivationActionFromId(
      QSettings().value(QLatin1String(kComponentActivationActionSetting)).toString());
}

bool setComponentActivationAction(ComponentActivationAction action) {
  const QString key = QLatin1String(kComponentActivationActionSetting);
  if (QSettings().contains(key) && componentActivationAction() == action) {
    return false;
  }
  const bool changed = componentActivationAction() != action;
  QSettings().setValue(key, componentActivationActionId(action));
  return changed;
}

// The History list rows' spacing (mitcad#4121).
namespace {
const char* const kHistoryRowSpacingSetting = "timeline/historyRowSpacing";
} // namespace

BrowserRowSpacing historyRowSpacing() {
  return browserRowSpacingFromId(QSettings().value(QLatin1String(kHistoryRowSpacingSetting)).toString());
}

void setHistoryRowSpacing(BrowserRowSpacing spacing) {
  const QString key = QLatin1String(kHistoryRowSpacingSetting);
  if (QSettings().contains(key) && historyRowSpacing() == spacing) {
    return;
  }
  const bool changed = historyRowSpacing() != spacing;
  QSettings().setValue(key, browserRowSpacingId(spacing));
  if (changed) {
    emit BrowserPreferencesNotifier::instance().historyRowSpacingChanged();
  }
}

// Where a sketch's work steps show (mitcad#5214).
namespace {
const char* const kSketchStepsSetting = "timeline/sketchSteps";
} // namespace

QString sketchStepsPlaceId(SketchStepsPlace place) {
  return place == SketchStepsPlace::Above ? QStringLiteral("above") : QStringLiteral("in-place");
}

SketchStepsPlace sketchStepsPlaceFromId(const QString& id) {
  return id == QLatin1String("above") ? SketchStepsPlace::Above : SketchStepsPlace::InPlace;
}

SketchStepsPlace sketchStepsPlace() {
  return sketchStepsPlaceFromId(QSettings().value(QLatin1String(kSketchStepsSetting)).toString());
}

void setSketchStepsPlace(SketchStepsPlace place) {
  const QString key = QLatin1String(kSketchStepsSetting);
  if (QSettings().contains(key) && sketchStepsPlace() == place) {
    return;
  }
  const bool changed = sketchStepsPlace() != place;
  QSettings().setValue(key, sketchStepsPlaceId(place));
  if (changed) {
    emit BrowserPreferencesNotifier::instance().sketchStepsPlaceChanged();
  }
}

// The Timeline strip dragged out by its edge (mitcad#6989).
namespace {
const char* const kTimelineDragOutSetting = "floating/timelineDragOut";
} // namespace

bool timelineDragOut() { return QSettings().value(QLatin1String(kTimelineDragOutSetting), true).toBool(); }

void setTimelineDragOut(bool on) {
  const QString key = QLatin1String(kTimelineDragOutSetting);
  if (QSettings().contains(key) && timelineDragOut() == on) {
    return;
  }
  const bool changed = timelineDragOut() != on;
  QSettings().setValue(key, on);
  if (changed) {
    emit BrowserPreferencesNotifier::instance().timelineDragOutChanged();
  }
}

BrowserPreferencesNotifier& BrowserPreferencesNotifier::instance() {
  static BrowserPreferencesNotifier notifier;
  return notifier;
}

} // namespace mitcad
