// SPDX-License-Identifier: MIT
// The pages of Preferences, their sections and the placement of every row
// (mitcad#5812; PreferencePages.hpp says how they are used).
#include "PreferencePages.hpp"

#include <algorithm>
#include <tuple>
#include <utility>
#include <vector>

#include <QAbstractButton>
#include <QBoxLayout>
#include <QCoreApplication>
#include <QDebug>
#include <QFont>
#include <QFontMetrics>
#include <QFormLayout>
#include <QGridLayout>
#include <QGroupBox>
#include <QHBoxLayout>
#include <QLabel>
#include <QLayout>
#include <QLayoutItem>
#include <QVBoxLayout>
#include <QWidget>

#include "../framework/Theme.hpp"

namespace mitcad {

namespace {

// A gap at least this wide between two controls of a row separates two
// settings (the forms put 12 px between settings side by side, less between
// the parts of one setting).
constexpr int kSettingGap = 12;

} // namespace

const std::vector<PreferenceGroup>& preferenceGroups() {
  static const std::vector<PreferenceGroup> groups{
      {"look", QT_TRANSLATE_NOOP("View", "Look")},
      {"work", QT_TRANSLATE_NOOP("View", "Work")},
      {"files", QT_TRANSLATE_NOOP("View", "Files")},
      {"input", QT_TRANSLATE_NOOP("View", "Input")},
      {"connect", QT_TRANSLATE_NOOP("View", "Connect")},
  };
  return groups;
}

// The pages in their order (mitcad#25, regrouped by mitcad#5812). The ids
// of the pages kept from before stay (`cloud` is Git's, mitcad_cloud MitCad
// Cloud's); `display` is an alias now (preferencePageAliases).
const std::vector<PreferencePage>& allPreferencePages() {
  static const std::vector<PreferencePage> pages{
      // Look
      {"appearance", QT_TRANSLATE_NOOP("View", "Appearance"), "look", "appearance", "paintpalette", "paintbrush",
       QT_TRANSLATE_NOOP("View", "How MitCad's windows look: theme, sizes, font, layout, menus and colors"),
       "display theme dark light mode colour color scheme font text_size icon_size interface_size style "
       "command_panel_icon_size tool_card tool_cards "
       "layout docked floating compact quick_access_toolbar quick-access toolbar toolbar_labels menu_bar menus "
       "hamburger sort alphabetically boost selection_color line_width hover selected face component colors palette "
       "pointer high_contrast hints message band warnings cursor native macos general"},
      {"view3d", QT_TRANSLATE_NOOP("View", "3D View"), "look", "orientation-cube", "cube", "cube.transparent",
       QT_TRANSLATE_NOOP("View", "How the modeling view draws the model: camera, cube, environment, edges and planes"),
       "display view camera perspective orthographic orientation cube projection follow background environment "
       "focal_length lens field_of_view anaglyph stereo origin_planes origin planes axes size screen model "
       "millimetres corner centred small_circles circles navigation_bar plane_names names labels xy xz yz "
       "light lights lighting light_sources main_light backlight fill_light ambient_light ambient intensity "
       "illumination shading shadow shadows ground_shadows ambient_occlusion triangular horizontal_angle vertical_angle preview screen_size calibrate "
       "calibration ruler real_size zoom_to_scale body edge edges hidden wireframe transparency version general"},
      {"browser", QT_TRANSLATE_NOOP("View", "Browser and Timeline"), "look", "browser", "sidebar.left", "list.bullet",
       QT_TRANSLATE_NOOP("View", "What the Browser and the timeline show, and how their rows look"),
       "display browser background rows card row spacing history timeline ghost inactive components active "
       "highlight activate eye eyes features used sketches consumed sketch buttons design policy steps general"},
      {"graphics", QT_TRANSLATE_NOOP("View", "Graphics"), "look", "render-method", "cpu", "display",
       QT_TRANSLATE_NOOP("View", "This computer's graphics: the device for the Rendered view and Render Image, and the smoothing of edges"),
       "display render device gpu cuda worker optix anti-aliasing antialiasing smoothing graphics card computer "
       "simulation simulate solver glyphs supports loads arrows lines shaded"},
      // Work
      {"general", QT_TRANSLATE_NOOP("View", "General"), "work", "settings", "gearshape", "",
       QT_TRANSLATE_NOOP("View", "The language, what MitCad does when it starts, and how designs open"),
       "language start startup start_page quit tabs windows open_designs ctrl_tab switch order"},
      {"design", QT_TRANSLATE_NOOP("View", "Design"), "work", "design", "cube.transparent", "square.and.pencil",
       QT_TRANSLATE_NOOP("View", "Units, import tolerance, what command panels start with and show, and picking"),
       "general display units inch new design preset tolerance import temperature fahrenheit celsius decimal "
       "decimals places precision resolution default distance activate component ask picked face click adds "
       "selection pick priority active hold ctrl hide preview ground grounded first "
       "default_material material steel pla filament drop-down drop_down lists combo_box icons buttons options "
       "names"},
      {"sketch", QT_TRANSLATE_NOOP("View", "Sketch"), "work", "sketch", "pencil.and.ruler", "pencil",
       QT_TRANSLATE_NOOP("View", "How sketches open and finish, draw, dimension and look"),
       "sketch dimension first scale proportion drawn size click select selection add ctrl multiple "
       "esc escape leave exit finish unchanged profile profiles shade shading project edges face "
       "hide hidden show shown visible visibility used extrude feature eye "
       "fit zoom frame framing percent percentage fade faded faint transparent transparency bodies body "
       "viewport width height extent span decimal decimals places precision trailing zeros trim angle angles "
       "autoselect automatic groups card popup projected projection link linked follow source "
       "constraint constraints auto_constraint auto_constraints autoconstraint inference inferred snap snaps "
       "drawing free unconstrained "
       "keep kept deselect deselected clear cleared "
       "value field fields textbox dimensioning dynamic character characters narrow narrower wide grow "
       "dimension_text name names parameter parameters label labels "
       "variant variants remember remembered share shared toolbar family families palette "
       "construction guide guides reference references "
       "pointer pen cross precision_cross display"},
      {"assembly", QT_TRANSLATE_NOOP("View", "Assembly"), "work", "joint", "gearshape.2", "gearshape",
       QT_TRANSLATE_NOOP("View", "Joints and motion links, component activation, and the folders assemblies search"),
       "assembly joint joints rigid_group constraint component active holds picks ask "
       "missing files search folders iam import locate circuit board pcb 3d_model model variable "
       "activation activate collapse expand fold unfold browser rows previous target "
       "name names naming rename type kind motion_link motion_links "
       "ground grounded warn warning open drag dragging dragged moved undo reset_pose"},
      {"drawings", QT_TRANSLATE_NOOP("View", "Drawings"), "work", "drawing", "doc.richtext", "doc",
       QT_TRANSLATE_NOOP("View", "How drawings are picked in and show their corners, and the colors they lie on"),
       "display drawings drawing drafting classic_selection crossing grips corners dots corner_dot "
       "model_space_background sheet_paper around_the_sheet paper sheet background "
       "preview previews view views placing place plot_to_sheet model_space_view"},
      {"print", QT_TRANSLATE_NOOP("View", "3D Print"), "work", "print-3d", "printer", "",
       QT_TRANSLATE_NOOP("View", "The program 3D prints are sent to"), "slicer printing open_in program"},
      // A command card's own settings (owner 21.12.2026): a page per card,
      // named as the card is.
      {"extrude", QT_TRANSLATE_NOOP("View", "Extrude"), "work", "extrude", "square.stack.3d.up", "square.stack",
       QT_TRANSLATE_NOOP("View", "The Extrude card's settings: the operation a new extrusion starts with"),
       "general display extrude extrusion operation new_body join cut automatic card"},
      {"selection_card", QT_TRANSLATE_NOOP("View", "Selection card"), "work", "select", "info.circle", "info",
       QT_TRANSLATE_NOOP("View", "The lines the selection card shows about what is selected"),
       "display selection_card selection card lines totals total_length length area volume mass material body "
       "component"},
      // Files
      {"files", QT_TRANSLATE_NOOP("View", "Files and Saving"), "files", "save", "doc.on.doc", "doc",
       QT_TRANSLATE_NOOP("View", "Recovery data, saving and locking designs, and the format of snapshots"),
       "general autosave recovery folder save new_design computer project remote remember lock locks read-only "
       "name_of_a_new_design default_name naming pattern token date time timestamp untitled save_new_designs_at_once "
       "default_folder directory scratch "
       "shared_folder quick_snapshot snapshot png jpeg jpg files saving idle active_time open_time"},
      // Git remotes (the key stays "cloud" for the kept page; MitCad Cloud is
      // its own page, mitcad_cloud).
      {"cloud", QT_TRANSLATE_NOOP("View", "Git"), "files", "git-remote", "arrow.triangle.branch", "arrow.branch",
       QT_TRANSLATE_NOOP("View", "Git remotes, the author of versions, and live connections to brokers"),
       "git remote sync push fetch version control author email name mqtt live broker brokers known "
       "git_program sign_out"},
      {"cache", QT_TRANSLATE_NOOP("View", "Cache"), "files", "recompute-all", "internaldrive", "",
       QT_TRANSLATE_NOOP("View", "Where computed results are kept, and how much of them"),
       "results memory disk diagnostics clear folder computed"},
      // Texture folders for Edit Appearances (mitcad#315).
      {"textures", QT_TRANSLATE_NOOP("View", "Textures"), "files", "material", "photo.on.rectangle", "photo",
       QT_TRANSLATE_NOOP("View", "The folders and online sources Edit Appearances takes textures from"),
       "texture folders maps materials appearance images internet online"},
      // Folders of font files for sketch text (mitcad#473).
      {"fonts", QT_TRANSLATE_NOOP("View", "Fonts"), "files", "text", "textformat", "textformat.alt",
       QT_TRANSLATE_NOOP("View", "The folders of font files for sketch text"),
       "font folders text ttf otf woff typeface"},
      // The suppliers' shops (mitcad#950).
      {"suppliers", QT_TRANSLATE_NOOP("View", "Suppliers"), "files", "library", "cart", "bag",
       QT_TRANSLATE_NOOP("View", "Your region, and the shops the supplier filters start with"),
       "supplier suppliers shop shops region country product link links part number filter buy my numbers list import "
       "export csv"},
      // Input
      {"navigation", QT_TRANSLATE_NOOP("View", "Navigation"), "input", "view-pan", "hand.draw", "move.3d",
       QT_TRANSLATE_NOOP("View", "How the mouse, the trackpad, the keys and a 3D mouse move the view"),
       "mouse mapping preset orbit pan zoom scheme shortcuts bindings custom trackpad 3d_mouse space speed arrow key "
       "step orbit_center cursor constrained reverse smooth transitions scroll turntable turntable_speed spin"},
      // Connect
      // MitCad Cloud on or off, the account and the terms (mitcad#2322).
      {"mitcad_cloud", QT_TRANSLATE_NOOP("View", "MitCad Cloud"), "connect", "cloud", "checkmark.icloud", "cloud",
       QT_TRANSLATE_NOOP("View", "Your MitCad Cloud connection, account and terms"),
       "mitcad_cloud connect turn_on turn_off account sign_in sign_out service terms privacy feedback online "
       "upload"},
      // Settings sync through MitCad Cloud (mitcad#1959).
      {"sync", QT_TRANSLATE_NOOP("View", "Sync"), "connect", "sync", "arrow.triangle.2.circlepath",
       "arrow.clockwise", QT_TRANSLATE_NOOP("View", "This computer's settings synced through MitCad Cloud"),
       "sync settings_sync synchronize computers profile profiles organization locked mitcad_cloud share same "
       "another_computer"},
      // MitCad links: Open in MitCad on MitCad Cloud's pages (mitcad#2403).
      {"links", QT_TRANSLATE_NOOP("View", "Links"), "connect", "link", "link", "",
       QT_TRANSLATE_NOOP("View", "How Open in MitCad links of web pages open"),
       "links link open_in_mitcad mitcad_cloud community web browser ask confirmation dont_ask"},
      // The folders for designs, which AI assistants save to and open from
      // (mitcad#402).
      {"agents", QT_TRANSLATE_NOOP("View", "AI Assistants"), "connect", "assistant-chat", "person.badge.key",
       "person.crop.circle",
       QT_TRANSLATE_NOOP("View", "The assistants' connections, and the folders and to-dos they may use"),
       "mcp agent agents ai folders save open connection assistant assistants designs codex claude comments resolve "
       "chat history api key endpoint approvals timeout custom_agent"},
      {"updates", QT_TRANSLATE_NOOP("View", "Updates"), "connect", "update", "arrow.down.circle", "",
       QT_TRANSLATE_NOOP("View", "How MitCad looks for new versions"),
       "release channel pre-release check start-up startup manual now"},
      // The debug log (mitcad#269).
      {"diagnostics", QT_TRANSLATE_NOOP("View", "Diagnostics"), "connect", "attach-diagnostics", "ladybug", "wrench",
       QT_TRANSLATE_NOOP("View", "The debug log that a problem report can include, and the 3D view's frame rate"),
       "debug log logging trace problem report log_folder privacy frame rate fps performance slow view"},
  };
  return pages;
}

std::vector<PreferencePage> preferencePagesShown(bool cloud) {
  std::vector<PreferencePage> shown;
  for (const PreferencePage& page : allPreferencePages()) {
    const QLatin1String id(page.id);
    if (!cloud && (id == QLatin1String("mitcad_cloud") || id == QLatin1String("sync") ||
                   id == QLatin1String("links"))) {
      continue;
    }
    shown.push_back(page);
  }
  return shown;
}

// The sections of the pages composed of rows, in their order on the page.
const std::vector<PreferenceSection>& preferenceSections() {
  static const std::vector<PreferenceSection> sections{
      {"appearance", QT_TRANSLATE_NOOP("View", "Theme")},
      {"appearance", QT_TRANSLATE_NOOP("View", "Size and font")},
      {"appearance", QT_TRANSLATE_NOOP("View", "Layout")},
      {"appearance", QT_TRANSLATE_NOOP("View", "Menus and toolbars")},
      {"appearance", QT_TRANSLATE_NOOP("View", "Colors")},
      {"appearance", QT_TRANSLATE_NOOP("View", "Pointer and hints")},
      {"view3d", QT_TRANSLATE_NOOP("View", "Camera")},
      {"view3d", QT_TRANSLATE_NOOP("View", "Orientation cube")},
      {"view3d", QT_TRANSLATE_NOOP("View", "Environment")},
      {"view3d", QT_TRANSLATE_NOOP("View", "Light sources"), true},
      {"view3d", QT_TRANSLATE_NOOP("View", "Edges and bodies")},
      {"view3d", QT_TRANSLATE_NOOP("View", "Origin and planes")},
      {"view3d", QT_TRANSLATE_NOOP("View", "In the view")},
      {"view3d", QT_TRANSLATE_NOOP("View", "Screen")},
      {"browser", QT_TRANSLATE_NOOP("View", "Browser")},
      {"browser", QT_TRANSLATE_NOOP("View", "Active component")},
      {"browser", QT_TRANSLATE_NOOP("View", "Timeline")},
      {"graphics", QT_TRANSLATE_NOOP("View", "Rendering")},
      {"graphics", QT_TRANSLATE_NOOP("View", "Simulation")},
      {"general", QT_TRANSLATE_NOOP("View", "Language")},
      {"general", QT_TRANSLATE_NOOP("View", "Start and quit")},
      {"general", QT_TRANSLATE_NOOP("View", "Windows and tabs")},
      {"design", QT_TRANSLATE_NOOP("View", "Units")},
      {"design", QT_TRANSLATE_NOOP("View", "New designs")},
      {"design", QT_TRANSLATE_NOOP("View", "Import")},
      {"design", QT_TRANSLATE_NOOP("View", "Commands")},
      {"design", QT_TRANSLATE_NOOP("View", "Picking")},
      {"sketch", QT_TRANSLATE_NOOP("View", "Opening and finishing")},
      {"sketch", QT_TRANSLATE_NOOP("View", "Drawing")},
      {"sketch", QT_TRANSLATE_NOOP("View", "Selection")},
      {"sketch", QT_TRANSLATE_NOOP("View", "Dimensions and values")},
      {"sketch", QT_TRANSLATE_NOOP("View", "Look")},
      {"sketch", QT_TRANSLATE_NOOP("View", "Pointer")},
      {"assembly", QT_TRANSLATE_NOOP("View", "Joints and motion links")},
      {"assembly", QT_TRANSLATE_NOOP("View", "Components")},
      {"assembly", QT_TRANSLATE_NOOP("View", "Folders")},
      {"drawings", QT_TRANSLATE_NOOP("View", "Selection")},
      {"drawings", QT_TRANSLATE_NOOP("View", "Views")},
      {"drawings", QT_TRANSLATE_NOOP("View", "Corners")},
      {"drawings", QT_TRANSLATE_NOOP("View", "Backgrounds")},
      {"extrude", QT_TRANSLATE_NOOP("View", "Extrude")},
      {"selection_card", QT_TRANSLATE_NOOP("View", "Lines shown")},
      {"files", QT_TRANSLATE_NOOP("View", "Recovery")},
      {"files", QT_TRANSLATE_NOOP("View", "Saving")},
      {"files", QT_TRANSLATE_NOOP("View", "Snapshots")},
      {"files", QT_TRANSLATE_NOOP("View", "Active time")},
  };
  return sections;
}

// Every row of the forms "general", "display", "sketch" and "assembly"
// (ViewController::showPreferences) by a control of its own. A new
// preference gets its line here, on the page of its subject
// (docs/ui-conventions.md "Where a new preference goes").
const std::vector<PreferenceRowPlace>& preferenceRowPlaces() {
  static const std::vector<PreferenceRowPlace> places{
      // The form "general".
      {"preferencesLanguage", "general", "Language"},
      {"preferencesLanguageNote", "general", "Language"},
      {"text:&Save recovery data every", "files", "Recovery"},
      {"text:Recovery folder:", "files", "Recovery"},
      {"importTolerance", "design", "Import"},
      {"newDesignUnits", "design", "Units"},
      {"preferencesSketchLengthDecimals", "design", "Units"},
      {"temperatureUnit", "design", "Units"},
      {"openInCurrentWindow", "general", "Windows and tabs"},
      {"openDesignsIn", "general", "Windows and tabs"},
      {"designSwitchOrder", "general", "Windows and tabs"},
      {"quitOnLastClose", "general", "Start and quit"},
      {"lockDesigns", "files", "Saving"},
      {"idleMinutes", "files", "Active time"}, // mitcad#6378
      {"newDesignSave", "files", "Saving"},
      {"newDesignName", "files", "Saving"}, // mitcad#8218
      {"newDesignNameNote", "files", "Saving"},
      {"saveNewDesigns", "files", "Saving"},
      {"followInitialFolder", "files", "Saving"}, // mitcad#7912
      {"newDesignPreset", "design", "New designs"},
      {"groundFirstComponent", "design", "New designs"},
      {"newDesignMaterial", "design", "New designs"}, // mitcad#6570
      {"preferencesStartAction", "general", "Start and quit"},
      {"preferencesShowSplash", "general", "Start and quit"}, // mitcad#8097
      {"preferencesExtrudeStart", "extrude", "Extrude"},
      {"preferencesQuickSnapshotFormat", "files", "Snapshots"},
      {"preferencesDefaultDistance", "design", "Commands"},
      {"preferencesDefaultDistanceNote", "design", "Commands"},
      {"askActivateComponent", "design", "Picking"},
      {"viewClickAddsToSelection", "design", "Picking"},
      {"sortMenus", "appearance", "Menus and toolbars"},
      {"ctrlHidesPreview", "design", "Commands"},
      {"extrudeDropDowns", "design", "Commands"}, // every command's (mitcad#7660)
      {"showVersionInView", "view3d", "In the view"},
      {"browserConsumeSketches", "browser", "Browser"},
      {"browserShowDesignPolicy", "browser", "Browser"},
      {"browserSketchButtons", "browser", "Browser"},
      {"browserSketchButtonClick", "browser", "Browser"},
      {"browserSketchButtonEyes", "browser", "Browser"}, // mitcad#7398
      {"nativeMacInterface", "appearance", "Layout"},
      {"nativeMacInterfaceNote", "appearance", "Layout"},
      // The GPU for simulation (mitcad#3282).
      {"simulationGpu", "graphics", "Simulation"},
      // How a study's supports and loads are drawn (mitcad#6728).
      {"simulationGlyphs", "graphics", "Simulation"},
      // The form "sketch".
      {"scaleToFirstDimension", "sketch", "Dimensions and values"},
      {"clickAddsToSelection", "sketch", "Selection"},
      {"keepSelectionAfterConstraint", "sketch", "Selection"},
      {"escLeavesUnchangedSketch", "sketch", "Opening and finishing"},
      {"showProfilesOnOpen", "sketch", "Opening and finishing"},
      {"profileFillColor", "sketch", "Look"},
      {"profileFillOpacity", "sketch", "Look"},
      {"projectFaceOnCreate", "sketch", "Opening and finishing"},
      {"hidePlanesWhileSketching", "sketch", "Opening and finishing"},
      {"hideUsedSketches", "sketch", "Opening and finishing"},
      {"hideFinishedConstruction", "sketch", "Opening and finishing"},
      {"lookAtSketchOnOpen", "sketch", "Opening and finishing"},
      {"fitOnSketchEdit", "sketch", "Opening and finishing"},
      {"fitOnSketchCreation", "sketch", "Opening and finishing"}, // mitcad#8197
      {"sketchFitZoom", "sketch", "Opening and finishing"},
      {"sketchCircleDimension", "sketch", "Dimensions and values"},
      {"sketchHintPauseKey", "sketch", "Drawing"},
      {"sketchSnapToAlignmentGuides", "sketch", "Drawing"},
      {"constrainedCustomStyle", "sketch", "Look"},
      {"constrainedColor", "sketch", "Look"},
      {"constrainedLineWidth", "sketch", "Look"},
      {"constructionColor", "sketch", "Look"},
      {"projectedLineWidth", "sketch", "Look"},
      {"sketchFadeBodies", "sketch", "Look"},
      {"sketchValueFieldCharacters", "sketch", "Dimensions and values"},
      {"showViewportSize", "sketch", "Look"},
      {"preferencesTrimSketchLengths", "sketch", "Dimensions and values"},
      {"preferencesSketchAngleDecimals", "sketch", "Dimensions and values"},
      {"preferencesTrimSketchAngles", "sketch", "Dimensions and values"},
      {"showSketchPoints", "sketch", "Look"},
      {"showCenterPoints", "sketch", "Look"},
      {"showAutoselectAfterSketching", "sketch", "Drawing"},
      {"linkProjectedGeometry", "sketch", "Drawing"},
      {"addConstraintsWhileDrawing", "sketch", "Drawing"},
      {"darkValueFields", "sketch", "Dimensions and values"},
      // The form "assembly".
      {"preferencesJointComponent", "assembly", "Joints and motion links"},
      {"preferencesKindNaming", "assembly", "Joints and motion links"},
      {"preferencesComponentActivationAction", "assembly", "Components"},
      {"preferencesLinkedRowEditInPlace", "assembly", "Components"},
      {"preferencesLinkedRowAndGroundedRow", "assembly", "Components"},
      {"preferencesWarnNoGroundedComponent", "assembly", "Components"},
      {"warnAfterDrag", "assembly", "Components"},
      {"missingFileFolders", "assembly", "Folders"},
      {"boardModelFolders", "assembly", "Folders"},
      // The form "display".
      {"preferencesCamera", "view3d", "Camera"},
      {"preferencesViewportAntialiasing", "graphics", "Rendering"},
      {"preferencesCubeProjection", "view3d", "Orientation cube"},
      {"preferencesOrientationCube", "view3d", "Orientation cube"},
      {"preferencesCompactView", "appearance", "Layout"},
      {"preferencesFocalLength", "view3d", "Camera"},
      {"preferencesFocalLengthSlider", "view3d", "Camera"},
      {"preferencesAnaglyphFocalLength", "view3d", "Camera"},
      {"preferencesAnaglyphFocalLengthSlider", "view3d", "Camera"},
      {"preferencesStereoDepth", "view3d", "Camera"},
      {"preferencesStereoConvergence", "view3d", "Camera"},
      {"preferencesBackground", "view3d", "Environment"},
      {"selectionColor", "appearance", "Colors"},
      {"selectedLineWidth", "appearance", "Colors"},
      {"text:Custom top:", "view3d", "Environment"},
      {"text:Custom bottom:", "view3d", "Environment"},
      {"hoverColor", "appearance", "Colors"},
      {"preferencesHiddenEdgeStyle", "view3d", "Edges and bodies"},
      {"bodyEdgeColor", "view3d", "Edges and bodies"},
      {"preferencesBodyEdgeWidth", "view3d", "Edges and bodies"},
      {"selectedFaceColor", "appearance", "Colors"},
      {"preferencesBodyEdgeIgnoreAppearances", "view3d", "Edges and bodies"},
      {"renderDevice", "graphics", "Rendering"},
      {"renderDeviceNote", "graphics", "Rendering"},
      {"renderWorker", "graphics", "Rendering"},
      {"renderUseNote", "graphics", "Rendering"},
      {"preferencesTheme", "appearance", "Theme"},
      {"preferencesDarkBrightness", "appearance", "Theme"},
      {"preferencesInterfaceSize", "appearance", "Size and font"},
      {"interfaceSizeNote", "appearance", "Size and font"},
      {"preferencesTextSize", "appearance", "Size and font"},
      {"preferencesIconSize", "appearance", "Size and font"},
      {"preferencesPanelIconSame", "appearance", "Size and font"},
      {"preferencesPanelIconSize", "appearance", "Size and font"},
      {"preferencesSystemFont", "appearance", "Size and font"},
      {"preferencesFontFamily", "appearance", "Size and font"},
      {"layout", "appearance", "Layout"},
      {"timelinePresentation", "browser", "Timeline"},
      {"browserRowSpacing", "browser", "Browser"},
      {"historyRowSpacing", "browser", "Timeline"},
      {"messageBandHints", "appearance", "Pointer and hints"},
      {"sketchStepsPlace", "browser", "Timeline"},
      {"quickAccessVisible", "appearance", "Menus and toolbars"},
      {"ribbonLabels", "appearance", "Menus and toolbars"},
      {"restoreDefaultLayout", "appearance", "Menus and toolbars"},
      {"panelLayoutList", "appearance", "Layout"},
      {"menuBarVisible", "appearance", "Menus and toolbars"},
      {"boostVisible", "appearance", "Menus and toolbars"},
      {"discordVisible", "appearance", "Menus and toolbars"},
      {"windowMenuBarVisible", "appearance", "Menus and toolbars"},
      {"browserBackground", "browser", "Browser"},
      {"browserRowsShare", "browser", "Browser"},
      {"browserActivatePlace", "browser", "Browser"},
      {"browserEyePlace", "browser", "Browser"},
      {"browserBackgroundNote", "browser", "Browser"},
      {"ghostInactive", "browser", "Active component"},
      {"inactiveOpacity", "browser", "Active component"}, // mitcad#8085
      {"activePickPriority", "design", "Picking"},
      {"browserHighlightActive", "browser", "Active component"},
      {"componentPalette", "appearance", "Colors"},
      {"preferencesTransparency", "view3d", "Edges and bodies"},
      {"navigationBar", "view3d", "In the view"},
      {"highContrastPointer", "appearance", "Pointer and hints"},
      {"sketchPenPointer", "sketch", "Pointer"},
      {"sketchPrecisionCross", "sketch", "Pointer"},
      // Rows added on dev after the pages were laid out (mitcad#5804,
      // mitcad#5897, mitcad#6253).
      {"sketchDimensionText", "sketch", "Dimensions and values"},
      {"sketchRememberVariants", "sketch", "Drawing"},
      {"sketchShareVariants", "sketch", "Drawing"},
      {"projectBodyReferencesAsConstruction", "sketch", "Drawing"},
      {"messageBandTime", "appearance", "Pointer and hints"},
      {"alwaysShowCorners", "drawings", "Corners"},
      {"cornerDotSize", "drawings", "Corners"},
      {"classicDraftSelection", "drawings", "Selection"},
      {"drawingViewPreviews", "drawings", "Views"},
      {"draftModelBackground", "drawings", "Backgrounds"},
      {"draftPaper", "drawings", "Backgrounds"},
      {"draftWorkspaceBackground", "drawings", "Backgrounds"},
      {"warningsAtCursor", "appearance", "Pointer and hints"},
      {"warningsAtCursorTime", "appearance", "Pointer and hints"},
      {"warningsAtCursorPosition", "appearance", "Pointer and hints"},
      {"selectionCardFields", "selection_card", "Lines shown"},
      {"preferencesSmallCircles", "view3d", "Edges and bodies"},
      {"originSize", "view3d", "Origin and planes"},
      {"planeColor", "view3d", "Origin and planes"},
      {"screenCalibration", "view3d", "Screen"},
      {"preferencesLightSources", "view3d", "Light sources"},
      {"timelineDragOut", "browser", "Timeline"}, // mitcad#6989
  };
  return places;
}

// The pages before mitcad#5812 and where their settings are now. The ids
// of the pages kept are their own pages.
const std::vector<PreferencePageAlias>& preferencePageAliases() {
  static const std::vector<PreferencePageAlias> aliases{
      {"display",
       {"appearance", "view3d", "browser", "graphics", "drawings", "extrude", "selection_card", "design", "sketch"}},
      {"general", {"general", "files", "design", "extrude", "browser", "appearance", "view3d"}},
  };
  return aliases;
}

const PreferencePage* findPreferencePage(const QString& id) {
  for (const PreferencePage& page : allPreferencePages()) {
    if (id == QLatin1String(page.id)) {
      return &page;
    }
  }
  return nullptr;
}

QString preferencePageOfRow(const QString& key) {
  for (const PreferenceRowPlace& place : preferenceRowPlaces()) {
    if (key == QLatin1String(place.key)) {
      return QLatin1String(place.page);
    }
  }
  return QString();
}

QString resolvePreferencePage(const QString& id, const QString& setting) {
  const QString settingPage = setting.isEmpty() ? QString() : preferencePageOfRow(setting);
  for (const PreferencePageAlias& alias : preferencePageAliases()) {
    if (id != QLatin1String(alias.id)) {
      continue;
    }
    for (const char* page : alias.pages) {
      if (!settingPage.isEmpty() && settingPage == QLatin1String(page)) {
        return settingPage;
      }
    }
    // An alias whose own id is still a page ("general") opens it.
    if (findPreferencePage(id) != nullptr) {
      return id;
    }
    return alias.pages.empty() ? QString() : QString::fromLatin1(alias.pages.front());
  }
  return findPreferencePage(id) != nullptr ? id : QString();
}

QStringList preferencePageKeywords(const PreferencePage& page) {
  QStringList keywords = QString::fromLatin1(page.keywords).split(QLatin1Char(' '), Qt::SkipEmptyParts);
  for (QString& keyword : keywords) {
    keyword.replace(QLatin1Char('_'), QLatin1Char(' '));
  }
  return keywords;
}

QString preferencePageDescription(const PreferencePage& page) {
  return QCoreApplication::translate("View", page.description);
}

QString preferencePageNote(const QString& page) {
  if (page == QLatin1String("extrude")) {
    return QCoreApplication::translate(
               "View", "Default distance and Use drop-down lists for command options are on the Design page.") +
           QLatin1Char(' ') +
           QCoreApplication::translate("View", "Command panel icon size is on the Appearance page.");
  }
  return QString();
}

QStringList preferenceRowKeys(const QWidget* widget) {
  QStringList keys;
  if (widget == nullptr) {
    return keys;
  }
  if (!widget->objectName().isEmpty()) {
    keys << widget->objectName();
  }
  for (const QWidget* child : widget->findChildren<QWidget*>()) {
    if (!child->objectName().isEmpty()) {
      keys << child->objectName();
    }
  }
  return keys;
}

namespace {

// A setting of a row: the row's items between two gaps of kSettingGap or
// more (the whole field when the row is not split).
struct RowPart {
  std::vector<QLayoutItem*> items; // of the row's box, in order
  std::vector<int> stretches;      // each item's stretch in the box
  QStringList keys;                // object names, in order
  QStringList texts;               // the label's and a button's text
  QLabel* lead = nullptr;          // a label of its own leading the part
  bool noteOnly = true;            // only labels without a buddy
  QString page;
  QString section;
};

void keysOf(QLayoutItem* item, RowPart& part) {
  if (item == nullptr) {
    return;
  }
  if (QWidget* widget = item->widget()) {
    part.keys << preferenceRowKeys(widget);
    const auto* label = qobject_cast<const QLabel*>(widget);
    if (label == nullptr || label->buddy() != nullptr) {
      part.noteOnly = false;
    }
    if (const auto* button = qobject_cast<const QAbstractButton*>(widget)) {
      part.texts << button->text();
    }
  } else if (QLayout* layout = item->layout()) {
    for (int i = 0; i < layout->count(); ++i) {
      keysOf(layout->itemAt(i), part);
    }
  }
}

bool isSettingGap(QLayoutItem* item) {
  QSpacerItem* spacer = item != nullptr ? item->spacerItem() : nullptr;
  return spacer != nullptr && !(spacer->expandingDirections() & Qt::Horizontal) &&
         spacer->sizeHint().width() >= kSettingGap;
}

bool isStretch(QLayoutItem* item) {
  QSpacerItem* spacer = item != nullptr ? item->spacerItem() : nullptr;
  return spacer != nullptr && (spacer->expandingDirections() & Qt::Horizontal);
}

QHBoxLayout* horizontalBox(QLayoutItem* field) {
  auto* box = field != nullptr ? qobject_cast<QHBoxLayout*>(field->layout()) : nullptr;
  return box;
}

QString sectionKey(const QString& page, const QString& section) {
  return page + QLatin1Char('\n') + section;
}

// The page a form's rows go to when the table has no place for them.
QString fallbackPage(const QString& form) {
  if (form == QLatin1String("display")) {
    return QStringLiteral("appearance");
  }
  return form;
}

QString lastSectionOf(const QString& page) {
  QString last;
  for (const PreferenceSection& section : preferenceSections()) {
    if (page == QLatin1String(section.page) && !section.standalone) {
      last = QLatin1String(section.title);
    }
  }
  return last;
}

class Composer {
public:
  explicit Composer(bool pane) : m_pane(pane) {
    for (const PreferenceRowPlace& place : preferenceRowPlaces()) {
      const QString key = QLatin1String(place.key);
      const std::pair<QString, QString> where{QLatin1String(place.page), QLatin1String(place.section)};
      if (key.startsWith(QLatin1String("text:"))) {
        const QByteArray source = QByteArray(place.key).mid(5);
        m_texts.insert(QCoreApplication::translate("mitcad::ViewController", source.constData()), where);
      } else {
        m_keys.insert(key, where);
      }
    }
  }

