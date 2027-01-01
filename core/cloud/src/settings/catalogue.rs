// SPDX-License-Identifier: MIT
//! The catalogue of the application's settings for the settings sync
//! (mitcad#1959): every key the application writes, with its class. Only a
//! key of the class [`Class::Synced`] is ever sent; a key that is not in
//! the catalogue stays on the computer, and a test
//! (`tests/settings_catalogue.rs`) scans `app/` and fails on a key without
//! a row here, so that a new setting is classified when it is added.
//!
//! A row's key ending in `/`, `.` or `*` stands for every key that starts
//! with it (the `*` left out); the first row that matches decides, so an
//! exception stands before its group.

use std::collections::HashMap;
use std::sync::OnceLock;

/// What may happen to a setting.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Class {
    /// Synced with the profile, in its category.
    Synced,
    /// This computer's own: window places, folders, caches, recent files.
    Device,
    /// A secret, or an address that may hold one: never sent, never logged.
    Secret,
}

/// How a value is written in the profile's document. A stored value that
/// is not of its kind goes as text, so no value is lost.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Switch,
    Number,
    Text,
    List,
    /// A group whose settings differ in kind: each by how it is written, a
    /// yes or no as a switch, a number as one, anything else as text.
    Any,
    /// The library sources: addresses only, no folder and no address with
    /// a password or token in it ([`super::values`]).
    Libraries,
}

/// A category the user turns on per profile. The ids are the service's
/// (its default categories are all of them but `layout`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Category {
    pub id: &'static str,
    pub name: &'static str,
    /// On in a new profile.
    pub default_on: bool,
}

pub const CATEGORIES: &[Category] = &[
    category("appearance", "Appearance and theme", true),
    category("view", "View and navigation", true),
    category("units", "Units and defaults", true),
    category("shortcuts", "Keyboard shortcuts", true),
    category("commands", "Toolbars and commands", true),
    category("sketch", "Sketch", true),
    category("drawing", "Drawings", true),
    category("assembly", "Assembly", true),
    category("libraries", "Library addresses", true),
    category("templates", "Drawing templates and title blocks", true),
    category("materials", "Appearance and material libraries", true),
    category("layout", "Panel layout, without window positions", false),
];

const fn category(id: &'static str, name: &'static str, default_on: bool) -> Category {
    Category {
        id,
        name,
        default_on,
    }
}

/// One row of the catalogue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rule {
    pub key: &'static str,
    pub class: Class,
    /// Empty for a key that is not synced.
    pub category: &'static str,
    pub kind: Kind,
    /// The setting's name for people, as Preferences names it.
    pub label: &'static str,
    /// Takes effect at the next start.
    pub restart: bool,
}

impl Rule {
    /// Stands for every key with its prefix.
    pub fn is_prefix(&self) -> bool {
        self.key.ends_with(['/', '.', '*'])
    }

    pub fn matches(&self, key: &str) -> bool {
        if self.is_prefix() {
            let prefix = self.key.trim_end_matches('*');
            key.len() > prefix.len() && key.starts_with(prefix)
        } else {
            key == self.key
        }
    }
}

const fn synced(
    category: &'static str,
    kind: Kind,
    key: &'static str,
    label: &'static str,
) -> Rule {
    Rule {
        key,
        class: Class::Synced,
        category,
        kind,
        label,
        restart: false,
    }
}

const fn restart(
    category: &'static str,
    kind: Kind,
    key: &'static str,
    label: &'static str,
) -> Rule {
    Rule {
        restart: true,
        ..synced(category, kind, key, label)
    }
}

const fn device(key: &'static str) -> Rule {
    Rule {
        key,
        class: Class::Device,
        category: "",
        kind: Kind::Text,
        label: "",
        restart: false,
    }
}

const fn secret(key: &'static str) -> Rule {
    Rule {
        class: Class::Secret,
        ..device(key)
    }
}

use Kind::{Any, Libraries, List, Number, Switch, Text};

