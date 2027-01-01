// SPDX-License-Identifier: MIT
#include "SettingLocks.hpp"

#include <QLabel>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

namespace mitcad {
namespace {

// A synced setting and its control in Preferences by its object name. A
// name ending in `*` stands for every control whose name starts so; a key
// ending in `/` or `*` for every setting that starts so. A setting with
// several controls has a row for each. A core test
// (core/cloud/src/tests/settings_catalogue.rs) fails when a synced setting
// is neither here nor in kElsewhere.
struct LockedControl {
  const char* key;
  const char* control;
};
constexpr LockedControl kControls[] = {
    {"view/navigationScheme", "navigationScheme"},
    {"view/navigationPreset", "navigationScheme"},
    {"view/navigation", "navigationScheme"},
    {"view/navigationBindings", "navigationBindings"},
    {"view/zoomToCursor", "navigationZoomToCursor"},
    {"view/reverseZoom", "preferencesReverseZoom"},
    {"view/constrainedOrbit", "navigationOrbitStyle"},
    {"view/orbitStyle", "navigationOrbitStyle"},
    {"view/animate", "navigationAnimate"},
    {"view/orbitSpeed", "navigationOrbitSpeed*"},
    {"view/panSpeed", "navigationPanSpeed*"},
    {"view/zoomSpeed", "navigationZoomSpeed*"},
    {"view/trackpadSpeed", "navigationTrackpadSpeed*"},
    {"view/reversePanHorizontal", "navigationReversePanHorizontal"},
    {"view/reversePanVertical", "navigationReversePanVertical"},
    {"view/reverseScrollOrbit", "navigationReverseScrollOrbit"},
    {"view/orbitCenter", "navigationOrbitCenter"},
    {"view/turnStep", "navigationTurnStep"},
    {"view/keepZoomOnFaces", "navigationKeepZoomOnFaces"},
    {"view/turntableSpeed", "navigationTurntableSpeed"},
    {"mouseGestures/", "navigationMouseGesture*"},
    {"view/middleClickAccepts", "navigationMiddleClickAccepts"},
    {"view/orbitEdgeRoll", "navigationOrbitEdgeRoll"},
    {"view/spaceMouse", "navigationSpaceMouseOn"},
    {"view/spaceMouse*", "navigationSpaceMouse"},
    {"view/perspective", "preferencesCamera"},
    {"view/orthographicFaces", "preferencesCamera"},
    {"view/cubeProjection", "preferencesCubeProjection"},
    {"view/cubeSize", "preferencesCubeSize"},
    {"view/cubeLabelHeight", "preferencesCubeLabelHeight"},
    {"view/cubeStyle", "preferencesCubeStyle"},
    {"view/orientationCube", "preferencesOrientationCube"},
    {"view/cubePlace", "preferencesCubeResetPosition"},
    {"view/focalLength", "preferencesFocalLength*"},
    {"view/anaglyphFocalLength", "preferencesAnaglyphFocalLength*"},
    {"view/stereoDepth", "preferencesStereoDepth"},
    {"view/stereoConvergence", "preferencesStereoConvergence"},
    {"view/background", "preferencesBackground"},
    {"view/ghostInactive", "ghostInactive"},
    {"view/inactiveOpacity", "inactiveOpacity"},
    {"view/activePickPriority", "activePickPriority"},
    {"view/navigationBar", "navigationBar"},
    {"view/smallCircles", "preferencesSmallCircles"},
    {"view/originStyle", "originStyle"},
    {"view/originSize", "originSize"},
    {"view/originSizeMm", "originSizeMm"},
    {"view/originPlaneNames/", "originPlaneNames"},
    {"view/planeColor", "planeColor"},
    {"view/transparency", "preferencesTransparency"},
    {"view/hiddenEdgeStyle", "preferencesHiddenEdgeStyle"},
    {"view/bodyEdgeColor", "bodyEdgeColor"},
    {"view/bodyEdgeWidth", "preferencesBodyEdgeWidth"},
    {"view/bodyEdgeIgnoreAppearances", "preferencesBodyEdgeIgnoreAppearances"},
    {"view/darkShadedBrightness", "preferencesDarkBrightness"},
    {"view/lights/", "light_*"},
    {"view/clickAddsToSelection", "viewClickAddsToSelection"},
    {"view/selectionCard/", "selectionCardFields"},
    {"view/quick_snapshot_format", "preferencesQuickSnapshotFormat"},
    {"browser/consumeSketches", "browserConsumeSketches"},
    {"browser/sketchButtons", "browserSketchButtons"},
    {"browser/sketchButtonClick", "browserSketchButtonClick"},
    {"browser/sketchButtonEyes", "browserSketchButtonEyes"},
    {"browser/activateButtonPlace", "browserActivatePlace"},
    {"browser/showEyePlace", "browserEyePlace"},
    {"browser/rowSpacing", "browserRowSpacing"},
    {"browser/highlightActiveComponent", "browserHighlightActive"},
    {"browser/showDesignPolicy", "browserShowDesignPolicy"},
    {"timeline/presentation", "timelinePresentation"},
    {"timeline/historyRowSpacing", "historyRowSpacing"},
    {"timeline/sketchSteps", "sketchStepsPlace"},
    {"floating/timelineDragOut", "timelineDragOut"},
    {"appearance/theme", "preferencesTheme"},
    {"interface/language", "preferencesLanguage"},
    {"appearance/interfaceSize", "preferencesInterfaceSize"},
    {"appearance/textSize", "preferencesTextSize"},
    {"appearance/iconSize", "preferencesIconSize"},
    {"appearance/commandPanelIconSize", "preferencesPanelIconSame"},
    {"appearance/commandPanelIconSize", "preferencesPanelIconSize"},
    {"appearance/fontFamily", "preferencesFontFamily"},
    {"appearance/fontFamily", "preferencesSystemFont"},
    {"appearance/layout", "layout"},
    {"appearance/ribbonLabels", "ribbonLabels"},
    {"appearance/boostButton", "boostVisible"},
    {"appearance/discordButton", "discordVisible"},
    {"appearance/browserBackground", "browserBackground"},
    {"appearance/browserRowsShare", "browserRowsShare"},
    {"appearance/componentPalette", "componentPalette"},
    {"appearance/componentCustomColors", "componentColor*"},
    {"view/selectionColor", "selectionColor"},
    {"view/selectedLineWidth", "selectedLineWidth"},
    {"view/selectedFaceColor", "selectedFaceColor"},
    {"view/hoverColor", "hoverColor"},
    {"view/menuBar", "menuBarVisible"},
    {"view/windowMenuBar", "windowMenuBarVisible"},
    {"menus/sort", "sortMenus"},
    {"view/highContrastPointer", "highContrastPointer"},
    {"view/messageBandHints", "messageBandHints"},
    {"view/messageBandTime", "messageBandTime"},
    {"view/pointerWarnings/", "warningsAtCursor*"},
    {"view/showVersion", "showVersionInView"},
    {"view/compactView", "preferencesCompactView"},
    {"quickAccess/visible", "quickAccessVisible"},
    {"units/newDesigns", "newDesignUnits"},
    {"units/temperature", "temperatureUnit"},
    {"units/sketchLengthDecimals/", "preferencesSketchLengthDecimals"},
    {"import/geometricTolerance", "importTolerance"},
    {"autosave/enabled", "autosaveEnabled"},
    {"autosave/minutes", "autosaveMinutes"},
    {"documents/openInCurrentWindow", "openInCurrentWindow"},
    {"documents/openDesignsIn", "openDesignsIn"},
    {"documents/quitOnLastClose", "quitOnLastClose"},
    {"documents/lockDesigns", "lockDesigns"},
    {"documents/idleMinutes", "idleMinutes"},
    {"documents/newDesignSave", "newDesignSave"},
    {"documents/newDesignName", "newDesignName"},
    {"documents/followInitialFolder", "followInitialFolder"},
    {"documents/newDesignPreset", "newDesignPreset"},
    {"documents/groundFirstComponent", "groundFirstComponent"},
    {"documents/newDesignMaterial", "newDesignMaterial"},
    {"documents/startAction", "preferencesStartAction"},
    {"documents/showSplash", "preferencesShowSplash"},
    {"documents/designSwitchOrder", "designSwitchOrder"},
    {"extrude/startOperation", "preferencesExtrudeStart"},
    {"panels/defaultDistance", "preferencesDefaultDistance"},
    {"panels/ctrlHidesPreview", "ctrlHidesPreview"},
    {"panels/extrudeDropDowns", "extrudeDropDowns"},
    {"suppliers/region", "supplierRegion"},
    {"suppliers/shops", "supplierShops"},
    {"textures/allowNetwork", "texturesAllowNetwork"},
    {"sketch/scaleToFirstDimension", "scaleToFirstDimension"},
    {"sketch/clickAddsToSelection", "clickAddsToSelection"},
    {"sketch/escLeavesUnchangedSketch", "escLeavesUnchangedSketch"},
    {"sketch/showProfilesOnOpen", "showProfilesOnOpen"},
    {"sketch/projectFaceOnCreate", "projectFaceOnCreate"},
    {"sketch/hideUsedSketches", "hideUsedSketches"},
    {"sketch/fitOnEdit", "fitOnSketchEdit"},
    {"sketch/fitOnCreate", "fitOnSketchCreation"},
    {"sketch/fitZoom", "sketchFitZoom"},
    {"sketch/lookAtOnOpen", "lookAtSketchOnOpen"},
    {"sketch/circleDimension", "sketchCircleDimension"},
    {"sketch/constrainedCustomStyle", "constrainedCustomStyle"},
    {"sketch/constrainedColor", "constrainedColor"},
    {"sketch/constrainedLineWidth", "constrainedLineWidth"},
    {"sketch/fadeBodies", "sketchFadeBodies"},
    {"sketch/showViewportSize", "showViewportSize"},
    {"sketch/hidePlanesWhileSketching", "hidePlanesWhileSketching"},
    {"sketch/showSketchPoints", "showSketchPoints"},
    {"sketch/showCenterPoints", "showCenterPoints"},
    {"sketch/showAutoselectAfterSketching", "showAutoselectAfterSketching"},
    {"sketch/linkProjectedGeometry", "linkProjectedGeometry"},
    {"sketch/addConstraintsWhileDrawing", "addConstraintsWhileDrawing"},
    {"sketch/projectBodyReferencesAsConstruction", "projectBodyReferencesAsConstruction"},
    {"sketch/profileFillColor", "profileFillColor"},
    {"sketch/profileFillOpacity", "profileFillOpacity"},
    {"sketch/keepSelectionAfterConstraint", "keepSelectionAfterConstraint"},
    {"sketch/projectedLineWidth", "projectedLineWidth"},
    {"sketch/constructionColor", "constructionColor"},
    {"sketch/alignmentHintsPauseKey", "sketchHintPauseKey"},
    {"sketch/darkValueFields", "darkValueFields"},
    {"sketch/valueFieldCharacters", "sketchValueFieldCharacters"},
    {"sketch/snapToAlignmentGuides", "sketchSnapToAlignmentGuides"},
    {"sketch/hideFinishedConstruction", "hideFinishedConstruction"},
    {"sketch/angleDecimals", "preferencesSketchAngleDecimals"},
    {"sketch/trimAngleZeros", "preferencesTrimSketchAngles"},
    {"sketch/trimLengthZeros", "preferencesTrimSketchLengths"},
    {"view/sketchPenPointer", "sketchPenPointer"},
    {"view/sketchPrecisionCross", "sketchPrecisionCross"},
    {"drawing/alwaysShowCorners", "alwaysShowCorners"},
    {"drawing/cornerDotSize", "cornerDotSize"},
    {"drawing/previewViewsWhilePlacing", "drawingViewPreviews"},
    {"drafting/classicSelection", "classicDraftSelection"},
    {"drafting/background/", "draftModelBackground*"},
    {"drafting/background/", "draftPaper*"},
    {"drafting/background/", "draftWorkspaceBackground*"},
    {"assembly/jointComponent", "preferencesJointComponent"},
    {"assembly/warnNoGroundedComponent", "preferencesWarnNoGroundedComponent"},
    {"components/askActivate", "askActivateComponent"},
    {"components/warnAfterDrag", "warnAfterDrag"},
    {"browser/componentActivationAction", "preferencesComponentActivationAction"},
    {"browser/linkedRowEditInPlace", "preferencesLinkedRowEditInPlace"},
    {"assembly/jointNamesByType", "preferencesJointNamesByType"},
    {"assembly/jointNamesFollowType", "preferencesJointNamesFollowType"},
    {"assembly/motionLinkNamesByType", "preferencesMotionLinkNamesByType"},
    {"assembly/motionLinkNamesFollowType", "preferencesMotionLinkNamesFollowType"},
};

// Settings without a control in Preferences: changed in a menu, a panel or
// a window of their own. A locked one goes back to the organization's value
// at once (SettingsSync).
[[maybe_unused]] constexpr const char* kElsewhere[] = {
    "view/anaglyph",
    "view/top",
    "view/bottom",
    "view/style",
    "view/componentColors",
    "view/componentColorGrouping",
    "view/grid",
    "view/gridSpacing",
    "view/snapToGrid",
    "view/commentPins",
    "view/sketchesThroughBodies",
    "view/selectionThroughBodies",
    "view/bodyCycleStep",
    "timeline/subcomponents",
    "start/compactList",
    "start/browseView",
    "measure/show_other_unit",
    "measure/show_components",
    "curvatureComb/",
    "import/boardBomExcluded",
    "import/boardCopper",
    "import/boardHoles",
    "import/boardSilkscreen",
    "import/boardStandIns",
    "import/designsLinked",
    "import/iamPartsHistory",
    "insertMesh/convertToSolid",
    "insertMesh/moveToOrigin",
    "designPolicy/ownPresets",
    "start/showAtLaunch",
    "textures/resolution",
    "print/folderOnly",
    "print/format",
    "print/refinement",
    "print/deviation",
    "print/angle",
    "print/reuseWindow",
    "print/mergeOnePart",
    "print/advancedSettings",
    "print_analysis/",
    "hole/user_presets",
    "shortcuts/",
    "shortcuts.",
    "navigationBarPins",
    "commandLayout/user",
    "quickAccess/commands",
    "quickAccess/items",
    "quickAccess/itemsMigrated",
    "recentCommandPins",
    "recentCommandOrder",
    "sketch/projectGeometryType",
    "sketch/showAxes",
    "sketch/showConstraints",
    "sketch/showDimensions",
    "sketch/showPoints",
    "sketch/showOpenEnds",
    "sketch/curvatureComb",
    "sketch/dimensionText",
    "sketch/pointAlignment",
    "sketch3d/curvatureComb",
    "createDrawing/",
    "libraries/sources",
    "libraries/useGit",
    "dockLayout/",
    "floating/leftSplit",
    "commandPanel/dockWidth",
    "browser/cardWidth",
    "inspector/cardWidth",
    "projects/cardWidth",
    "projects/dockWidth",
    "projects/panel",
    "projects/panelTopBar",
    "projects/previews",
    "drawings/panelWidth",
    "configuration/panelCollapsed",
    "browser/cardCollapsed",
    "timeline/listCardCollapsed",
    "view/timelineHidden",
    "view/toolbarPanelHidden",
    "commandSearch/width",
};

bool covers(const QString& pattern, const QString& name) {
  if (pattern.endsWith(QLatin1Char('*'))) {
    return name.startsWith(QStringView(pattern).chopped(1));
  }
  return pattern.endsWith(QLatin1Char('/')) ? name.startsWith(pattern) : name == pattern;
}

} // namespace

bool settingLocked(const QString& key, const QStringList& locks) {
  for (const QString& lock : locks) {
    // "units/*" locks the group; a key of the table that stands for a group
    // is locked with any setting of it. "view/spaceMouse*" stands for longer
    // keys only, as in the core's catalogue: "view/spaceMouse" has a row of
    // its own (mitcad#6362).
    const bool longEnough = !key.endsWith(QLatin1Char('*')) || lock.size() >= key.size();
    if (lock.endsWith(QLatin1String("/*")) ? key.startsWith(QStringView(lock).chopped(1))
                                           : longEnough && covers(key, lock)) {
      return true;
    }
  }
  return false;
}

QStringList lockedSettingControls(const QStringList& locks) {
  QStringList controls;
  for (const LockedControl& row : kControls) {
    if (settingLocked(QLatin1String(row.key), locks)) {
      controls << QLatin1String(row.control);
    }
  }
  return controls;
}

void showSettingLocks(QWidget* page, QVBoxLayout* layout, const QStringList& locks, const QString& profile) {
  if (page == nullptr || locks.isEmpty()) {
    return;
  }
  const QStringList controls = lockedSettingControls(locks);
  int shown = 0;
  for (QWidget* widget : page->findChildren<QWidget*>()) {
    const QString name = widget->objectName();
    bool locked = false;
    for (const QString& control : controls) {
      locked = locked || (!name.isEmpty() && covers(control, name));
    }
    if (locked) {
      widget->setEnabled(false);
      widget->setToolTip(QObject::tr("Set by the organization's profile “%1”").arg(profile));
      ++shown;
      qInfo().noquote() << QStringLiteral("Preferences: %1 locked by the organization's profile").arg(name);
    }
  }
  if (shown == 0 || layout == nullptr) {
    return;
  }
  auto* note = new QLabel;
  note->setObjectName(QStringLiteral("preferencesLockedNote"));
  note->setTextFormat(Qt::PlainText);
  note->setText(QObject::tr("The grayed settings of this page are set by the organization's profile “%1” and cannot "
                            "be changed here.")
                    .arg(profile));
  note->setWordWrap(true);
  layout->insertWidget(0, note);
}

} // namespace mitcad