  // Moves every row of `form` (of the form `origin`) to its sections.
  void takeForm(const QString& origin, QWidget* holder) {
    auto* form = holder != nullptr ? qobject_cast<QFormLayout*>(holder->layout()) : nullptr;
    if (form == nullptr) {
      return;
    }
    QString previousPage = fallbackPage(origin);
    QString previousSection = lastSectionOf(previousPage);
    while (form->rowCount() > 0) {
      const bool spanning = form->itemAt(0, QFormLayout::SpanningRole) != nullptr;
      const QFormLayout::TakeRowResult taken = form->takeRow(0);
      QWidget* label = nullptr;
      if (taken.labelItem != nullptr) {
        label = taken.labelItem->widget();
        delete taken.labelItem; // the wrapper; the label stays
      }
      QLayoutItem* field = taken.fieldItem;
      if (field == nullptr) {
        if (label != nullptr) {
          label->hide();
          m_leftOver[origin] << label;
        }
        continue;
      }
      std::vector<RowPart> parts = split(field, qobject_cast<QLabel*>(label));
      for (RowPart& part : parts) {
        place(part, origin, previousPage, previousSection);
        previousPage = part.page;
        previousSection = part.section;
      }
      addRow(label, field, spanning, parts);
      if (m_firstPage.value(origin).isEmpty() && !parts.empty()) {
        m_firstPage.insert(origin, parts.front().page);
      }
    }
  }

