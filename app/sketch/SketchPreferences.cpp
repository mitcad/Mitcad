// SPDX-License-Identifier: MIT
#include "SketchPreferences.hpp"

#include <QSettings>
#include <QString>

#include <algorithm>
#include <optional>
#include <string>

#include "SketchFieldStyle.hpp" // kMinValueFieldCharacters (mitcad#5161)
#include "mitcad_bridge/lib.h"

namespace mitcad::sketch {

namespace {

const char* const kSetting = "sketch/scaleToFirstDimension";

} // namespace

bool scaleToFirstDimension() {
  const QSettings settings;
  if (settings.contains(QLatin1String(kSetting))) {
    return settings.value(QLatin1String(kSetting)).toBool();
  }
  return qgetenv("MITCAD_SKETCH_FIRST_DIMENSION_SCALE").trimmed() != "0";
}

void saveScaleToFirstDimension(bool on) { QSettings().setValue(QLatin1String(kSetting), on); }

void resetScaleToFirstDimension() { QSettings().remove(QLatin1String(kSetting)); }

QJsonObject withFirstDimensionScale(const QJsonObject& command) {
  if (command.value(QStringLiteral("cmd")).toString() != QStringLiteral("sketch.add_dimension") ||
      !scaleToFirstDimension()) {
    return command;
  }
  QJsonObject asked = command;
  asked.insert(QStringLiteral("scale_sketch"), true);
  return asked;
}

// Click adds to the selection in sketches (mitcad#1403).
namespace {

const char* const kClickAddsSetting = "sketch/clickAddsToSelection";

} // namespace

bool clickAddsToSelection() { return QSettings().value(QLatin1String(kClickAddsSetting), false).toBool(); }

void saveClickAddsToSelection(bool on) { QSettings().setValue(QLatin1String(kClickAddsSetting), on); }

// Esc leaves an unchanged sketch (mitcad#1623).
namespace {

const char* const kEscLeavesSetting = "sketch/escLeavesUnchangedSketch";

} // namespace

bool escLeavesUnchangedSketch() { return QSettings().value(QLatin1String(kEscLeavesSetting), false).toBool(); }

void saveEscLeavesUnchangedSketch(bool on) { QSettings().setValue(QLatin1String(kEscLeavesSetting), on); }

// Show profiles when a sketch opens (mitcad#1670).
namespace {

const char* const kShowProfilesSetting = "sketch/showProfilesOnOpen";

} // namespace

bool showProfilesOnOpen() { return QSettings().value(QLatin1String(kShowProfilesSetting), true).toBool(); }

void saveShowProfilesOnOpen(bool on) { QSettings().setValue(QLatin1String(kShowProfilesSetting), on); }

// Project the face's edges into a sketch on a face (mitcad#2051).
namespace {

const char* const kProjectFaceSetting = "sketch/projectFaceOnCreate";

} // namespace

bool projectFaceOnCreate() {
  const QSettings settings;
  if (settings.contains(QLatin1String(kProjectFaceSetting))) {
    return settings.value(QLatin1String(kProjectFaceSetting)).toBool();
  }
  return qgetenv("MITCAD_SKETCH_PROJECT_FACE").trimmed() != "0";
}

// Saved or reset here, by Preferences or by Project's panel (mitcad#4700):
// the other one shows it (SketchPreferenceNotifier::projectFaceChanged).
void saveProjectFaceOnCreate(bool on) {
  const bool before = projectFaceOnCreate();
  QSettings().setValue(QLatin1String(kProjectFaceSetting), on);
  if (on != before) {
    emit SketchPreferenceNotifier::instance().projectFaceChanged(on);
  }
}

void resetProjectFaceOnCreate() {
  const bool before = projectFaceOnCreate();
  QSettings().remove(QLatin1String(kProjectFaceSetting));
  const bool after = projectFaceOnCreate();
  if (after != before) {
    emit SketchPreferenceNotifier::instance().projectFaceChanged(after);
  }
}

// Hide a sketch when a feature uses it (mitcad#2393, mitcad#3414; the
// setting itself in UsedSketchHiding.cpp).
void saveUsedSketchHiding(UsedSketchHiding choice) {
  storeUsedSketchHiding(choice);
  applyUsedSketchHiding();
}

void applyUsedSketchHiding() {
  const std::string id = usedSketchHidingId(usedSketchHiding()).toStdString();
  ::mitcad::set_used_sketch_hiding(id);
}

// Apply Fit on sketch edit (mitcad#3214) and creation (mitcad#8197), and
// their zoom.
namespace {

const char* const kFitOnEditSetting = "sketch/fitOnEdit";
const char* const kFitOnCreateSetting = "sketch/fitOnCreate";
const char* const kFitZoomSetting = "sketch/fitZoom";

} // namespace

bool fitOnEdit() { return QSettings().value(QLatin1String(kFitOnEditSetting), false).toBool(); }

void saveFitOnEdit(bool on) { QSettings().setValue(QLatin1String(kFitOnEditSetting), on); }

bool fitOnCreate() { return QSettings().value(QLatin1String(kFitOnCreateSetting), false).toBool(); }

void saveFitOnCreate(bool on) { QSettings().setValue(QLatin1String(kFitOnCreateSetting), on); }

int fitZoom() {
  bool ok = false;
  const int percent = QSettings().value(QLatin1String(kFitZoomSetting), kDefaultFitZoom).toInt(&ok);
  return ok ? std::clamp(percent, kMinFitZoom, kMaxFitZoom) : kDefaultFitZoom;
}

void saveFitZoom(int percent) {
  QSettings().setValue(QLatin1String(kFitZoomSetting), std::clamp(percent, kMinFitZoom, kMaxFitZoom));
}

// Look at the sketch plane when a sketch opens (mitcad#5163).
namespace {

const char* const kLookAtOnOpenSetting = "sketch/lookAtOnOpen";

} // namespace

bool lookAtOnOpen() { return QSettings().value(QLatin1String(kLookAtOnOpenSetting), true).toBool(); }

void saveLookAtOnOpen(bool on) { QSettings().setValue(QLatin1String(kLookAtOnOpenSetting), on); }

void resetLookAtOnOpen() { QSettings().remove(QLatin1String(kLookAtOnOpenSetting)); }

// Circle and arc dimensions (mitcad#3213).
namespace {

const char* const kCircleDimensionSetting = "sketch/circleDimension";

} // namespace

QString circleDimensionId(CircleDimension choice) {
  switch (choice) {
  case CircleDimension::Radius:
    return QStringLiteral("radius");
  case CircleDimension::Diameter:
    return QStringLiteral("diameter");
  case CircleDimension::Auto:
    break;
  }
  return QStringLiteral("auto");
}

CircleDimension circleDimensionOf(const QString& id) {
  if (id == QStringLiteral("radius")) {
    return CircleDimension::Radius;
  }
  if (id == QStringLiteral("diameter")) {
    return CircleDimension::Diameter;
  }
  return CircleDimension::Auto;
}

CircleDimension circleDimension() {
  return circleDimensionOf(QSettings().value(QLatin1String(kCircleDimensionSetting)).toString());
}

void saveCircleDimension(CircleDimension choice) {
  QSettings().setValue(QLatin1String(kCircleDimensionSetting), circleDimensionId(choice));
}

// Fade bodies (mitcad#3236).
namespace {

const char* const kFadeBodiesSetting = "sketch/fadeBodies";

} // namespace

int fadeBodiesPercent() {
  bool ok = false;
  const int percent = QSettings().value(QLatin1String(kFadeBodiesSetting), kDefaultFadeBodies).toInt(&ok);
  return ok ? std::clamp(percent, kMinFadeBodies, kMaxFadeBodies) : kDefaultFadeBodies;
}

void saveFadeBodiesPercent(int percent) {
  const int clamped = std::clamp(percent, kMinFadeBodies, kMaxFadeBodies);
  if (clamped == fadeBodiesPercent()) {
    return;
  }
  QSettings().setValue(QLatin1String(kFadeBodiesSetting), clamped);
  emit SketchFadeNotifier::instance().changed();
}

SketchFadeNotifier& SketchFadeNotifier::instance() {
  static SketchFadeNotifier notifier;
  return notifier;
}

} // namespace mitcad::sketch