/// Every setting of the application.
pub const RULES: &[Rule] = &[
    // Secrets, and what may hold one: AI services' addresses and choices,
    // live brokers' addresses, report addresses.
    secret("chat/api/"),
    secret("chat/api"),
    secret("live/brokers/"),
    secret("live/brokers"),
    secret("remote/defaultBroker"),
    secret("cloud/service"),
    // Appearance and theme.
    synced("appearance", Text, "appearance/theme", "Theme"),
    restart("appearance", Text, "interface/language", "Language"),
    restart(
        "appearance",
        Number,
        "appearance/interfaceSize",
        "Interface size",
    ),
    restart("appearance", Text, "appearance/textSize", "Text size"),
    restart("appearance", Text, "appearance/iconSize", "Icon size"),
    restart(
        "appearance",
        Text,
        "appearance/commandPanelIconSize",
        "Command panel icon size",
    ),
    restart("appearance", Text, "appearance/fontFamily", "Font"),
    restart("appearance", Text, "appearance/layout", "Layout"),
    synced(
        "appearance",
        Text,
        "appearance/ribbonLabels",
        "Toolbar labels",
    ),
    synced(
        "appearance",
        Switch,
        "appearance/boostButton",
        "Boost button",
    ),
    synced(
        "appearance",
        Switch,
        "appearance/discordButton",
        "Discord button",
    ),
    synced(
        "appearance",
        Text,
        "appearance/browserBackground",
        "Browser background",
    ),
    synced(
        "appearance",
        Number,
        "appearance/browserRowsShare",
        "Browser rows' share of the view",
    ),
    synced(
        "appearance",
        Text,
        "appearance/componentPalette",
        "Component colors",
    ),
    synced(
        "appearance",
        Text,
        "appearance/componentCustomColors",
        "Custom component colors",
    ),
    synced("appearance", Text, "view/selectionColor", "Selection color"),
    synced(
        "appearance",
        Number,
        "view/selectedLineWidth",
        "Selected line width",
    ),
    synced(
        "appearance",
        Text,
        "view/selectedFaceColor",
        "Selected face color",
    ),
    synced("appearance", Text, "view/hoverColor", "Hover color"),
    synced("appearance", Switch, "view/menuBar", "Menu bar"),
    synced(
        "appearance",
        Switch,
        "view/windowMenuBar",
        "Menu bar in windows",
    ),
    synced("appearance", Switch, "menus/sort", "Sort menus by name"),
    synced(
        "appearance",
        Switch,
        "view/highContrastPointer",
        "High-contrast pointer",
    ),
    synced(
        "appearance",
        Switch,
        "view/messageBandHints",
        "Hints in the message band",
    ),
    synced(
        "appearance",
        Text,
        "view/messageBandTime",
        "Keep messages in the band",
    ),
    synced(
        "appearance",
        Any,
        "view/pointerWarnings/",
        "Warnings at the pointer",
    ),
    synced(
        "appearance",
        Switch,
        "view/showVersion",
        "Version in the view",
    ),
    synced("appearance", Switch, "view/compactView", "Compact view"),
    device("appearance/nativeMacInterface"),
    device("appearance/browserCardWidth"),
    // View and navigation.
    synced("view", Text, "view/navigationScheme", "Navigation scheme"),
    synced("view", Text, "view/navigationPreset", "Navigation preset"),
    synced("view", Text, "view/navigation", "Navigation"),
    synced(
        "view",
        Text,
        "view/navigationBindings",
        "Navigation bindings",
    ),
    synced("view", Switch, "view/zoomToCursor", "Zoom to cursor"),
    synced("view", Switch, "view/reverseZoom", "Reverse zoom"),
    synced("view", Switch, "view/constrainedOrbit", "Constrained orbit"),
    synced("view", Text, "view/orbitStyle", "Orbit style"),
    synced("view", Switch, "view/animate", "Smooth transitions"),
    synced("view", Number, "view/orbitSpeed", "Orbit speed"),
    synced("view", Number, "view/panSpeed", "Pan speed"),
    synced("view", Number, "view/zoomSpeed", "Zoom speed"),
    synced("view", Number, "view/trackpadSpeed", "Trackpad speed"),
    synced(
        "view",
        Switch,
        "view/reversePanHorizontal",
        "Reverse horizontal pan",
    ),
    synced(
        "view",
        Switch,
        "view/reversePanVertical",
        "Reverse vertical pan",
    ),
    synced(
        "view",
        Switch,
        "view/reverseScrollOrbit",
        "Reverse scroll orbit",
    ),
    synced("view", Text, "view/orbitCenter", "Orbit center"),
    synced("view", Number, "view/turnStep", "Arrow key step"),
    synced(
        "view",
        Switch,
        "view/keepZoomOnFaces",
        "Keep the zoom on faces",
    ),
    synced("view", Number, "view/turntableSpeed", "Turntable speed"),
    synced("view", Any, "mouseGestures/", "Mouse gestures"),
    synced(
        "view",
        Switch,
        "view/middleClickAccepts",
        "Middle click accepts",
    ),
    synced("view", Switch, "view/orbitEdgeRoll", "Roll near the edge"),
    // The switch itself (mitcad#6362): the group's row takes only longer keys.
    synced("view", Switch, "view/spaceMouse", "Use a 3D mouse"),
    synced("view", Any, "view/spaceMouse*", "3D mouse"),
    synced("view", Switch, "view/perspective", "Perspective camera"),
    synced(
        "view",
        Switch,
        "view/orthographicFaces",
        "Orthographic faces",
    ),
    synced(
        "view",
        Text,
        "view/cubeProjection",
        "Orientation cube projection",
    ),
    synced("view", Number, "view/cubeSize", "Orientation cube size"),
    synced(
        "view",
        Number,
        "view/cubeLabelHeight",
        "Orientation cube label height",
    ),
    synced("view", Text, "view/cubeStyle", "Orientation cube style"),
    synced("view", Switch, "view/orientationCube", "Orientation cube"),
    synced("view", Text, "view/cubePlace", "Orientation cube position"),
    synced("view", Number, "view/focalLength", "Focal length"),
    synced("view", Switch, "view/anaglyph", "Anaglyph 3D"),
    synced(
        "view",
        Number,
        "view/anaglyphFocalLength",
        "Anaglyph focal length",
    ),
    synced("view", Number, "view/stereoDepth", "Stereo depth"),
    synced(
        "view",
        Number,
        "view/stereoConvergence",
        "Stereo convergence",
    ),
    synced("view", Text, "view/background", "View background"),
    synced("view", Text, "view/top", "Background top color"),
    synced("view", Text, "view/bottom", "Background bottom color"),
    synced(
        "view",
        Switch,
        "view/ghostInactive",
        "Ghost inactive components",
    ),
    synced("view", Number, "view/inactiveOpacity", "Global opacity"),
    synced(
        "view",
        Switch,
        "view/activePickPriority",
        "Pick the active component first",
    ),
    synced("view", Switch, "view/navigationBar", "Navigation bar"),
    synced("view", Text, "view/smallCircles", "Small circles"),
    synced("view", Text, "view/originStyle", "Origin style"),
    synced("view", Text, "view/originSize", "Origin size"),
    synced(
        "view",
        Number,
        "view/originSizeMm",
        "Origin size in millimeters",
    ),
    synced("view", Text, "view/originPlaneNames/", "Origin plane names"),
    synced("view", Text, "view/planeColor", "Plane color"),
    synced("view", Number, "view/transparency", "Default transparency"),
    synced("view", Text, "view/hiddenEdgeStyle", "Hidden edge style"),
    synced("view", Text, "view/bodyEdgeColor", "Body edge color"),
    synced("view", Number, "view/bodyEdgeWidth", "Body edge width"),
    synced(
        "view",
        Switch,
        "view/bodyEdgeIgnoreAppearances",
        "Ignore body appearances in wireframe",
    ),
    synced(
        "view",
        Number,
        "view/darkShadedBrightness",
        "Brightness in Dark",
    ),
    synced("view", Any, "view/lights/", "Light sources"),
    synced("view", Text, "view/style", "Visual style"),
    synced(
        "view",
        Switch,
        "view/componentColors",
        "Component colors in the view",
    ),
    synced(
        "view",
        Text,
        "view/componentColorGrouping",
        "Component color grouping",
    ),
    synced("view", Switch, "view/grid", "Grid"),
    synced("view", Number, "view/gridSpacing", "Grid spacing"),
    synced("view", Switch, "view/snapToGrid", "Snap to grid"),
    synced("view", Switch, "view/commentPins", "To-do pins"),
    synced(
        "view",
        Switch,
        "view/clickAddsToSelection",
        "Click adds to the selection",
    ),
    synced(
        "view",
        Switch,
        "view/selectionCard/",
        "Selection card lines",
    ),
    synced(
        "view",
        Switch,
        "view/sketchesThroughBodies",
        "Sketches through bodies",
    ),
    synced(
        "view",
        Switch,
        "view/selectionThroughBodies",
        "Selection through bodies",
    ),
    synced("view", Text, "view/bodyCycleStep", "Body cycle step"),
    synced(
        "view",
        Text,
        "view/quick_snapshot_format",
        "Quick Snapshot format",
    ),
    synced(
        "view",
        Switch,
        "browser/consumeSketches",
        "Used sketches under their features",
    ),
    synced(
        "view",
        Switch,
        "browser/sketchButtons",
        "Sketch buttons on feature rows",
    ),
    synced(
        "view",
        Text,
        "browser/sketchButtonClick",
        "Sketch button click",
    ),
    synced(
        "view",
        Switch,
        "browser/sketchButtonEyes",
        "Sketch eyes on feature rows",
    ),
    synced(
        "view",
        Text,
        "browser/activateButtonPlace",
        "Activate button's place",
    ),
    synced("view", Text, "browser/showEyePlace", "Show eye's place"),
    synced("view", Text, "browser/rowSpacing", "Browser row spacing"),
    synced(
        "view",
        Switch,
        "browser/highlightActiveComponent",
        "Highlight the active component",
    ),
    synced(
        "view",
        Switch,
        "browser/showDesignPolicy",
        "Design policy in the Browser",
    ),
    synced("view", Text, "timeline/presentation", "Timeline"),
    synced(
        "view",
        Text,
        "timeline/historyRowSpacing",
        "History row spacing",
    ),
    synced("view", Text, "timeline/sketchSteps", "Sketch steps"),
    synced(
        "view",
        Switch,
        "floating/timelineDragOut",
        "Drag the Timeline out by its edge",
    ),
    synced(
        "view",
        Switch,
        "timeline/subcomponents",
        "Subcomponents in the timeline",
    ),
    synced(
        "view",
        Switch,
        "start/compactList",
        "Compact list on the Start page",
    ),
    synced("view", Text, "start/browseView", "Start page view"),
    synced(
        "view",
        Switch,
        "measure/show_other_unit",
        "Other unit in Measure",
    ),
    synced(
        "view",
        Switch,
        "measure/show_components",
        "Components in Measure",
    ),
    synced("view", Number, "curvatureComb/", "Curvature comb"),
    // How this computer's screen and graphics are.
    device("view/screenCalibrations"),
    device("view/viewportAntialiasing"),
    device("view/timelineHiddenTold"),
    device("view/toolbarPanelHiddenTold"),
    // Units and defaults.
    synced("units", Text, "units/newDesigns", "Units of new designs"),
    synced("units", Text, "units/temperature", "Temperature unit"),
    synced(
        "units",
        Number,
        "units/sketchLengthDecimals/",
        "Decimals of sketch lengths",
    ),
    synced(
        "units",
        Number,
        "import/geometricTolerance",
        "Import tolerance",
    ),
    synced(
        "units",
        Switch,
        "import/boardBomExcluded",
        "Board parts left out of the BOM",
    ),
    synced(
        "units",
        Switch,
        "import/boardCopper",
        "Copper of imported boards",
    ),
    synced(
        "units",
        Text,
        "import/boardHoles",
        "Holes of imported boards",
    ),
    synced(
        "units",
        Switch,
        "import/boardSilkscreen",
        "Silkscreen of imported boards",
    ),
    synced(
        "units",
        Switch,
        "import/boardStandIns",
        "Stand-ins for missing board parts",
    ),
    synced(
        "units",
        Switch,
        "import/designsLinked",
        "Link imported designs",
    ),
    synced(
        "units",
        Switch,
        "import/iamPartsHistory",
        "History of imported assembly parts",
    ),
    synced(
        "units",
        Switch,
        "insertMesh/convertToSolid",
        "Convert inserted meshes to solids",
    ),
    synced(
        "units",
        Switch,
        "insertMesh/moveToOrigin",
        "Move inserted meshes to the origin",
    ),
    synced("units", Switch, "autosave/enabled", "Autosave"),
    synced("units", Number, "autosave/minutes", "Autosave interval"),
    synced(
        "units",
        Switch,
        "documents/openInCurrentWindow",
        "Open in the current window",
    ),
    synced("units", Text, "documents/openDesignsIn", "Open designs in"),
    synced(
        "units",
        Switch,
        "documents/quitOnLastClose",
        "Quit when the last window closes",
    ),
    synced(
        "units",
        Switch,
        "documents/lockDesigns",
        "Lock open designs",
    ),
    synced("units", Number, "documents/idleMinutes", "Idle after"),
    synced(
        "units",
        Text,
        "documents/newDesignSave",
        "Where new designs are saved",
    ),
    synced(
        "units",
        Text,
        "documents/newDesignName",
        "Name of a new design",
    ),
    synced(
        "units",
        Switch,
        "documents/followInitialFolder",
        "Follow the initial folder",
    ),
    synced(
        "units",
        Text,
        "documents/newDesignPreset",
        "New design preset",
    ),
    synced(
        "units",
        Switch,
        "documents/groundFirstComponent",
        "Ground first component",
    ),
    synced(
        "units",
        Text,
        "documents/newDesignMaterial",
        "Default material for new designs",
    ),
    synced("units", Text, "documents/startAction", "At start"),
    synced(
        "units",
        Switch,
        "documents/showSplash",
        "Show splash screen at startup",
    ),
    synced(
        "units",
        Text,
        "documents/designSwitchOrder",
        "Order of switching designs",
    ),
    synced(
        "units",
        Text,
        "designPolicy/ownPresets",
        "Own design presets",
    ),
    synced(
        "units",
        Switch,
        "start/showAtLaunch",
        "Start page at launch",
    ),
    synced(
        "units",
        Text,
        "extrude/startOperation",
        "Extrude starts with",
    ),
    synced("units", Text, "panels/defaultDistance", "Default distance"),
    synced(
        "units",
        Switch,
        "panels/ctrlHidesPreview",
        "Ctrl hides the preview",
    ),
    synced(
        "units",
        Switch,
        "panels/extrudeDropDowns",
        "Use drop-down lists for command options",
    ),
    synced("units", Text, "suppliers/region", "Suppliers' region"),
    synced("units", List, "suppliers/shops", "Suppliers' shops"),
    synced(
        "units",
        Switch,
        "textures/allowNetwork",
        "Textures from the internet",
    ),
    synced("units", Text, "textures/resolution", "Texture resolution"),
    synced(
        "units",
        Switch,
        "print/folderOnly",
        "3D Print saves to a folder only",
    ),
    synced("units", Text, "print/format", "3D Print format"),
    synced("units", Text, "print/refinement", "3D Print refinement"),
    synced(
        "units",
        Number,
        "print/deviation",
        "3D Print surface deviation",
    ),
    synced("units", Number, "print/angle", "3D Print normal deviation"),
    synced(
        "units",
        Switch,
        "print/reuseWindow",
        "Reuse the slicer's window",
    ),
    synced("units", Switch, "print/mergeOnePart", "Merge into One Part"),
    synced(
        "units",
        Switch,
        "print/advancedSettings",
        "Advanced print settings",
    ),
    synced("units", Any, "print_analysis/", "Print analysis"),
    synced("units", Text, "hole/user_presets", "Own hole presets"),
    // Keyboard shortcuts, in Qt's portable form.
    synced("shortcuts", Text, "shortcuts/", "Keyboard shortcut"),
    synced("shortcuts", Text, "shortcuts.", "Keyboard shortcut"),
    // Toolbars and commands.
    synced(
        "commands",
        Text,
        "navigationBarPins",
        "Navigation bar's commands",
    ),
    synced(
        "commands",
        Text,
        "commandLayout/user",
        "Toolbar and menu changes",
    ),
    synced(
        "commands",
        Switch,
        "quickAccess/visible",
        "Quick-access toolbar",
    ),
    synced(
        "commands",
        Text,
        "quickAccess/commands",
        "Quick-access commands",
    ),
    synced(
        "commands",
        Text,
        "quickAccess/items",
        "Quick-access toolbar's commands",
    ),
    synced(
        "commands",
        Switch,
        "quickAccess/itemsMigrated",
        "Quick-access toolbar taken over",
    ),
    synced(
        "commands",
        Text,
        "recentCommandPins",
        "Pinned recent commands",
    ),
    synced(
        "commands",
        Text,
        "recentCommandOrder",
        "Order of recent commands",
    ),
    // Sketch.
    synced(
        "sketch",
        Switch,
        "sketch/scaleToFirstDimension",
        "Scale to the first dimension",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/clickAddsToSelection",
        "Click adds to the selection in sketches",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/escLeavesUnchangedSketch",
        "Esc leaves an unchanged sketch",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/showProfilesOnOpen",
        "Show profiles when a sketch opens",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/projectFaceOnCreate",
        "Project the face's edges",
    ),
    synced(
        "sketch",
        Text,
        "sketch/projectGeometryType",
        "Projected geometry",
    ),
    synced(
        "sketch",
        Text,
        "sketch/hideUsedSketches",
        "Hide used sketches",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/fitOnEdit",
        "Fit when a sketch is edited",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/fitOnCreate",
        "Fit when a sketch is created",
    ),
    synced("sketch", Number, "sketch/fitZoom", "Fit zoom"),
    synced(
        "sketch",
        Switch,
        "sketch/lookAtOnOpen",
        "Look at the sketch when it opens",
    ),
    synced("sketch", Text, "sketch/circleDimension", "Circle dimension"),
    synced(
        "sketch",
        Switch,
        "sketch/constrainedCustomStyle",
        "Own style of constrained curves",
    ),
    synced(
        "sketch",
        Text,
        "sketch/constrainedColor",
        "Constrained curve color",
    ),
    synced(
        "sketch",
        Number,
        "sketch/constrainedLineWidth",
        "Constrained curve width",
    ),
    synced("sketch", Number, "sketch/fadeBodies", "Fade bodies"),
    synced(
        "sketch",
        Switch,
        "sketch/showViewportSize",
        "Show viewport size",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/hidePlanesWhileSketching",
        "Hide planes while sketching",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/showSketchPoints",
        "Show sketch points",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/showCenterPoints",
        "Show center points",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/showAutoselectAfterSketching",
        "Show Autoselect after sketching",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/linkProjectedGeometry",
        "Link projected geometry",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/addConstraintsWhileDrawing",
        "Add constraints while drawing",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/projectBodyReferencesAsConstruction",
        "Project body references as construction",
    ),
    synced(
        "sketch",
        Text,
        "sketch/profileFillColor",
        "Profile fill color",
    ),
    synced(
        "sketch",
        Number,
        "sketch/profileFillOpacity",
        "Profile fill opacity",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/keepSelectionAfterConstraint",
        "Keep the selection after a constraint",
    ),
    synced(
        "sketch",
        Number,
        "sketch/projectedLineWidth",
        "Projected curve width",
    ),
    synced(
        "sketch",
        Text,
        "sketch/constructionColor",
        "Construction curve color",
    ),
    synced(
        "sketch",
        Text,
        "sketch/alignmentHintsPauseKey",
        "Key that pauses alignment hints",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/darkValueFields",
        "Dark value fields",
    ),
    synced(
        "sketch",
        Number,
        "sketch/valueFieldCharacters",
        "Value field width",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/snapToAlignmentGuides",
        "Snap to alignment guides",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/hideFinishedConstruction",
        "Hide construction geometry of finished sketches",
    ),
    synced(
        "sketch",
        Number,
        "sketch/angleDecimals",
        "Decimals of sketch angles",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/trimAngleZeros",
        "Trim zeros of sketch angles",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/trimLengthZeros",
        "Trim zeros of sketch lengths",
    ),
    synced("sketch", Switch, "sketch/showAxes", "Sketch axes"),
    synced(
        "sketch",
        Switch,
        "sketch/showConstraints",
        "Sketch constraints shown",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/showDimensions",
        "Sketch dimensions shown",
    ),
    synced("sketch", Switch, "sketch/showPoints", "Sketch points shown"),
    synced(
        "sketch",
        Switch,
        "sketch/showOpenEnds",
        "Sketch open ends shown",
    ),
    synced(
        "sketch",
        Switch,
        "sketch/curvatureComb",
        "Sketch curvature comb",
    ),
    synced(
        "sketch",
        Text,
        "sketch/dimensionText",
        "Sketch dimension text",
    ),
    synced("sketch", Switch, "sketch/pointAlignment", "Point alignment"),
    synced(
        "sketch",
        Switch,
        "sketch3d/curvatureComb",
        "3D sketch curvature comb",
    ),
    synced(
        "sketch",
        Switch,
        "view/sketchPenPointer",
        "Sketch pen pointer",
    ),
    synced(
        "sketch",
        Switch,
        "view/sketchPrecisionCross",
        "Sketch precision cross",
    ),
    // Drawings.
    synced(
        "drawing",
        Switch,
        "drawing/alwaysShowCorners",
        "Always show corners",
    ),
    synced(
        "drawing",
        Number,
        "drawing/cornerDotSize",
        "Corner dot size",
    ),
    synced(
        "drawing",
        Switch,
        "drawing/previewViewsWhilePlacing",
        "Preview views while placing",
    ),
    synced(
        "drawing",
        Switch,
        "drafting/classicSelection",
        "Classic drafting selection",
    ),
    synced(
        "drawing",
        Text,
        "drafting/background/",
        "Drafting backgrounds",
    ),
    synced(
        "drawing",
        Text,
        "createDrawing/",
        "Create Drawing's last choices",
    ),
    // Assembly.
    synced(
        "assembly",
        Text,
        "assembly/jointComponent",
        "Joint's component",
    ),
    synced(
        "assembly",
        Switch,
        "assembly/warnNoGroundedComponent",
        "Warn when no component is grounded",
    ),
    synced(
        "assembly",
        Switch,
        "assembly/jointNamesByType",
        "Joint names by type",
    ),
    synced(
        "assembly",
        Switch,
        "assembly/jointNamesFollowType",
        "Joint names follow the type",
    ),
    synced(
        "assembly",
        Switch,
        "assembly/motionLinkNamesByType",
        "Motion link names by type",
    ),
    synced(
        "assembly",
        Switch,
        "assembly/motionLinkNamesFollowType",
        "Motion link names follow the type",
    ),
    synced(
        "assembly",
        Switch,
        "components/askActivate",
        "Ask to activate a component",
    ),
    synced(
        "assembly",
        Switch,
        "components/warnAfterDrag",
        "Warn after a drag",
    ),
    synced(
        "assembly",
        Text,
        "browser/componentActivationAction",
        "Component activation action",
    ),
    synced(
        "assembly",
        Switch,
        "browser/linkedRowEditInPlace",
        "Edit in Place from a linked component's row",
    ),
    // Libraries: addresses only.
    synced(
        "libraries",
        Libraries,
        "libraries/sources",
        "Library sources",
    ),
    synced(
        "libraries",
        Switch,
        "libraries/useGit",
        "Fetch libraries with git",
    ),
    // Panel layout (opt-in): sizes and what is shown, no window position.
    synced("layout", Any, "dockLayout/", "Docked panels"),
    synced("layout", Text, "floating/leftSplit", "Left column's split"),
    synced(
        "layout",
        Number,
        "commandPanel/dockWidth",
        "Command panel width",
    ),
    synced("layout", Number, "browser/cardWidth", "Browser width"),
    synced("layout", Number, "inspector/cardWidth", "Inspector width"),
    synced(
        "layout",
        Number,
        "projects/cardWidth",
        "Projects card width",
    ),
    synced(
        "layout",
        Number,
        "projects/dockWidth",
        "Projects panel width",
    ),
    synced("layout", Switch, "projects/panel", "Projects panel"),
    synced(
        "layout",
        Switch,
        "projects/panelTopBar",
        "Projects panel in the top bar",
    ),
    synced(
        "layout",
        Switch,
        "projects/previews",
        "Projects panel previews",
    ),
    synced(
        "layout",
        Number,
        "drawings/panelWidth",
        "Drawing panel width",
    ),
    synced(
        "layout",
        Switch,
        "configuration/panelCollapsed",
        "Configuration card folded",
    ),
    synced(
        "layout",
        Switch,
        "browser/cardCollapsed",
        "Browser card folded",
    ),
    synced(
        "layout",
        Switch,
        "timeline/listCardCollapsed",
        "Timeline card folded",
    ),
    synced("layout", Switch, "view/timelineHidden", "Timeline hidden"),
    synced(
        "layout",
        Switch,
        "view/toolbarPanelHidden",
        "Toolbar panel hidden",
    ),
    synced(
        "layout",
        Number,
        "commandSearch/width",
        "Command search width",
    ),
    // This computer's own: window places and dialogs' sizes.
    device("mainWindow/"),
    device("dockState/"),
    device("floating/"),
    device("native/"),
    device("notebook/cardWidth"),
    device("cam/machinesDialog/"),
    device("cam/toolTable/"),
    device("chat/cardWidth"),
    device("comments/detailsSplitter"),
    device("configurations/geometry"),
    device("libraryBrowser/"),
    device("panelTabs/"),
    device("parameters/"),
    device("partPicker/"),
    device("start/treeWidth"),
    device("sketchPalette/"),
    device("appearances/collapsedGroups"),
    device("favoriteParameters/"),
    // Recent files, places and choices.
    device("recentFiles"),
    device("recentCommandCounts"),
    device("recentCommandCounts/"),
    device("recentSketchCommandCounts"),
    device("recentSketchCommandCounts/"),
    device("sketchToolCounts"),
    device("sketchToolCounts/"),
    device("start/"),
    device("projects/"),
    device("fileDialogs"),
    device("fileDialogs/"),
    device("export"),
    device("export/"),
    device("commands/"),
    device("panel-defaults/"),
    device("materials/recent"),
    device("materials/datasetRegion"),
    device("appearances/recent"),
    device("render/favoriteAppearances"),
    device("render/recentAppearances"),
    // Add Symbol's symbols used last (mitcad#6225).
    device("symbols/recent"),
    device("designPanelLayouts"),
    device("designPanelLayouts/"),
    device("designTabColors"),
    device("designTabColors/"),
    // A design's Browser and timeline folds, by its file (mitcad#6572).
    device("designFolds"),
    device("designFolds/"),
    device("panelLayouts"),
    device("panelLayouts/"),
    // Keyboard Shortcuts' named sets (mitcad#7316): the keys in use are the
    // synced group's.
    device("shortcutSets/"),
    device("toolbarPins"),
    device("toolbarPins/"),
    device("editInPlace/lent"),
    // The folder and the files of Export on Save, by the design's file
    // (mitcad#7241).
    device("exportOnSave"),
    device("exportOnSave/"),
    // The folder a design was first saved in, by the design's file
    // (mitcad#7912).
    device("initialFolders"),
    device("initialFolders/"),
    // Folders and programs of this computer.
    // New designs saved at once, and where (mitcad#8218).
    device("documents/saveNewDesigns"),
    device("documents/newDesignFolder"),
    device("textures/folders"),
    device("textures/libraryAsked"),
    device("fonts/folders"),
    device("mcp/folders"),
    device("import/iamSearchFolders"),
    device("import/boardModelFolders"),
    device("remote/"),
    device("print/slicerProgram"),
    device("print/slicerName"),
    device("print/slicerArguments"),
    device("print/slicerArgumentsAfter"),
    device("print/paper"),
    device("printLibrary/hidden_*"),
    device("libraries/own"),
    device("libraries/ownDesigns"),
    device("libraries/"),
    device("componentBrowser/"),
    // Graphics, caches, installation, updates, counters and notices.
    device("render/device"),
    device("render/worker"),
    device("graphics/"),
    device("simulate/"), // the GPU for simulation (mitcad#3282)
    device("cache/"),
    device("diagnostics/"),
    device("updates/"),
    device("Installation/"),
    device("reports/"),
    device("tutorials/"),
    device("toolVariants/"),
    device("fasteners/"),
    device("general/askActivateComponent"),
    device("General/askActivateComponent"),
    // Accounts, authors and AI assistants.
    device("cloud/"),
    device("links/"),
    device("versions/"),
    device("chat/"),
    device("ai/"),
    device("assistant/"),
    device("agentContent/"),
    // What a command was last given, for the design at hand.
    device("cam/"),
    device("camPlayer/"),
    device("drawings/"),
    device("saw/"),
    device("drawingPack/"),
    device("build/"),
    device("formEdit/"),
    device("timeline/filter"),
    device("drawing/"),
    device("print/"),
    device("saveAsMesh/"),
    device("snapshot/"),
    device("turntable/"),
    device("testFlight/"),
    // That a trial version has taken the release's preferences.
    device("trial/"),
    // How the Keyboard Shortcuts window lists the commands (mitcad#7315), as
    // Edit Parameters' order above; the keys themselves are "shortcuts/".
    device("keyboardShortcuts/"),
];

