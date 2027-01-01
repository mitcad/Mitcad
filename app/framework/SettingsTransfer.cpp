// SPDX-License-Identifier: MIT
#include "SettingsTransfer.hpp"

#include <QByteArray>
#include <QCoreApplication>
#include <QDateTime>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QMetaType>
#include <QRegularExpression>
#include <QSaveFile>
#include <QSettings>
#include <QTemporaryDir>

#include <utility>

#include "ShortcutBindings.hpp"

namespace mitcad {
namespace {

// The file's own section.
const QString kHeader = QStringLiteral("MitCadSettings/");

// How a setting's value names places on the machine.
enum class PathKind {
  None,
  Folders,        // a list of folders (texture, font, AI assistants' folders)
  Program,        // one program; a bare name (found on the PATH) is no path
  LibrarySources, // libraries/sources: a JSON array whose "url" may be a folder
};

// A key, or every key under a prefix ending in '/' or '.', of a group.
// The first rule that matches a key decides its group.
struct SettingsRule {
  const char* key;
  const char* group;
  PathKind kind;
};

// The keys each group carries. Nothing else is written or read: what a
// chat allowed always (chat/always), notices, window places, file dialogs'
// folders, caches and the like stay on their machine. Every setting that
// settings sync carries has a row here or a reason in the core test
// every_synced_setting_is_exported (core/cloud/src/tests/
// settings_catalogue.rs, mitcad#6470); a row added later also stands in
// kKeptWhenAbsent.
const SettingsRule kRules[] = {
    // Navigation and 3D mouse: Preferences › Navigation.
    {"view/navigationScheme", "navigation", PathKind::None},
    {"view/navigationPreset", "navigation", PathKind::None}, // mitcad#3138
    {"view/navigation", "navigation", PathKind::None},
    {"view/navigationBindings", "navigation", PathKind::None},
    {"view/zoomToCursor", "navigation", PathKind::None},
    {"view/reverseZoom", "navigation", PathKind::None},
    {"view/constrainedOrbit", "navigation", PathKind::None},
    {"view/animate", "navigation", PathKind::None},
    {"view/orbitSpeed", "navigation", PathKind::None},
    {"view/panSpeed", "navigation", PathKind::None},
    {"view/zoomSpeed", "navigation", PathKind::None},
    {"view/trackpadSpeed", "navigation", PathKind::None},
    {"view/reversePanHorizontal", "navigation", PathKind::None},
    {"view/reversePanVertical", "navigation", PathKind::None},
    {"view/reverseScrollOrbit", "navigation", PathKind::None},
    {"view/orbitCenter", "navigation", PathKind::None},
    {"view/turnStep", "navigation", PathKind::None},
    {"view/keepZoomOnFaces", "navigation", PathKind::None},
    {"view/turntableSpeed", "navigation", PathKind::None}, // View › Turntable (mitcad#3249)
    {"mouseGestures/", "navigation", PathKind::None},      // the mouse gestures (mitcad#3225)
    {"view/middleClickAccepts", "navigation", PathKind::None}, // Middle click accepts (mitcad#4136)
    {"view/orbitEdgeRoll", "navigation", PathKind::None},      // Roll near the edge (mitcad#5006)
    {"view/orbitStyle", "navigation", PathKind::None},         // the orbit style (mitcad#5956)

    // My Library's files (mitcad#6225), values of the file only.
    {kMyLibraryPrefix, "my_library", PathKind::None},

    // Folders and programs on this machine (off by default).
    {"textures/folders", "folders", PathKind::Folders},
    {"fonts/folders", "folders", PathKind::Folders},
    {"mcp/folders", "folders", PathKind::Folders},
    {"remote/git", "folders", PathKind::Program},
    {"render/worker", "folders", PathKind::Program},
    {"chat/acp/command", "folders", PathKind::Program},
    {"print/slicerProgram", "folders", PathKind::Program},
    {"print/slicerName", "folders", PathKind::None},
    {"print/slicerArguments", "folders", PathKind::None},
    {"print/slicerArgumentsAfter", "folders", PathKind::None},

    // Preferences: the other pages, and the View menu's display choices.
    // General.
    {"autosave/", "preferences", PathKind::None},
    {"import/geometricTolerance", "preferences", PathKind::None},
    {"units/", "preferences", PathKind::None},
    {"documents/openInCurrentWindow", "preferences", PathKind::None},
    {"documents/openDesignsIn", "preferences", PathKind::None},
    {"documents/quitOnLastClose", "preferences", PathKind::None},
    {"documents/lockDesigns", "preferences", PathKind::None},     // mitcad#5170
    {"documents/idleMinutes", "preferences", PathKind::None},     // mitcad#6378
    {"documents/newDesignSave", "preferences", PathKind::None},
    {"documents/newDesignName", "preferences", PathKind::None}, // mitcad#8218
    {"documents/followInitialFolder", "preferences", PathKind::None}, // mitcad#7912
    {"documents/newDesignPreset", "preferences", PathKind::None}, // mitcad#3547
    {"documents/groundFirstComponent", "preferences", PathKind::None}, // mitcad#6033
    {"documents/newDesignMaterial", "preferences", PathKind::None}, // mitcad#6570
    {"designPolicy/ownPresets", "preferences", PathKind::None},   // own design presets, mitcad#4973
    {"documents/startAction", "preferences", PathKind::None},     // mitcad#3546
    {"documents/showSplash", "preferences", PathKind::None},      // mitcad#8097
    {"documents/designSwitchOrder", "preferences", PathKind::None}, // Ctrl+Tab switches, mitcad#4515
    {"interface/language", "preferences", PathKind::None},
    {"components/askActivate", "preferences", PathKind::None},
    {"view/showVersion", "preferences", PathKind::None},
    {"browser/consumeSketches", "preferences", PathKind::None},
    {"browser/sketchButtons", "preferences", PathKind::None},     // mitcad#3199
    {"browser/sketchButtonClick", "preferences", PathKind::None},
    {"browser/sketchButtonEyes", "preferences", PathKind::None},  // mitcad#7398
    {"extrude/startOperation", "preferences", PathKind::None},
    {"simulate/gpu", "preferences", PathKind::None}, // mitcad#3282
    {"simulate/glyphStyle", "preferences", PathKind::None}, // mitcad#6728
    {"panels/defaultDistance", "preferences", PathKind::None}, // mitcad#3245
    {"menus/sort", "preferences", PathKind::None},             // mitcad#3260
    {"panels/ctrlHidesPreview", "preferences", PathKind::None}, // mitcad#4357
    {"components/warnAfterDrag", "preferences", PathKind::None}, // mitcad#6028
    // Display.
    {"view/perspective", "preferences", PathKind::None},
    {"view/orthographicFaces", "preferences", PathKind::None}, // mitcad#2473
    {"view/cubeProjection", "preferences", PathKind::None},
    {"view/cubeSize", "preferences", PathKind::None},
    {"view/cubeLabelHeight", "preferences", PathKind::None}, // mitcad#3131
    {"view/cubeStyle", "preferences", PathKind::None},       // mitcad#4774
    {"view/orientationCube", "preferences", PathKind::None}, // mitcad#5428
    {"view/focalLength", "preferences", PathKind::None},
    {"view/anaglyph", "preferences", PathKind::None},
    {"view/anaglyphFocalLength", "preferences", PathKind::None},
    {"view/stereoDepth", "preferences", PathKind::None},
    {"view/stereoConvergence", "preferences", PathKind::None},
    {"view/background", "preferences", PathKind::None},
    {"view/top", "preferences", PathKind::None},
    {"view/bottom", "preferences", PathKind::None},
    {"view/ghostInactive", "preferences", PathKind::None},
    {"view/inactiveOpacity", "preferences", PathKind::None}, // mitcad#8085
    {"view/activePickPriority", "preferences", PathKind::None},
    {"view/navigationBar", "preferences", PathKind::None},
    {"view/selectionColor", "preferences", PathKind::None},
    {"view/selectedLineWidth", "preferences", PathKind::None},
    {"view/hoverColor", "preferences", PathKind::None}, // mitcad#3270
    {"view/selectedFaceColor", "preferences", PathKind::None}, // mitcad#4295
    {"view/menuBar", "preferences", PathKind::None},
    {"view/windowMenuBar", "preferences", PathKind::None},
    {"view/smallCircles", "preferences", PathKind::None},
    {"view/originStyle", "preferences", PathKind::None},
    {"view/originSize", "preferences", PathKind::None},
    {"view/originSizeMm", "preferences", PathKind::None},
    {"view/originPlaneNames/", "preferences", PathKind::None}, // mitcad#3284
    {"render/device", "preferences", PathKind::None},
    {"appearance/", "preferences", PathKind::None},
    {"quickAccess/visible", "preferences", PathKind::None},
    {"drawing/alwaysShowCorners", "preferences", PathKind::None},
    {"drawing/cornerDotSize", "preferences", PathKind::None},
    {"drafting/classicSelection", "preferences", PathKind::None}, // mitcad#4739
    {"browser/activateButtonPlace", "preferences", PathKind::None}, // mitcad#2223
    {"browser/showEyePlace", "preferences", PathKind::None},
    {"timeline/presentation", "preferences", PathKind::None}, // mitcad#2427
    {"browser/rowSpacing", "preferences", PathKind::None},    // mitcad#2513
    {"timeline/historyRowSpacing", "preferences", PathKind::None}, // mitcad#4121
    {"timeline/sketchSteps", "preferences", PathKind::None},       // mitcad#5214
    {"browser/highlightActiveComponent", "preferences", PathKind::None}, // mitcad#2618
    {"browser/showDesignPolicy", "preferences", PathKind::None},         // mitcad#4042
    {"view/compactView", "preferences", PathKind::None},                // mitcad#3093
    {"view/transparency", "preferences", PathKind::None},               // mitcad#3250
    {"view/highContrastPointer", "preferences", PathKind::None},        // mitcad#3368
    {"view/hiddenEdgeStyle", "preferences", PathKind::None},            // mitcad#3313
    {"view/clickAddsToSelection", "preferences", PathKind::None},       // mitcad#3242
    {"view/cubePlace", "preferences", PathKind::None},                  // mitcad#3347
    {"view/darkShadedBrightness", "preferences", PathKind::None},       // mitcad#3285
    {"view/sketchPenPointer", "preferences", PathKind::None},           // mitcad#3911
    {"view/sketchPrecisionCross", "preferences", PathKind::None},       // mitcad#4442
    {"view/pointerWarnings/", "preferences", PathKind::None},           // mitcad#4510
    {"view/messageBandHints", "preferences", PathKind::None},           // mitcad#4535
    {"view/messageBandTime", "preferences", PathKind::None},            // mitcad#6253
    {"view/selectionCard/", "preferences", PathKind::None},             // mitcad#4624
    {"view/lights/", "preferences", PathKind::None},                    // mitcad#4698
    {"view/screenCalibrations", "preferences", PathKind::None},         // mitcad#5164
    // The View menu.
    {"view/style", "preferences", PathKind::None},
    {"view/componentColors", "preferences", PathKind::None},
    {"view/componentColorGrouping", "preferences", PathKind::None}, // mitcad#5523
    {"view/grid", "preferences", PathKind::None},
    {"view/gridSpacing", "preferences", PathKind::None},
    {"view/snapToGrid", "preferences", PathKind::None},
    {"view/commentPins", "preferences", PathKind::None},
    // Cache, Cloud, Updates, 3D Print, Diagnostics, Textures.
    {"cache/", "preferences", PathKind::None},
    {"remote/checkMinutes", "preferences", PathKind::None},
    {"remote/autoPush", "preferences", PathKind::None},
    {"remote/allowLive", "preferences", PathKind::None},
    {"remote/defaultBroker", "preferences", PathKind::None},
    {"versions/name", "preferences", PathKind::None},
    {"versions/email", "preferences", PathKind::None},
    {"updates/automatic", "preferences", PathKind::None},
    {"updates/channel", "preferences", PathKind::None},
    {"print/folderOnly", "preferences", PathKind::None},
    {"print/format", "preferences", PathKind::None},
    {"print/refinement", "preferences", PathKind::None},
    {"print/deviation", "preferences", PathKind::None},
    {"print/angle", "preferences", PathKind::None},
    {"print/reuseWindow", "preferences", PathKind::None},
    {"print/mergeOnePart", "preferences", PathKind::None},
    {"diagnostics/debugLog", "preferences", PathKind::None},
    {"diagnostics/showFrameRate", "preferences", PathKind::None}, // mitcad#7962
    {"textures/allowNetwork", "preferences", PathKind::None},
    {"textures/resolution", "preferences", PathKind::None},
    // AI Assistants (never chat/always, chat/notice/ or API keys, which
    // live in the keychain).
    {"chat/agent", "preferences", PathKind::None},
    {"chat/approvals", "preferences", PathKind::None},
    {"chat/history", "preferences", PathKind::None},
    {"chat/off", "preferences", PathKind::None},
    {"chat/model/", "preferences", PathKind::None},
    {"chat/effort/", "preferences", PathKind::None},
    {"chat/api/", "preferences", PathKind::None},
    {"chat/acp/enabled", "preferences", PathKind::None},
    {"chat/acp/arguments", "preferences", PathKind::None},
    {"ai/agentsMayResolveComments", "preferences", PathKind::None},
    {"ai/agentsMayUsePrintLibraries", "preferences", PathKind::None},
    // Sketch, Suppliers, Assembly.
    {"sketch/scaleToFirstDimension", "preferences", PathKind::None},
    {"sketch/clickAddsToSelection", "preferences", PathKind::None},
    {"sketch/escLeavesUnchangedSketch", "preferences", PathKind::None},
    {"sketch/showProfilesOnOpen", "preferences", PathKind::None},
    {"sketch/projectFaceOnCreate", "preferences", PathKind::None},
    {"sketch/hideUsedSketches", "preferences", PathKind::None},
    {"sketch/fitOnEdit", "preferences", PathKind::None},
    {"sketch/fitOnCreate", "preferences", PathKind::None}, // mitcad#8197
    {"sketch/lookAtOnOpen", "preferences", PathKind::None}, // mitcad#5163
    {"sketch/fitZoom", "preferences", PathKind::None},
    {"sketch/circleDimension", "preferences", PathKind::None},
    {"sketch/constrainedCustomStyle", "preferences", PathKind::None}, // mitcad#3201
    {"sketch/constrainedColor", "preferences", PathKind::None},
    {"sketch/constrainedLineWidth", "preferences", PathKind::None},
    {"sketch/fadeBodies", "preferences", PathKind::None},
    {"sketch/showViewportSize", "preferences", PathKind::None},
    {"sketch/hidePlanesWhileSketching", "preferences", PathKind::None}, // mitcad#3315
    {"sketch/showSketchPoints", "preferences", PathKind::None},         // mitcad#3625
    {"sketch/showCenterPoints", "preferences", PathKind::None},         // mitcad#4705
    {"sketch/showAutoselectAfterSketching", "preferences", PathKind::None}, // mitcad#3797
    {"sketch/linkProjectedGeometry", "preferences", PathKind::None},        // mitcad#3836
    {"sketch/addConstraintsWhileDrawing", "preferences", PathKind::None},   // mitcad#4341
    {"sketch/profileFillColor", "preferences", PathKind::None},             // mitcad#4496
    {"sketch/projectGeometryType", "preferences", PathKind::None},          // mitcad#4700
    {"sketch/profileFillOpacity", "preferences", PathKind::None},
    {"sketch/keepSelectionAfterConstraint", "preferences", PathKind::None}, // mitcad#4537
    {"sketch/projectedLineWidth", "preferences", PathKind::None}, // mitcad#4536
    {"view/planeColor", "preferences", PathKind::None},           // mitcad#4680
    {"sketch/constructionColor", "preferences", PathKind::None},
    {"sketch/alignmentHintsPauseKey", "preferences", PathKind::None}, // mitcad#4771
    {"sketch/darkValueFields", "preferences", PathKind::None},        // mitcad#5162
    {"sketch/valueFieldCharacters", "preferences", PathKind::None},   // mitcad#5161
    {"sketch/snapToAlignmentGuides", "preferences", PathKind::None},  // mitcad#5755
    {"sketch/hideFinishedConstruction", "preferences", PathKind::None}, // mitcad#5841
    // From the Sketch Palette to Preferences › Sketch (mitcad#5804).
    {"sketch/dimensionText", "preferences", PathKind::None},
    {"toolVariants/remember", "preferences", PathKind::None},
    {"toolVariants/sync", "preferences", PathKind::None},
    {"sketch/projectBodyReferencesAsConstruction", "preferences", PathKind::None}, // mitcad#5897
    {"suppliers/region", "preferences", PathKind::None},
    {"suppliers/shops", "preferences", PathKind::None},
    {"assembly/jointComponent", "preferences", PathKind::None},
    {"browser/componentActivationAction", "preferences", PathKind::None}, // mitcad#3417
    {"browser/linkedRowEditInPlace", "preferences", PathKind::None},     // mitcad#3617
    {"assembly/warnNoGroundedComponent", "preferences", PathKind::None}, // mitcad#6027
    {"drafting/background/", "preferences", PathKind::None},            // mitcad#5227
    // Body edge color and width (mitcad#3839) and Ignore body appearances
    // in wireframe styles (mitcad#5819).
    {"view/bodyEdgeColor", "preferences", PathKind::None},
    {"view/bodyEdgeWidth", "preferences", PathKind::None},
    {"view/bodyEdgeIgnoreAppearances", "preferences", PathKind::None},
    // With a control in Preferences, missing here until mitcad#6470.
    {"view/quick_snapshot_format", "preferences", PathKind::None},
    {"panels/extrudeDropDowns", "preferences", PathKind::None},
    {"sketch/angleDecimals", "preferences", PathKind::None},
    {"sketch/trimAngleZeros", "preferences", PathKind::None},
    {"sketch/trimLengthZeros", "preferences", PathKind::None},
    {"drawing/previewViewsWhilePlacing", "preferences", PathKind::None},
    {"assembly/jointNamesByType", "preferences", PathKind::None},
    {"assembly/jointNamesFollowType", "preferences", PathKind::None},
    {"assembly/motionLinkNamesByType", "preferences", PathKind::None},
    {"assembly/motionLinkNamesFollowType", "preferences", PathKind::None},
    // The choices remembered outside Preferences (mitcad#6470): the View
    // menu's, the Timeline's, the Start page's, the Sketch Palette's, and
    // what a panel or a dialog was last given.
    {"view/sketchesThroughBodies", "preferences", PathKind::None},
    {"view/selectionThroughBodies", "preferences", PathKind::None},
    {"view/bodyCycleStep", "preferences", PathKind::None},
    {"timeline/subcomponents", "preferences", PathKind::None},
    {"start/compactList", "preferences", PathKind::None},
    {"start/browseView", "preferences", PathKind::None},
    {"measure/show_other_unit", "preferences", PathKind::None},
    {"measure/show_components", "preferences", PathKind::None},
    {"curvatureComb/", "preferences", PathKind::None},
    {"import/boardBomExcluded", "preferences", PathKind::None},
    {"import/boardCopper", "preferences", PathKind::None},
    {"import/boardHoles", "preferences", PathKind::None},
    {"import/boardSilkscreen", "preferences", PathKind::None},
    {"import/boardStandIns", "preferences", PathKind::None},
    {"import/designsLinked", "preferences", PathKind::None},
    {"import/iamPartsHistory", "preferences", PathKind::None},
    {"insertMesh/convertToSolid", "preferences", PathKind::None},
    {"insertMesh/moveToOrigin", "preferences", PathKind::None},
    {"print/advancedSettings", "preferences", PathKind::None},
    {"print_analysis/", "preferences", PathKind::None},
    {"hole/user_presets", "preferences", PathKind::None},
    {"sketch/showAxes", "preferences", PathKind::None},
    {"sketch/showConstraints", "preferences", PathKind::None},
    {"sketch/showDimensions", "preferences", PathKind::None},
    {"sketch/showOpenEnds", "preferences", PathKind::None},
    {"sketch/pointAlignment", "preferences", PathKind::None},
    {"createDrawing/", "preferences", PathKind::None},
    // Preferences › Browser and Timeline › Drag the Timeline out by its edge
    // (mitcad#6989); the Timeline window's place (floating/timelineWindow/)
    // stays with this computer's screens.
    {"floating/timelineDragOut", "preferences", PathKind::None},

    // Keyboard shortcuts: "shortcuts/<id>" and "shortcuts.<context>/<id>".
    {"shortcuts/", "shortcuts", PathKind::None},
    {"shortcuts.", "shortcuts", PathKind::None},

    // Pins: the navigation bar's, the toolbar's and the quick-access
    // group's commands.
    {"navigationBarPins", "pins", PathKind::None},
    // An earlier version's toolbar pins (read from its files; moved into
    // the command layout's user layer once imported, mitcad#1951).
    {"toolbarPins/", "pins", PathKind::None},
    // The user's layer of the command layout (mitcad#1951): where the
    // commands sit, as a difference from the default.
    {"commandLayout/user", "pins", PathKind::None},
    {"quickAccess/commands", "pins", PathKind::None},
    // The top bar's left group (mitcad#2129): its ordered items, and that
    // the old choice was migrated into them.
    {"quickAccess/items", "pins", PathKind::None},
    {"quickAccess/itemsMigrated", "pins", PathKind::None},
    // Recent Commands' Pinned grid (mitcad#3803): its ordered command ids.
    {"recentCommandPins", "pins", PathKind::None},
    // Its Recent grid's order, newest first or Most used (mitcad#3803).
    {"recentCommandOrder", "preferences", PathKind::None},

    // The ribbon's and panels' layout: the left column's split, the panels'
    // and cards' widths, the Configuration card's disclosure. The command
    // panels' lists of picks are not remembered (mitcad#4783).
    {"floating/leftSplit", "layout", PathKind::None},
    {"native/leftSplit", "layout", PathKind::None},
    {"commandPanel/dockWidth", "layout", PathKind::None},
    {"browser/cardWidth", "layout", PathKind::None},
    {"inspector/cardWidth", "layout", PathKind::None},
    {"projects/cardWidth", "layout", PathKind::None},
    {"projects/dockWidth", "layout", PathKind::None},
    {"projects/panel", "layout", PathKind::None},
    {"projects/previews", "layout", PathKind::None}, // Show Previews (mitcad#7411)
    {"drawings/panelWidth", "layout", PathKind::None},
    {"configuration/panelCollapsed", "layout", PathKind::None},
    // The Browser's and the History list's cards (mitcad#6572); a design's
    // folds (designFolds/) name this computer's files and stay on it.
    {"browser/cardCollapsed", "layout", PathKind::None},
    {"timeline/listCardCollapsed", "layout", PathKind::None},
    // The Projects panel shown or hidden in both layouts of Windows and
    // Linux (mitcad#1990), and the Docked layout's panels: each known
    // panel's side, place and visibility (mitcad#3258,
    // DockLayoutTransfer.hpp).
    {"projects/panelTopBar", "layout", PathKind::None},
    {"dockLayout/", "layout", PathKind::None},
    // View › Panels › Timeline's choice, kept for every window and both
    // layouts (mitcad#3663): the Timeline's visibility, which the Docked
    // arrangement's timelineDock entry no longer decides alone.
    {"view/timelineHidden", "layout", PathKind::None},
    // View › Panels › Toolbar Panel's, kept the same way (mitcad#6470).
    {"view/toolbarPanelHidden", "layout", PathKind::None},
    // The command search's width, dragged at its right edge (mitcad#4112).
    {"commandSearch/width", "layout", PathKind::None},
    // Not here: the window's place (mainWindow/, mitcad#1710) and the Docked
    // layout's kept dock arrangement (dockState/, mitcad#2070). They name
    // this machine's screens, and Qt warns against restoreState with data
    // of unknown origin: dockLayout/ is that arrangement without them.

    // Library sources (their folders checked on import).
    {"libraries/sources", "libraries", PathKind::LibrarySources},
    {"libraries/useGit", "libraries", PathKind::None},

    // Recent files (off by default).
    {"recentFiles", "recent", PathKind::None},
    {"start/recentOpened", "recent", PathKind::None},
    {"start/pinnedDesigns", "recent", PathKind::None},
};

// The program's companions: skipped with it when it is missing, so that a
// slicer's name and arguments stay with this machine's program.
const char* const kSlicerCompanions[] = {"print/slicerName", "print/slicerArguments", "print/slicerArgumentsAfter"};

// Rules added after files were written without them (mitcad#3258,
// mitcad#6470): a file that has no key of such a rule leaves this machine's
// keys of it as they are, rather than taking them back to their defaults
// with the rest of the group. The Docked panels' arrangement is one whole: a file with any of it
// replaces all of it.
const char* const kKeptWhenAbsent[] = {
    "projects/panelTopBar", "dockLayout/", "view/timelineHidden", "commandSearch/width",
    // mitcad#6470
    "view/quick_snapshot_format", "panels/extrudeDropDowns", "sketch/angleDecimals", "sketch/trimAngleZeros",
    "sketch/trimLengthZeros", "drawing/previewViewsWhilePlacing", "assembly/jointNamesByType",
    "assembly/jointNamesFollowType", "assembly/motionLinkNamesByType", "assembly/motionLinkNamesFollowType",
    "view/sketchesThroughBodies", "view/selectionThroughBodies", "view/bodyCycleStep",
    "timeline/subcomponents", "start/compactList", "start/browseView", "measure/show_other_unit",
    "measure/show_components", "curvatureComb/", "import/boardBomExcluded", "import/boardCopper",
    "import/boardHoles", "import/boardSilkscreen", "import/boardStandIns", "import/designsLinked",
    "import/iamPartsHistory", "insertMesh/convertToSolid", "insertMesh/moveToOrigin",
    "print/advancedSettings", "print_analysis/", "hole/user_presets", "sketch/showAxes",
    "sketch/showConstraints", "sketch/showDimensions", "sketch/showOpenEnds", "sketch/pointAlignment",
    "createDrawing/", "view/toolbarPanelHidden",
    // mitcad#6989
    "floating/timelineDragOut",
    // mitcad#7411
    "projects/previews",
    // mitcad#7912
    "documents/followInitialFolder",
    // mitcad#8097
    "documents/showSplash",
    // mitcad#8218
    "documents/newDesignName",
};

bool matches(const char* rule, const QString& key) {
  const QLatin1String text(rule);
  if (text.endsWith(QLatin1Char('/')) || text.endsWith(QLatin1Char('.'))) {
    return key.startsWith(text) && key.size() > text.size();
  }
  return key == text;
}

// The rule of kKeptWhenAbsent `key` falls under; nullptr for none.
const char* keptWhenAbsentRule(const QString& key) {
  for (const char* rule : kKeptWhenAbsent) {
    if (matches(rule, key)) {
      return rule;
    }
  }
  return nullptr;
}

const SettingsRule* ruleOf(const QString& key) {
  for (const SettingsRule& rule : kRules) {
    if (matches(rule.key, key)) {
      return &rule;
    }
  }
  // The 3D mouse's settings (view/spaceMouse, view/spaceMouseSpeed, ...).
  static const SettingsRule spaceMouse{"view/spaceMouse", "navigation", PathKind::None};
  if (key.startsWith(QLatin1String(spaceMouse.key))) {
    return &spaceMouse;
  }
  return nullptr;
}

PathKind kindOf(const QString& key) {
  const SettingsRule* rule = ruleOf(key);
  return rule != nullptr ? rule->kind : PathKind::None;
}

// A value as a list: a list, or one text (an INI file's single entry).
QStringList listOf(const QVariant& value) {
  if (value.metaType().id() == QMetaType::QStringList || value.metaType().id() == QMetaType::QVariantList) {
    return value.toStringList();
  }
  const QString text = value.toString();
  return text.isEmpty() ? QStringList() : QStringList{text};
}

// A program's value names a place when it has a folder in it; a bare name
// is looked up on the PATH where it runs.
bool namesPlace(const QString& program) {
  return program.contains(QLatin1Char('/')) || program.contains(QLatin1Char('\\'));
}

// A library source that is a folder, not an address ("https://...",
// "ssh://...", "git@host:...").
bool isFolderSource(const QString& url) {
  if (url.contains(QLatin1String("://"))) {
    return false;
  }
  const qsizetype at = url.indexOf(QLatin1Char('@'));
  const qsizetype colon = url.indexOf(QLatin1Char(':'));
  if (at > 0 && colon > at) {
    return false; // scp-like git address
  }
  return !url.trimmed().isEmpty();
}

const QString kMyLibraryGroup = QStringLiteral("my_library");
// The folders of My Library that are carried.
const char* const kMyLibraryFolders[] = {"symbols", "threads"};

// A place in My Library's folder that an import may write: one of its two
// folders and a plain file name, no path and no hidden file.
bool isMyLibraryFile(const QString& place) {
  static const QRegularExpression plain(
      QStringLiteral(R"(^(symbols|threads)/[^./\\:*?"<>|\x00-\x1f][^/\\:*?"<>|\x00-\x1f]{0,120}\.json$)"));
  return plain.match(place).hasMatch();
}

} // namespace

QMap<QString, QVariant> myLibraryValues(const QString& folder) {
  QMap<QString, QVariant> values;
  if (folder.isEmpty()) {
    return values;
  }
  for (const char* name : kMyLibraryFolders) {
    const QString part = QLatin1String(name);
    const QDir files(QDir(folder).filePath(part));
    for (const QString& file : files.entryList({QStringLiteral("*.json")}, QDir::Files, QDir::Name)) {
      const QString place = part + QLatin1Char('/') + file;
      QFile in(files.filePath(file));
      if (isMyLibraryFile(place) && in.open(QIODevice::ReadOnly)) {
        values.insert(QLatin1String(kMyLibraryPrefix) + place, QString::fromUtf8(in.readAll()));
      }
    }
  }
  return values;
}

bool writeMyLibraryFiles(const QString& folder, const QMap<QString, QString>& files, QString* error, int* count) {
  int written = 0;
  for (auto it = files.cbegin(); it != files.cend(); ++it) {
    const QString path = QDir(folder).filePath(it.key());
    const QByteArray text = it.value().toUtf8();
    QSaveFile out(path);
    if (folder.isEmpty() || !isMyLibraryFile(it.key()) || !QDir().mkpath(QFileInfo(path).path()) ||
        !out.open(QIODevice::WriteOnly) || out.write(text) != text.size() || !out.commit()) {
      if (error != nullptr) {
        *error = QCoreApplication::translate("Settings", "My Library's folder could not be written.");
      }
      return false;
    }
    ++written;
  }
  if (count != nullptr) {
    *count = written;
  }
  return true;
}

const QList<SettingsGroup>& settingsGroups() {
  static const QList<SettingsGroup> groups = {
      {"preferences", QT_TRANSLATE_NOOP("Settings", "Preferences"), true},
      {"navigation", QT_TRANSLATE_NOOP("Settings", "Navigation and 3D mouse"), true},
      {"shortcuts", QT_TRANSLATE_NOOP("Settings", "Keyboard shortcuts"), true},
      {"pins", QT_TRANSLATE_NOOP("Settings", "Navigation bar, toolbar and quick-access pins"), true},
      {"layout", QT_TRANSLATE_NOOP("Settings", "Toolbar and panels layout"), true},
      {"libraries", QT_TRANSLATE_NOOP("Settings", "Library sources"), true},
      {"my_library", QT_TRANSLATE_NOOP("Settings", "My Library: symbols and thread sizes"), true},
      {"recent", QT_TRANSLATE_NOOP("Settings", "Recent files"), false},
      {"folders", QT_TRANSLATE_NOOP("Settings", "Folders and programs on this computer"), false},
  };
  return groups;
}

const SettingsGroup* settingsGroup(const QString& id) {
  for (const SettingsGroup& group : settingsGroups()) {
    if (id == QLatin1String(group.id)) {
      return &group;
    }
  }
  return nullptr;
}

QStringList defaultSettingsGroups() {
  QStringList ids;
  for (const SettingsGroup& group : settingsGroups()) {
    if (group.defaultOn) {
      ids << QLatin1String(group.id);
    }
  }
  return ids;
}

QString settingsGroupOf(const QString& key) {
  const SettingsRule* rule = ruleOf(key);
  return rule != nullptr ? QLatin1String(rule->group) : QString();
}

int SettingsFileContents::count(const QString& group) const {
  int n = 0;
  for (auto it = values.cbegin(); it != values.cend(); ++it) {
    if (settingsGroupOf(it.key()) == group) {
      ++n;
    }
  }
  return n;
}

QString settingsPlatform() {
#if defined(Q_OS_WIN)
  return QStringLiteral("windows");
#elif defined(Q_OS_MACOS)
  return QStringLiteral("macos");
#elif defined(Q_OS_LINUX)
  return QStringLiteral("linux");
#else
  return QStringLiteral("other");
#endif
}

QString settingsPlatformName(const QString& platform) {
  if (platform == QLatin1String("windows")) {
    return QStringLiteral("Windows");
  }
  if (platform == QLatin1String("macos")) {
    return QStringLiteral("macOS");
  }
  if (platform == QLatin1String("linux")) {
    return QStringLiteral("Linux");
  }
  return platform;
}

QString settingsFileProblemText(const SettingsFileContents& contents) {
  switch (contents.problem) {
  case SettingsFileContents::Problem::None:
    return {};
  case SettingsFileContents::Problem::Unreadable:
    return QCoreApplication::translate("Settings", "The file could not be read.");
  case SettingsFileContents::Problem::NotSettings:
    return QCoreApplication::translate("Settings", "The file does not hold MitCad settings.");
  case SettingsFileContents::Problem::Newer:
    return QCoreApplication::translate("Settings",
                                       "The file was written by a newer MitCad, in settings version %1. This MitCad "
                                       "reads settings up to version %2: update MitCad to import them.")
        .arg(contents.version)
        .arg(kSettingsFileVersion);
  }
  return {};
}

bool writeSettingsFile(const QSettings& from, const QStringList& groups, const QString& path, QString* error,
                       int* count, const QMap<QString, QVariant>& library) {
  // Written by Qt as INI text in a folder of its own, then with LF line
  // ends (Qt writes CRLF on Windows) in place of the file.
  QTemporaryDir folder;
  if (!folder.isValid()) {
    if (error != nullptr) {
      *error = QCoreApplication::translate("Settings", "No temporary folder could be made.");
    }
    return false;
  }
  const QString staged = folder.filePath(QStringLiteral("staged.ini"));
  int written = 0;
  QStringList kept;
  for (const SettingsGroup& group : settingsGroups()) {
    const QString id = QLatin1String(group.id);
    if (groups.contains(id) && (id != kMyLibraryGroup || !library.isEmpty())) {
      kept << id;
    }
  }
  {
    QSettings file(staged, QSettings::IniFormat);
    file.setValue(kHeader + QStringLiteral("version"), kSettingsFileVersion);
    file.setValue(kHeader + QStringLiteral("application"), QCoreApplication::applicationVersion());
    file.setValue(kHeader + QStringLiteral("platform"), settingsPlatform());
    file.setValue(kHeader + QStringLiteral("written"),
                  QDateTime::currentDateTimeUtc().toString(Qt::ISODate));
    file.setValue(kHeader + QStringLiteral("groups"), kept);
    for (const QString& key : from.allKeys()) {
      const QString group = settingsGroupOf(key);
      if (group != kMyLibraryGroup && kept.contains(group)) {
        file.setValue(key, from.value(key));
        ++written;
      }
    }
    if (kept.contains(kMyLibraryGroup)) {
      for (auto it = library.cbegin(); it != library.cend(); ++it) {
        file.setValue(it.key(), it.value());
        ++written;
      }
    }
    file.sync();
    if (file.status() != QSettings::NoError) {
      if (error != nullptr) {
        *error = QCoreApplication::translate("Settings", "The settings could not be written.");
      }
      return false;
    }
  }
  QFile in(staged);
  if (!in.open(QIODevice::ReadOnly)) {
    if (error != nullptr) {
      *error = QCoreApplication::translate("Settings", "The settings could not be written.");
    }
    return false;
  }
  QByteArray text = in.readAll();
  in.close();
  text.replace("\r\n", "\n");
  QSaveFile out(path);
  if (!out.open(QIODevice::WriteOnly) || out.write(text) != text.size() || !out.commit()) {
    if (error != nullptr) {
      *error = QCoreApplication::translate("Settings", "The file could not be written: %1").arg(out.errorString());
    }
    return false;
  }
  if (count != nullptr) {
    *count = written;
  }
  return true;
}

SettingsFileContents readSettingsFile(const QString& path) {
  SettingsFileContents contents;
  const QFileInfo info(path);
  if (!info.isFile() || !info.isReadable()) {
    contents.problem = SettingsFileContents::Problem::Unreadable;
    return contents;
  }
  const QSettings file(path, QSettings::IniFormat);
  if (file.status() != QSettings::NoError) {
    contents.problem = file.status() == QSettings::AccessError ? SettingsFileContents::Problem::Unreadable
                                                               : SettingsFileContents::Problem::NotSettings;
    return contents;
  }
  bool ok = false;
  contents.version = file.value(kHeader + QStringLiteral("version")).toInt(&ok);
  if (!ok || contents.version < 1) {
    contents.problem = SettingsFileContents::Problem::NotSettings;
    return contents;
  }
  if (contents.version > kSettingsFileVersion) {
    contents.problem = SettingsFileContents::Problem::Newer;
    return contents;
  }
  contents.application = file.value(kHeader + QStringLiteral("application")).toString();
  contents.platform = file.value(kHeader + QStringLiteral("platform")).toString();
  contents.written = file.value(kHeader + QStringLiteral("written")).toString();
  const QStringList listed = listOf(file.value(kHeader + QStringLiteral("groups")));
  for (const SettingsGroup& group : settingsGroups()) {
    if (listed.contains(QLatin1String(group.id))) {
      contents.groups << QLatin1String(group.id);
    }
  }
  for (const QString& key : file.allKeys()) {
    if (key.startsWith(kHeader)) {
      continue;
    }
    if (contents.groups.contains(settingsGroupOf(key))) {
      contents.values.insert(key, file.value(key));
    }
  }
  return contents;
}

SettingsImportPlan planSettingsImport(const SettingsFileContents& contents, const QStringList& groups,
                                      const QSettings& current, const PathExists& exists) {
  const PathExists found =
      exists ? exists : PathExists([](const QString& path) { return QFileInfo::exists(path); });
  SettingsImportPlan plan;
  for (const QString& group : contents.groups) {
    if (groups.contains(group)) {
      plan.groups << group;
    }
  }
  // Keys this machine keeps as they are (a missing program and its
  // companions, a list of folders none of which is here).
  QStringList keep;
  for (auto it = contents.values.cbegin(); it != contents.values.cend(); ++it) {
    const QString& key = it.key();
    const QString group = settingsGroupOf(key);
    if (!plan.groups.contains(group)) {
      continue;
    }
    if (group == kMyLibraryGroup) {
      const QString place = key.mid(QLatin1String(kMyLibraryPrefix).size());
      if (isMyLibraryFile(place)) {
        plan.myLibrary.insert(place, it.value().toString());
      }
      continue;
    }
    switch (kindOf(key)) {
    case PathKind::None:
      if (group == QLatin1String("shortcuts") && it.value().typeId() == QMetaType::QStringList) {
        // A key sequence written by hand without its quotes ("E, X, C",
        // mitcad#2095) reads as a list of its combinations: kept as the
        // text the Keyboard Shortcuts window saves.
        plan.write.insert(key, shortcutTextFromList(it.value().toStringList()));
      } else {
        plan.write.insert(key, it.value());
      }
      break;
    case PathKind::Folders: {
      const QStringList folders = listOf(it.value());
      QStringList present;
      for (const QString& folder : folders) {
        if (found(folder)) {
          present << folder;
        } else {
          plan.skipped.append({group, key, folder});
        }
      }
      if (folders.isEmpty() || !present.isEmpty()) {
        plan.write.insert(key, present);
      } else {
        keep << key;
      }
      break;
    }
    case PathKind::Program: {
      const QString program = it.value().toString().trimmed();
      if (program.isEmpty() || !namesPlace(program) || found(program)) {
        plan.write.insert(key, it.value());
      } else {
        plan.skipped.append({group, key, program});
        keep << key;
        if (key == QLatin1String("print/slicerProgram")) {
          for (const char* companion : kSlicerCompanions) {
            keep << QLatin1String(companion);
          }
        }
      }
      break;
    }
    case PathKind::LibrarySources: {
      // As LibrarySettings keeps it: a JSON array of {url, enabled,
      // autoUpdate} as bytes.
      const QJsonArray sources = QJsonDocument::fromJson(it.value().toByteArray()).array();
      QJsonArray present;
      for (const QJsonValue& source : sources) {
        const QString url = source.toObject().value(QStringLiteral("url")).toString().trimmed();
        if (isFolderSource(url) && !found(url)) {
          plan.skipped.append({group, key, url});
        } else {
          present.append(source);
        }
      }
      if (present.size() == sources.size()) {
        plan.write.insert(key, it.value()); // as it is (also a value that is not JSON)
      } else {
        plan.write.insert(key, QJsonDocument(present).toJson(QJsonDocument::Compact));
      }
      break;
    }
    }
  }
  for (const QString& key : std::as_const(keep)) {
    plan.write.remove(key);
  }
  // The rules added later that the file has keys of (an older file has
  // none: this machine's stay).
  QList<const char*> inFile;
  for (auto it = contents.values.cbegin(); it != contents.values.cend(); ++it) {
    const char* rule = keptWhenAbsentRule(it.key());
    if (rule != nullptr && plan.groups.contains(settingsGroupOf(it.key())) && !inFile.contains(rule)) {
      inFile << rule;
    }
  }
  // The replaced groups' other settings here go back to their defaults.
  for (const QString& key : current.allKeys()) {
    if (!plan.groups.contains(settingsGroupOf(key)) || plan.write.contains(key) || keep.contains(key)) {
      continue;
    }
    const char* rule = keptWhenAbsentRule(key);
    if (rule != nullptr && !inFile.contains(rule)) {
      continue;
    }
    plan.remove << key;
  }
  return plan;
}

bool settingsImportCarriesDockLayout(const SettingsImportPlan& plan) {
  for (auto it = plan.write.cbegin(); it != plan.write.cend(); ++it) {
    if (it.key().startsWith(QLatin1String(kDockLayoutPrefix))) {
      return true;
    }
  }
  return false;
}

void applySettingsImport(QSettings& to, const SettingsImportPlan& plan) {
  for (const QString& key : plan.remove) {
    to.remove(key);
  }
  for (auto it = plan.write.cbegin(); it != plan.write.cend(); ++it) {
    to.setValue(it.key(), it.value());
  }
  // The Docked panels' arrangement taken by the next start's first window,
  // in place of the one kept at quit (DockLayoutTransfer.hpp).
  if (settingsImportCarriesDockLayout(plan)) {
    to.setValue(QLatin1String(kDockLayoutImportedKey), true);
  }
  to.sync();
}

} // namespace mitcad