  QFormLayout* formOf(const QString& page, const QString& section) {
    const QString key = sectionKey(page, section);
    if (QFormLayout* form = m_forms.value(key)) {
      return form;
    }
    auto* box = new QGroupBox(QCoreApplication::translate("View", section.toLatin1().constData()));
    box->setObjectName(QStringLiteral("preferencesSection"));
    // Not a setting: the search does not count it (PreferencesSearch).
    box->setProperty("preferencesSection", true);
    box->setFlat(m_pane);
    auto* form = new QFormLayout(box);
    if (m_pane) {
      form->setFormAlignment(Qt::AlignLeft | Qt::AlignTop);
    }
    m_boxes.insert(key, box);
    m_forms.insert(key, form);
    return form;
  }

  QWidget* standaloneOf(const QString& page, const QString& section) const {
    return m_standalone.value(sectionKey(page, section));
  }
  QGroupBox* boxOf(const QString& page, const QString& section) const {
    return m_boxes.value(sectionKey(page, section));
  }
  QString firstPageOf(const QString& origin) const { return m_firstPage.value(origin); }
  QList<QWidget*> leftOver(const QString& origin) const { return m_leftOver.value(origin); }

private:
  // The parts of a row: its box split at the gaps between settings, else
  // the whole field.
  std::vector<RowPart> split(QLayoutItem* field, QLabel* rowLabel) const {
    std::vector<RowPart> parts;
    QHBoxLayout* box = horizontalBox(field);
    if (box == nullptr) {
      RowPart part;
      keysOf(field, part);
      if (rowLabel != nullptr) {
        part.texts.prepend(rowLabel->text());
      }
      parts.push_back(std::move(part));
      return parts;
    }
    parts.emplace_back();
    for (int i = 0; i < box->count(); ++i) {
      QLayoutItem* item = box->itemAt(i);
      if (isSettingGap(item)) {
        if (!parts.back().items.empty()) {
          parts.emplace_back();
        }
        continue;
      }
      if (isStretch(item)) {
        continue;
      }
      RowPart& part = parts.back();
      if (part.items.empty()) {
        if (auto* lead = qobject_cast<QLabel*>(item->widget())) {
          if (lead->buddy() != nullptr) {
            part.lead = lead;
            part.texts << lead->text();
          }
        }
      }
      part.items.push_back(item);
      part.stretches.push_back(box->stretch(i));
      keysOf(item, part);
    }
    if (parts.back().items.empty()) {
      parts.pop_back();
    }
    if (!parts.empty() && rowLabel != nullptr) {
      parts.front().texts.prepend(rowLabel->text());
    }
    return parts;
  }