/// The row of a settings key; `None` for a key without a class, which
/// stays on the computer.
pub fn rule(key: &str) -> Option<&'static Rule> {
    RULES.iter().find(|rule| rule.matches(key))
}

/// The row of a key that may be sent; `None` for any other key.
pub fn synced_rule(key: &str) -> Option<&'static Rule> {
    rule(key).filter(|rule| rule.class == Class::Synced)
}

/// The rows of `defaults.tsv`: a setting's key, the stored form of what it
/// is while none is stored, and the platform the row is for ("" every one).
pub fn defaults() -> impl Iterator<Item = (&'static str, &'static str, &'static str)> {
    include_str!("defaults.tsv")
        .lines()
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| {
            let mut fields = line.split('\t');
            let (key, value) = (fields.next()?, fields.next()?);
            Some((key, value, fields.next().unwrap_or("")))
        })
}

/// The stored form of a setting's default on `platform`; `None` for a
/// setting without one of its own.
pub fn default_of(key: &str, platform: &str) -> Option<&'static str> {
    type Rows = HashMap<&'static str, Vec<(&'static str, &'static str)>>;
    static ROWS: OnceLock<Rows> = OnceLock::new();
    let rows = ROWS.get_or_init(|| {
        let mut rows = Rows::new();
        for (key, value, on) in defaults() {
            rows.entry(key).or_default().push((on, value));
        }
        rows
    });
    let of = |on: &str| {
        let row = rows.get(key)?.iter().find(|row| row.0 == on)?;
        Some(row.1)
    };
    of(platform).or_else(|| of(""))
}