// Show viewport size (mitcad#3234).
namespace mitcad::sketch {

namespace {

const char* const kShowViewportSizeSetting = "sketch/showViewportSize";

} // namespace

bool showViewportSize() { return QSettings().value(QLatin1String(kShowViewportSizeSetting), false).toBool(); }

void saveShowViewportSize(bool on) {
  const bool before = showViewportSize();
  QSettings().setValue(QLatin1String(kShowViewportSizeSetting), on);
  if (on != before) {
    emit SketchPreferenceNotifier::instance().viewportSizeChanged(on);
  }
}

SketchPreferenceNotifier& SketchPreferenceNotifier::instance() {
  static SketchPreferenceNotifier notifier;
  return notifier;
}

} // namespace mitcad::sketch

// Hide planes while sketching (mitcad#3315).
namespace mitcad::sketch {

namespace {

const char* const kHidePlanesSetting = "sketch/hidePlanesWhileSketching";

} // namespace

bool hidePlanesWhileSketching() { return QSettings().value(QLatin1String(kHidePlanesSetting), true).toBool(); }

void saveHidePlanesWhileSketching(bool on) {
  const bool before = hidePlanesWhileSketching();
  QSettings().setValue(QLatin1String(kHidePlanesSetting), on);
  if (on != before) {
    emit SketchPreferenceNotifier::instance().hidePlanesChanged(on);
  }
}

void resetHidePlanesWhileSketching() {
  const bool before = hidePlanesWhileSketching();
  QSettings().remove(QLatin1String(kHidePlanesSetting));
  const bool after = hidePlanesWhileSketching();
  if (after != before) {
    emit SketchPreferenceNotifier::instance().hidePlanesChanged(after);
  }
}

} // namespace mitcad::sketch