  void place(RowPart& part, const QString& origin, const QString& previousPage, const QString& previousSection) {
    for (const QString& key : part.keys) {
      const auto found = m_keys.constFind(key);
      if (found != m_keys.constEnd()) {
        part.page = found->first;
        part.section = found->second;
        return;
      }
    }
    for (const QString& text : part.texts) {
      const auto found = m_texts.constFind(text);
      if (found != m_texts.constEnd()) {
        part.page = found->first;
        part.section = found->second;
        return;
      }
    }
    if (part.noteOnly) {
      // A note goes with the setting before it.
      part.page = previousPage;
      part.section = previousSection;
      return;
    }
    part.page = fallbackPage(origin);
    part.section = lastSectionOf(part.page);
    qWarning().noquote() << QStringLiteral("Preferences row not placed: %1: %2 (keys %3)")
                                .arg(origin, part.texts.value(0), part.keys.join(QLatin1Char(',')));
  }

  // The row added again where its parts go: whole when they all go to one
  // section, else a row for each section with the parts that go there.
  void addRow(QWidget* label, QLayoutItem* field, bool spanning, const std::vector<RowPart>& parts) {
    if (parts.empty()) {
      return;
    }
    const RowPart& first = parts.front();
    const bool whole = std::all_of(parts.begin(), parts.end(), [&first](const RowPart& part) {
      return part.page == first.page && part.section == first.section;
    });
    if (whole || horizontalBox(field) == nullptr) {
      if (isStandalone(first.page, first.section) && field->widget() != nullptr) {
        m_standalone.insert(sectionKey(first.page, first.section), field->widget());
        if (label != nullptr) {
          label->hide();
        }
        delete field;
        return;
      }
      addField(formOf(first.page, first.section), label, field, spanning);
      return;
    }
    QHBoxLayout* box = horizontalBox(field);
    // Every item out of the box, the parts' own kept and the gaps and the
    // stretch dropped; the box keeps the first part's section.
    bool trailingStretch = false;
    while (box->count() > 0) {
      QLayoutItem* item = box->itemAt(0);
      trailingStretch = isStretch(item);
      box->takeAt(0);
      bool kept = false;
      for (const RowPart& part : parts) {
        kept = kept || std::find(part.items.begin(), part.items.end(), item) != part.items.end();
      }
      if (!kept) {
        delete item; // a gap or a stretch
      }
    }
    // The sections in the order of their first part.
    std::vector<std::pair<QString, QString>> order;
    for (const RowPart& part : parts) {
      const std::pair<QString, QString> where{part.page, part.section};
      if (std::find(order.begin(), order.end(), where) == order.end()) {
        order.push_back(where);
      }
    }
    for (const auto& where : order) {
      const bool firstSection = where.first == first.page && where.second == first.section;
      QHBoxLayout* into = firstSection ? box : new QHBoxLayout;
      QWidget* rowLabel = firstSection ? label : nullptr;
      bool any = false;
      for (const RowPart& part : parts) {
        if (part.page != where.first || part.section != where.second) {
          continue;
        }
        for (std::size_t i = 0; i < part.items.size(); ++i) {
          QLayoutItem* item = part.items[i];
          if (!firstSection && !any && rowLabel == nullptr && part.lead != nullptr && item->widget() == part.lead) {
            rowLabel = part.lead; // the part's label is the new row's
            delete item;
            continue;
          }
          if (any && i == 0) {
            into->addSpacing(kSettingGap);
          }
          if (QLayout* inner = item->layout()) {
            into->addLayout(inner, part.stretches[i]); // the box's child again
          } else {
            into->addItem(item);
            into->setStretch(into->count() - 1, part.stretches[i]);
          }
          any = true;
        }
      }
      if (trailingStretch) {
        into->addStretch(1);
      }
      QFormLayout* form = formOf(where.first, where.second);
      if (rowLabel != nullptr) {
        form->addRow(rowLabel, into);
      } else if (firstSection && !spanning) {
        form->addRow(static_cast<QWidget*>(nullptr), into);
      } else if (m_pane) {
        // A row of only a control in a pane: in the field column, as
        // ViewController's control() puts it.
        form->addRow(static_cast<QWidget*>(nullptr), into);
      } else {
        form->addRow(into);
      }
    }
  }