/// The settings whose default changed after computers had synced with it, each
/// with its earlier default as `defaults.tsv` had it, oldest first
/// (mitcad#8066). A new row goes to the end: a computer's sync state counts
/// the rows its base was made with (`State::defaults_known`).
pub const CHANGED_DEFAULTS: &[(&str, &str)] = &[("sketch/pointAlignment", "false")];

/// The folders of the user's library whose files are synced, with their
/// category (`core/model-leaves/src/print_library.rs`, `core/model-drawing`'s
/// templates).
pub const FILE_FOLDERS: &[(&str, &str)] = &[
    ("drawing-templates/", "templates"),
    ("materials/", "materials"),
    ("print/printers/", "materials"),
    ("print/processes/", "materials"),
];

/// The category of a profile's file by its path; `None` for a path that is
/// not synced.
pub fn file_category(path: &str) -> Option<&'static str> {
    if !path.to_ascii_lowercase().ends_with(".json") {
        return None;
    }
    FILE_FOLDERS
        .iter()
        .find(|(folder, _)| path.len() > folder.len() && path.starts_with(folder))
        .map(|(_, category)| *category)
}

/// The categories a new profile syncs.
pub fn default_categories() -> Vec<String> {
    CATEGORIES
        .iter()
        .filter(|category| category.default_on)
        .map(|category| category.id.to_owned())
        .collect()
}