// Show sketch points (mitcad#3625).
namespace mitcad::sketch {

namespace {

const char* const kShowSketchPointsSetting = "sketch/showSketchPoints";

// The palette's Show points since the start, when it was changed: for the
// session only, in every document window.
std::optional<bool>& sessionPoints() {
  static std::optional<bool> points;
  return points;
}

} // namespace

bool showSketchPoints() { return QSettings().value(QLatin1String(kShowSketchPointsSetting), false).toBool(); }

void saveShowSketchPoints(bool on) {
  const bool before = showSketchPoints();
  QSettings().setValue(QLatin1String(kShowSketchPointsSetting), on);
  if (on != before) {
    followShowSketchPoints();
  }
}

void followShowSketchPoints() {
  sessionPoints().reset();
  emit SketchPreferenceNotifier::instance().sketchPointsChanged(showSketchPoints());
}

bool sessionShowPoints() { return sessionPoints().value_or(showSketchPoints()); }

void setSessionShowPoints(bool on) { sessionPoints() = on; }

} // namespace mitcad::sketch

// Show center points (mitcad#4705).
namespace mitcad::sketch {

namespace {

const char* const kShowCenterPointsSetting = "sketch/showCenterPoints";

} // namespace

bool showCenterPoints() { return QSettings().value(QLatin1String(kShowCenterPointsSetting), true).toBool(); }

void saveShowCenterPoints(bool on) {
  const bool before = showCenterPoints();
  QSettings().setValue(QLatin1String(kShowCenterPointsSetting), on);
  if (on != before) {
    emit SketchPreferenceNotifier::instance().centerPointsChanged(on);
  }
}

} // namespace mitcad::sketch