  static void addField(QFormLayout* form, QWidget* label, QLayoutItem* field, bool spanning) {
    if (QLayout* layout = field->layout()) {
      if (spanning) {
        form->addRow(layout);
      } else {
        form->addRow(label, layout);
      }
      return;
    }
    QWidget* widget = field->widget();
    delete field; // the wrapper; the widget stays
    if (widget == nullptr) {
      return;
    }
    if (spanning) {
      form->addRow(widget);
    } else {
      form->addRow(label, widget);
    }
  }

  static bool isStandalone(const QString& page, const QString& section) {
    for (const PreferenceSection& candidate : preferenceSections()) {
      if (page == QLatin1String(candidate.page) && section == QLatin1String(candidate.title)) {
        return candidate.standalone;
      }
    }
    return false;
  }

  bool m_pane = false;
  QHash<QString, std::pair<QString, QString>> m_keys;
  QHash<QString, std::pair<QString, QString>> m_texts;
  QHash<QString, QFormLayout*> m_forms;
  QHash<QString, QGroupBox*> m_boxes;
  QHash<QString, QWidget*> m_standalone;
  QHash<QString, QString> m_firstPage;
  QHash<QString, QList<QWidget*>> m_leftOver;
};

// The page's name and its one line, side by side on their baseline: one
// line of the page's height, so that the pages whose list takes the
// height left (Navigation's bindings table) keep their list's minimum in
// the lowest window that fits a 1366 x 768 screen. A narrow page wraps the
// line under its own start.
QWidget* pageHeader(const PreferencePage& page) {
  auto* header = new QWidget;
  header->setObjectName(QStringLiteral("preferencesPageHeader"));
  auto* row = new QHBoxLayout(header);
  row->setContentsMargins(0, 0, 0, 0);
  row->setSpacing(kSettingGap);
  auto* title = new QLabel(QCoreApplication::translate("View", page.name));
  title->setObjectName(QStringLiteral("preferencesPageTitle"));
  QFont font = title->font();
  font.setBold(true);
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * 1.2);
  }
  title->setFont(font);
  auto* line = new QLabel(preferencePageDescription(page));
  line->setObjectName(QStringLiteral("preferencesPageDescription"));
  line->setWordWrap(true);
  // Both at the top, the line lowered by the difference of the fonts'
  // ascents: their first lines share a baseline.
  const int lift = QFontMetrics(font).ascent() - QFontMetrics(line->font()).ascent();
  line->setContentsMargins(0, std::max(0, lift), 0, 0);
  row->addWidget(title, 0, Qt::AlignTop);
  row->addWidget(line, 1, Qt::AlignTop);
  return header;
}