// Show Autoselect after sketching (mitcad#3797).
namespace mitcad::sketch {

namespace {

const char* const kShowAutoselectSetting = "sketch/showAutoselectAfterSketching";

} // namespace

bool showAutoselectAfterSketching() {
  return QSettings().value(QLatin1String(kShowAutoselectSetting), true).toBool();
}

void saveShowAutoselectAfterSketching(bool on) {
  const bool before = showAutoselectAfterSketching();
  QSettings().setValue(QLatin1String(kShowAutoselectSetting), on);
  if (on != before) {
    emit SketchPreferenceNotifier::instance().autoselectChanged(on);
  }
}

// Link projected geometry by default (mitcad#3836).
namespace {

const char* const kLinkProjectedSetting = "sketch/linkProjectedGeometry";

} // namespace

bool linkProjectionsByDefault() { return QSettings().value(QLatin1String(kLinkProjectedSetting), true).toBool(); }

void saveLinkProjectionsByDefault(bool on) { QSettings().setValue(QLatin1String(kLinkProjectedSetting), on); }

// Show axes (mitcad#4352), saved since mitcad#4630.
namespace {

const char* const kShowAxesSetting = "sketch/showAxes";

} // namespace

bool showSketchAxes() { return QSettings().value(QLatin1String(kShowAxesSetting), true).toBool(); }

void saveShowSketchAxes(bool on) { QSettings().setValue(QLatin1String(kShowAxesSetting), on); }

// Show dimensions and Show constraints (mitcad#5365).
namespace {

const char* const kShowDimensionsSetting = "sketch/showDimensions";
const char* const kShowConstraintsSetting = "sketch/showConstraints";

} // namespace

bool showSketchDimensions() { return QSettings().value(QLatin1String(kShowDimensionsSetting), true).toBool(); }

void saveShowSketchDimensions(bool on) { QSettings().setValue(QLatin1String(kShowDimensionsSetting), on); }

bool showSketchConstraints() { return QSettings().value(QLatin1String(kShowConstraintsSetting), true).toBool(); }

void saveShowSketchConstraints(bool on) { QSettings().setValue(QLatin1String(kShowConstraintsSetting), on); }

// Show open ends (mitcad#5753), saved since mitcad#6296.
namespace {

const char* const kShowOpenEndsSetting = "sketch/showOpenEnds";

} // namespace

bool showSketchOpenEnds() { return QSettings().value(QLatin1String(kShowOpenEndsSetting), false).toBool(); }

void saveShowSketchOpenEnds(bool on) { QSettings().setValue(QLatin1String(kShowOpenEndsSetting), on); }

} // namespace mitcad::sketch

// Keep the selection after a constraint (mitcad#4537; the setting itself
// in KeepSelection.cpp).
namespace mitcad::sketch {

void saveKeepSelectionAfterConstraint(bool on) {
  if (storeKeepSelectionAfterConstraint(on)) {
    emit SketchPreferenceNotifier::instance().keepSelectionChanged(on);
  }
}

} // namespace mitcad::sketch

// Project's Geometry Type (mitcad#4700, GitHub mitcad/Mitcad#1618).
namespace mitcad::sketch {

namespace {

const char* const kProjectGeometryTypeSetting = "sketch/projectGeometryType";

} // namespace

bool projectAsConstruction() {
  return QSettings().value(QLatin1String(kProjectGeometryTypeSetting)).toString() == QStringLiteral("construction");
}

void saveProjectAsConstruction(bool on) {
  QSettings().setValue(QLatin1String(kProjectGeometryTypeSetting),
                       on ? QStringLiteral("construction") : QStringLiteral("normal"));
}

// Pause alignment hints with (mitcad#4771).
namespace {

const char* const kHintPauseKeySetting = "sketch/alignmentHintsPauseKey";

} // namespace

QString hintPauseKeyId(HintPauseKey choice) {
  switch (choice) {
  case HintPauseKey::Alt:
    return QStringLiteral("alt");
  case HintPauseKey::Shift:
    return QStringLiteral("shift");
  case HintPauseKey::AltOrShift:
    break;
  }
  return QStringLiteral("alt-or-shift");
}

HintPauseKey hintPauseKeyOf(const QString& id) {
  if (id == QStringLiteral("alt")) {
    return HintPauseKey::Alt;
  }
  if (id == QStringLiteral("shift")) {
    return HintPauseKey::Shift;
  }
  return HintPauseKey::AltOrShift;
}

HintPauseKey hintPauseKey() {
  return hintPauseKeyOf(QSettings().value(QLatin1String(kHintPauseKeySetting)).toString());
}

void saveHintPauseKey(HintPauseKey choice) {
  QSettings().setValue(QLatin1String(kHintPauseKeySetting), hintPauseKeyId(choice));
}

Qt::KeyboardModifiers hintPauseKeys(HintPauseKey choice) {
  switch (choice) {
  case HintPauseKey::Alt:
    return Qt::AltModifier;
  case HintPauseKey::Shift:
    return Qt::ShiftModifier;
  case HintPauseKey::AltOrShift:
    break;
  }
  return Qt::AltModifier | Qt::ShiftModifier;
}

bool pausesAlignmentHints(Qt::KeyboardModifiers modifiers) {
  // Without either key nothing is read: the hover's moves stay cheap.
  if ((modifiers & (Qt::AltModifier | Qt::ShiftModifier)) == Qt::NoModifier) {
    return false;
  }
  return (modifiers & hintPauseKeys(hintPauseKey())) != Qt::NoModifier;
}

} // namespace mitcad::sketch