const char* const kFormOrigins[] = {"general", "sketch", "assembly", "display"};

void collectTabOrder(QLayout* layout, QList<QWidget*>& order);

// The controls of `item` in the order they are drawn: the item's own
// widget when Tab stops at it, then what its layout holds.
void collectTabOrderOfItem(QLayoutItem* item, QList<QWidget*>& order) {
  if (item == nullptr) {
    return;
  }
  if (QLayout* inner = item->layout()) {
    collectTabOrder(inner, order);
    return;
  }
  QWidget* widget = item->widget();
  if (widget == nullptr) {
    return;
  }
  if ((widget->focusPolicy() & Qt::TabFocus) != 0) {
    order.append(widget);
  }
  if (QLayout* inner = widget->layout()) {
    collectTabOrder(inner, order);
  }
}

// The controls of `layout` top to bottom and left to right: a form by its
// rows, a grid by its cells, any other layout by its items.
void collectTabOrder(QLayout* layout, QList<QWidget*>& order) {
  if (auto* form = qobject_cast<QFormLayout*>(layout)) {
    for (int row = 0; row < form->rowCount(); ++row) {
      for (const QFormLayout::ItemRole role :
           {QFormLayout::LabelRole, QFormLayout::FieldRole, QFormLayout::SpanningRole}) {
        collectTabOrderOfItem(form->itemAt(row, role), order);
      }
    }
    return;
  }
  if (auto* grid = qobject_cast<QGridLayout*>(layout)) {
    std::vector<std::tuple<int, int, int>> cells; // row, column, index
    for (int index = 0; index < grid->count(); ++index) {
      int row = 0;
      int column = 0;
      int rowSpan = 0;
      int columnSpan = 0;
      grid->getItemPosition(index, &row, &column, &rowSpan, &columnSpan);
      cells.emplace_back(row, column, index);
    }
    std::sort(cells.begin(), cells.end());
    for (const auto& cell : cells) {
      collectTabOrderOfItem(grid->itemAt(std::get<2>(cell)), order);
    }
    return;
  }
  for (int index = 0; index < layout->count(); ++index) {
    collectTabOrderOfItem(layout->itemAt(index), order);
  }
}

// Tab goes down a composed page as it is drawn, section by section. The
// rows came from several forms, where they were made in another order
// (the General form's Import tolerance before Default units for new
// designs), and a moved widget keeps its place in the focus chain.
void orderTabsAsDrawn(QLayout* column) {
  QList<QWidget*> order;
  collectTabOrder(column, order);
  for (int index = 1; index < order.size(); ++index) {
    QWidget::setTabOrder(order.at(index - 1), order.at(index));
  }
}

} // namespace

QHash<QString, QWidget*> composePreferencePages(const QHash<QString, QWidget*>& forms, bool pane) {
  Composer composer(pane);
  for (const char* origin : kFormOrigins) {
    composer.takeForm(QLatin1String(origin), forms.value(QLatin1String(origin)));
  }
  QHash<QString, QWidget*> bodies;
  for (const PreferencePage& page : allPreferencePages()) {
    const QString id = QLatin1String(page.id);
    // A page of sections, or a page made whole by its own widget.
    bool composed = false;
    for (const PreferenceSection& section : preferenceSections()) {
      composed = composed || id == QLatin1String(section.page);
    }
    QWidget* whole = composed ? nullptr : forms.value(id);
    if (!composed && whole == nullptr) {
      continue; // a page this run does not have (MitCad Cloud's)
    }
    auto* body = new QWidget;
    body->setObjectName(QStringLiteral("preferencesPage-%1").arg(id));
    auto* column = new QVBoxLayout(body);
    column->setContentsMargins(0, 0, 0, 0);
    column->addWidget(pageHeader(page));
    if (whole != nullptr) {
      // A page made whole: its own group, under the header that names it.
      if (auto* box = qobject_cast<QGroupBox*>(whole)) {
        if (pane) {
          box->setTitle(QString());
          box->setFlat(true);
        } else if (box->title() == QCoreApplication::translate("View", page.name)) {
          // The header names the page: no title, and no frame around the
          // whole page nor its inset, as in a pane (the height a page whose
          // list fills it needs in the lowest window).
          box->setTitle(QString());
          box->setFlat(true);
          if (QLayout* layout = whole->layout()) {
            layout->setContentsMargins(0, 0, 0, 0);
          }
        }
        if (box->isFlat()) {
          // Nothing drawn around the page: its first control (Navigation's
          // tabs) keeps enough room under the header without the column's
          // spacing, which the bindings table needs in the lowest window.
          column->setSpacing(0);
        }
      }
      if (pane) {
        if (auto* form = qobject_cast<QFormLayout*>(whole->layout())) {
          form->setContentsMargins(0, 0, 0, 0);
          form->setFormAlignment(Qt::AlignLeft | Qt::AlignTop);
        }
      }
      column->addWidget(whole, 1);
    } else {
      for (const PreferenceSection& section : preferenceSections()) {
        if (id != QLatin1String(section.page)) {
          continue;
        }
        const QString title = QLatin1String(section.title);
        if (QWidget* alone = composer.standaloneOf(id, title)) {
          column->addWidget(alone);
        } else if (QGroupBox* box = composer.boxOf(id, title)) {
          column->addWidget(box);
        }
      }
      const QString note = preferencePageNote(id);
      if (!note.isEmpty()) {
        auto* noteLabel = new QLabel(note);
        noteLabel->setObjectName(QStringLiteral("preferencesPageNote"));
        noteLabel->setWordWrap(true);
        // Quiet, not greyed: a disabled label's text is too faint to read
        // (mitcad#6407).
        setRoleStyleSheet(noteLabel, ColorRole::TextSecondary);
        column->addWidget(noteLabel);
      }
      orderTabsAsDrawn(column);
    }
    bodies.insert(id, body);
  }
  // The forms' emptied widgets (and whatever else they hold), hidden, in the
  // first page that took a row of theirs, which owns them from now on.
  for (const char* origin : kFormOrigins) {
    QWidget* emptied = forms.value(QLatin1String(origin));
    if (emptied == nullptr) {
      continue;
    }
    QWidget* owner = bodies.value(composer.firstPageOf(QLatin1String(origin)));
    if (owner == nullptr) {
      owner = bodies.value(fallbackPage(QLatin1String(origin)));
    }
    if (owner != nullptr && emptied->parentWidget() == nullptr) {
      emptied->hide();
      emptied->setParent(owner);
      emptied->hide();
    }
    for (QWidget* left : composer.leftOver(QLatin1String(origin))) {
      if (owner != nullptr && left->parentWidget() == nullptr) {
        left->setParent(owner);
        left->hide();
      }
    }
  }
  return bodies;
}

} // namespace mitcad