// Dark value fields on a dark view (mitcad#5162).
namespace mitcad::sketch {

namespace {

const char* const kDarkValueFieldsSetting = "sketch/darkValueFields";

} // namespace

bool darkValueFields() { return QSettings().value(QLatin1String(kDarkValueFieldsSetting), false).toBool(); }

void saveDarkValueFields(bool on) {
  const bool before = darkValueFields();
  QSettings().setValue(QLatin1String(kDarkValueFieldsSetting), on);
  if (on != before) {
    emit SketchPreferenceNotifier::instance().darkValueFieldsChanged(on);
  }
}

} // namespace mitcad::sketch

// Value field width (mitcad#5161).
namespace mitcad::sketch {

namespace {

const char* const kValueFieldCharactersSetting = "sketch/valueFieldCharacters";

} // namespace

int valueFieldCharacters() {
  bool ok = false;
  const int characters = QSettings().value(QLatin1String(kValueFieldCharactersSetting)).toInt(&ok);
  return ok && characters > 0 ? std::max(characters, kMinValueFieldCharacters) : 0;
}

void saveValueFieldCharacters(int characters, int defaultCharacters) {
  if (characters >= defaultCharacters) {
    resetValueFieldCharacters();
    return;
  }
  QSettings().setValue(QLatin1String(kValueFieldCharactersSetting), std::max(characters, kMinValueFieldCharacters));
}

void resetValueFieldCharacters() { QSettings().remove(QLatin1String(kValueFieldCharactersSetting)); }

} // namespace mitcad::sketch

// Snap to alignment guides (mitcad#5755).
namespace mitcad::sketch {

namespace {

const char* const kSnapToAlignmentGuidesSetting = "sketch/snapToAlignmentGuides";

} // namespace

bool snapToAlignmentGuides() { return QSettings().value(QLatin1String(kSnapToAlignmentGuidesSetting), true).toBool(); }

void saveSnapToAlignmentGuides(bool on) { QSettings().setValue(QLatin1String(kSnapToAlignmentGuidesSetting), on); }

} // namespace mitcad::sketch

// Hide construction geometry of finished sketches (mitcad#5841; the setting
// itself in FinishedConstruction.cpp).
namespace mitcad::sketch {

void saveHideFinishedConstruction(bool on) {
  const bool before = hideFinishedConstruction();
  storeHideFinishedConstruction(on);
  if (on != before) {
    emit SketchPreferenceNotifier::instance().finishedConstructionChanged(on);
  }
}

} // namespace mitcad::sketch

// Dimension text (mitcad#231, mitcad#5804).
namespace mitcad::sketch {

namespace {

const char* const kDimensionTextSetting = "sketch/dimensionText";

} // namespace

QString dimensionTextId(DimensionTextChoice choice) {
  switch (choice) {
  case DimensionTextChoice::Name:
    return QStringLiteral("name");
  case DimensionTextChoice::NameValue:
    return QStringLiteral("name_value");
  case DimensionTextChoice::Value:
    break;
  }
  return QStringLiteral("value");
}

DimensionTextChoice dimensionTextOf(const QString& id) {
  if (id == QStringLiteral("name")) {
    return DimensionTextChoice::Name;
  }
  if (id == QStringLiteral("name_value")) {
    return DimensionTextChoice::NameValue;
  }
  return DimensionTextChoice::Value;
}

DimensionTextChoice dimensionText() {
  return dimensionTextOf(QSettings().value(QLatin1String(kDimensionTextSetting)).toString());
}

void saveDimensionText(DimensionTextChoice choice) {
  const DimensionTextChoice before = dimensionText();
  QSettings().setValue(QLatin1String(kDimensionTextSetting), dimensionTextId(choice));
  if (choice != before) {
    emit SketchPreferenceNotifier::instance().dimensionTextChanged();
  }
}

} // namespace mitcad::sketch

// Project body references as construction (mitcad#5897; the setting itself
// in BodyReferenceConstruction.cpp).
namespace mitcad::sketch {

void saveProjectBodyReferencesAsConstruction(bool on) {
  if (storeProjectBodyReferencesAsConstruction(on)) {
    emit SketchPreferenceNotifier::instance().bodyReferenceConstructionChanged(on);
  }
}

} // namespace mitcad::sketch
