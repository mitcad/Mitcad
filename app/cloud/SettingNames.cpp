// SPDX-License-Identifier: MIT
#include "SettingNames.hpp"

#include <QCoreApplication>
#include <QJsonArray>
#include <QKeySequence>
#include <QLocale>

#include "../framework/MessageBandTime.hpp"

namespace mitcad {
namespace {

// The names of the synced settings and their categories in the core's
// catalogue (core/cloud/src/settings/catalogue.rs), listed here for the
// translations; a core test (tests/settings_catalogue.rs) fails when one is
// missing.
[[maybe_unused]] constexpr const char* kNames[] = {
    QT_TRANSLATE_NOOP("SettingNames", "Appearance and theme"),
    QT_TRANSLATE_NOOP("SettingNames", "View and navigation"),
    QT_TRANSLATE_NOOP("SettingNames", "Units and defaults"),
    QT_TRANSLATE_NOOP("SettingNames", "Keyboard shortcuts"),
    QT_TRANSLATE_NOOP("SettingNames", "Toolbars and commands"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch"),
    QT_TRANSLATE_NOOP("SettingNames", "Drawings"),
    QT_TRANSLATE_NOOP("SettingNames", "Assembly"),
    QT_TRANSLATE_NOOP("SettingNames", "Library addresses"),
    QT_TRANSLATE_NOOP("SettingNames", "Drawing templates and title blocks"),
    QT_TRANSLATE_NOOP("SettingNames", "Appearance and material libraries"),
    QT_TRANSLATE_NOOP("SettingNames", "Panel layout, without window positions"),
    QT_TRANSLATE_NOOP("SettingNames", "Theme"),
    QT_TRANSLATE_NOOP("SettingNames", "Language"),
    QT_TRANSLATE_NOOP("SettingNames", "Interface size"),
    QT_TRANSLATE_NOOP("SettingNames", "Text size"),
    QT_TRANSLATE_NOOP("SettingNames", "Icon size"),
    QT_TRANSLATE_NOOP("SettingNames", "Command panel icon size"),
    QT_TRANSLATE_NOOP("SettingNames", "Font"),
    QT_TRANSLATE_NOOP("SettingNames", "Layout"),
    QT_TRANSLATE_NOOP("SettingNames", "Toolbar labels"),
    QT_TRANSLATE_NOOP("SettingNames", "Boost button"),
    QT_TRANSLATE_NOOP("SettingNames", "Discord button"),
    QT_TRANSLATE_NOOP("SettingNames", "Browser background"),
    QT_TRANSLATE_NOOP("SettingNames", "Browser rows' share of the view"),
    QT_TRANSLATE_NOOP("SettingNames", "Component colors"),
    QT_TRANSLATE_NOOP("SettingNames", "Custom component colors"),
    QT_TRANSLATE_NOOP("SettingNames", "Selection color"),
    QT_TRANSLATE_NOOP("SettingNames", "Selected line width"),
    QT_TRANSLATE_NOOP("SettingNames", "Selected face color"),
    QT_TRANSLATE_NOOP("SettingNames", "Hover color"),
    QT_TRANSLATE_NOOP("SettingNames", "Menu bar"),
    QT_TRANSLATE_NOOP("SettingNames", "Menu bar in windows"),
    QT_TRANSLATE_NOOP("SettingNames", "Sort menus by name"),
    QT_TRANSLATE_NOOP("SettingNames", "High-contrast pointer"),
    QT_TRANSLATE_NOOP("SettingNames", "Hints in the message band"),
    QT_TRANSLATE_NOOP("SettingNames", "Keep messages in the band"),
    QT_TRANSLATE_NOOP("SettingNames", "Warnings at the pointer"),
    QT_TRANSLATE_NOOP("SettingNames", "Version in the view"),
    QT_TRANSLATE_NOOP("SettingNames", "Compact view"),
    QT_TRANSLATE_NOOP("SettingNames", "Navigation scheme"),
    QT_TRANSLATE_NOOP("SettingNames", "Navigation preset"),
    QT_TRANSLATE_NOOP("SettingNames", "Navigation"),
    QT_TRANSLATE_NOOP("SettingNames", "Navigation bindings"),
    QT_TRANSLATE_NOOP("SettingNames", "Zoom to cursor"),
    QT_TRANSLATE_NOOP("SettingNames", "Reverse zoom"),
    QT_TRANSLATE_NOOP("SettingNames", "Constrained orbit"),
    QT_TRANSLATE_NOOP("SettingNames", "Orbit style"),
    QT_TRANSLATE_NOOP("SettingNames", "Smooth transitions"),
    QT_TRANSLATE_NOOP("SettingNames", "Orbit speed"),
    QT_TRANSLATE_NOOP("SettingNames", "Pan speed"),
    QT_TRANSLATE_NOOP("SettingNames", "Zoom speed"),
    QT_TRANSLATE_NOOP("SettingNames", "Trackpad speed"),
    QT_TRANSLATE_NOOP("SettingNames", "Reverse horizontal pan"),
    QT_TRANSLATE_NOOP("SettingNames", "Reverse vertical pan"),
    QT_TRANSLATE_NOOP("SettingNames", "Reverse scroll orbit"),
    QT_TRANSLATE_NOOP("SettingNames", "Orbit center"),
    QT_TRANSLATE_NOOP("SettingNames", "Arrow key step"),
    QT_TRANSLATE_NOOP("SettingNames", "Keep the zoom on faces"),
    QT_TRANSLATE_NOOP("SettingNames", "Turntable speed"),
    QT_TRANSLATE_NOOP("SettingNames", "Mouse gestures"),
    QT_TRANSLATE_NOOP("SettingNames", "Middle click accepts"),
    QT_TRANSLATE_NOOP("SettingNames", "Roll near the edge"),
    QT_TRANSLATE_NOOP("SettingNames", "Use a 3D mouse"),
    QT_TRANSLATE_NOOP("SettingNames", "3D mouse"),
    QT_TRANSLATE_NOOP("SettingNames", "Perspective camera"),
    QT_TRANSLATE_NOOP("SettingNames", "Orthographic faces"),
    QT_TRANSLATE_NOOP("SettingNames", "Orientation cube projection"),
    QT_TRANSLATE_NOOP("SettingNames", "Orientation cube size"),
    QT_TRANSLATE_NOOP("SettingNames", "Orientation cube label height"),
    QT_TRANSLATE_NOOP("SettingNames", "Orientation cube style"),
    QT_TRANSLATE_NOOP("SettingNames", "Orientation cube"),
    QT_TRANSLATE_NOOP("SettingNames", "Orientation cube position"),
    QT_TRANSLATE_NOOP("SettingNames", "Focal length"),
    QT_TRANSLATE_NOOP("SettingNames", "Anaglyph 3D"),
    QT_TRANSLATE_NOOP("SettingNames", "Anaglyph focal length"),
    QT_TRANSLATE_NOOP("SettingNames", "Stereo depth"),
    QT_TRANSLATE_NOOP("SettingNames", "Stereo convergence"),
    QT_TRANSLATE_NOOP("SettingNames", "View background"),
    QT_TRANSLATE_NOOP("SettingNames", "Background top color"),
    QT_TRANSLATE_NOOP("SettingNames", "Background bottom color"),
    QT_TRANSLATE_NOOP("SettingNames", "Ghost inactive components"),
    QT_TRANSLATE_NOOP("SettingNames", "Global opacity"),
    QT_TRANSLATE_NOOP("SettingNames", "Pick the active component first"),
    QT_TRANSLATE_NOOP("SettingNames", "Navigation bar"),
    QT_TRANSLATE_NOOP("SettingNames", "Small circles"),
    QT_TRANSLATE_NOOP("SettingNames", "Origin style"),
    QT_TRANSLATE_NOOP("SettingNames", "Origin size"),
    QT_TRANSLATE_NOOP("SettingNames", "Origin size in millimeters"),
    QT_TRANSLATE_NOOP("SettingNames", "Origin plane names"),
    QT_TRANSLATE_NOOP("SettingNames", "Plane color"),
    QT_TRANSLATE_NOOP("SettingNames", "Default transparency"),
    QT_TRANSLATE_NOOP("SettingNames", "Hidden edge style"),
    QT_TRANSLATE_NOOP("SettingNames", "Body edge color"),
    QT_TRANSLATE_NOOP("SettingNames", "Body edge width"),
    QT_TRANSLATE_NOOP("SettingNames", "Ignore body appearances in wireframe"),
    QT_TRANSLATE_NOOP("SettingNames", "Brightness in Dark"),
    QT_TRANSLATE_NOOP("SettingNames", "Light sources"),
    QT_TRANSLATE_NOOP("SettingNames", "Visual style"),
    QT_TRANSLATE_NOOP("SettingNames", "Component colors in the view"),
    QT_TRANSLATE_NOOP("SettingNames", "Component color grouping"),
    QT_TRANSLATE_NOOP("SettingNames", "Grid"),
    QT_TRANSLATE_NOOP("SettingNames", "Grid spacing"),
    QT_TRANSLATE_NOOP("SettingNames", "Snap to grid"),
    QT_TRANSLATE_NOOP("SettingNames", "To-do pins"),
    QT_TRANSLATE_NOOP("SettingNames", "Click adds to the selection"),
    QT_TRANSLATE_NOOP("SettingNames", "Selection card lines"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketches through bodies"),
    QT_TRANSLATE_NOOP("SettingNames", "Selection through bodies"),
    QT_TRANSLATE_NOOP("SettingNames", "Body cycle step"),
    QT_TRANSLATE_NOOP("SettingNames", "Quick Snapshot format"),
    QT_TRANSLATE_NOOP("SettingNames", "Used sketches under their features"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch buttons on feature rows"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch button click"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch eyes on feature rows"),
    QT_TRANSLATE_NOOP("SettingNames", "Activate button's place"),
    QT_TRANSLATE_NOOP("SettingNames", "Show eye's place"),
    QT_TRANSLATE_NOOP("SettingNames", "Browser row spacing"),
    QT_TRANSLATE_NOOP("SettingNames", "Highlight the active component"),
    QT_TRANSLATE_NOOP("SettingNames", "Design policy in the Browser"),
    QT_TRANSLATE_NOOP("SettingNames", "Timeline"),
    QT_TRANSLATE_NOOP("SettingNames", "History row spacing"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch steps"),
    QT_TRANSLATE_NOOP("SettingNames", "Drag the Timeline out by its edge"),
    QT_TRANSLATE_NOOP("SettingNames", "Subcomponents in the timeline"),
    QT_TRANSLATE_NOOP("SettingNames", "Compact list on the Start page"),
    QT_TRANSLATE_NOOP("SettingNames", "Start page view"),
    QT_TRANSLATE_NOOP("SettingNames", "Other unit in Measure"),
    QT_TRANSLATE_NOOP("SettingNames", "Components in Measure"),
    QT_TRANSLATE_NOOP("SettingNames", "Curvature comb"),
    QT_TRANSLATE_NOOP("SettingNames", "Units of new designs"),
    QT_TRANSLATE_NOOP("SettingNames", "Temperature unit"),
    QT_TRANSLATE_NOOP("SettingNames", "Decimals of sketch lengths"),
    QT_TRANSLATE_NOOP("SettingNames", "Import tolerance"),
    QT_TRANSLATE_NOOP("SettingNames", "Board parts left out of the BOM"),
    QT_TRANSLATE_NOOP("SettingNames", "Copper of imported boards"),
    QT_TRANSLATE_NOOP("SettingNames", "Holes of imported boards"),
    QT_TRANSLATE_NOOP("SettingNames", "Silkscreen of imported boards"),
    QT_TRANSLATE_NOOP("SettingNames", "Stand-ins for missing board parts"),
    QT_TRANSLATE_NOOP("SettingNames", "Link imported designs"),
    QT_TRANSLATE_NOOP("SettingNames", "History of imported assembly parts"),
    QT_TRANSLATE_NOOP("SettingNames", "Convert inserted meshes to solids"),
    QT_TRANSLATE_NOOP("SettingNames", "Move inserted meshes to the origin"),
    QT_TRANSLATE_NOOP("SettingNames", "Autosave"),
    QT_TRANSLATE_NOOP("SettingNames", "Autosave interval"),
    QT_TRANSLATE_NOOP("SettingNames", "Open in the current window"),
    QT_TRANSLATE_NOOP("SettingNames", "Open designs in"),
    QT_TRANSLATE_NOOP("SettingNames", "Quit when the last window closes"),
    QT_TRANSLATE_NOOP("SettingNames", "Lock open designs"),
    QT_TRANSLATE_NOOP("SettingNames", "Idle after"),
    QT_TRANSLATE_NOOP("SettingNames", "Where new designs are saved"),
    QT_TRANSLATE_NOOP("SettingNames", "New design preset"),
    QT_TRANSLATE_NOOP("SettingNames", "Ground first component"),
    QT_TRANSLATE_NOOP("SettingNames", "Default material for new designs"),
    QT_TRANSLATE_NOOP("SettingNames", "At start"),
    QT_TRANSLATE_NOOP("SettingNames", "Order of switching designs"),
    QT_TRANSLATE_NOOP("SettingNames", "Own design presets"),
    QT_TRANSLATE_NOOP("SettingNames", "Start page at launch"),
    QT_TRANSLATE_NOOP("SettingNames", "Extrude starts with"),
    QT_TRANSLATE_NOOP("SettingNames", "Default distance"),
    QT_TRANSLATE_NOOP("SettingNames", "Ctrl hides the preview"),
    QT_TRANSLATE_NOOP("SettingNames", "Use drop-down lists for command options"),
    QT_TRANSLATE_NOOP("SettingNames", "Suppliers' region"),
    QT_TRANSLATE_NOOP("SettingNames", "Suppliers' shops"),
    QT_TRANSLATE_NOOP("SettingNames", "Textures from the internet"),
    QT_TRANSLATE_NOOP("SettingNames", "Texture resolution"),
    QT_TRANSLATE_NOOP("SettingNames", "3D Print saves to a folder only"),
    QT_TRANSLATE_NOOP("SettingNames", "3D Print format"),
    QT_TRANSLATE_NOOP("SettingNames", "3D Print refinement"),
    QT_TRANSLATE_NOOP("SettingNames", "3D Print surface deviation"),
    QT_TRANSLATE_NOOP("SettingNames", "3D Print normal deviation"),
    QT_TRANSLATE_NOOP("SettingNames", "Reuse the slicer's window"),
    QT_TRANSLATE_NOOP("SettingNames", "Merge into One Part"),
    QT_TRANSLATE_NOOP("SettingNames", "Advanced print settings"),
    QT_TRANSLATE_NOOP("SettingNames", "Print analysis"),
    QT_TRANSLATE_NOOP("SettingNames", "Own hole presets"),
    QT_TRANSLATE_NOOP("SettingNames", "Keyboard shortcut"),
    QT_TRANSLATE_NOOP("SettingNames", "Navigation bar's commands"),
    QT_TRANSLATE_NOOP("SettingNames", "Toolbar and menu changes"),
    QT_TRANSLATE_NOOP("SettingNames", "Quick-access toolbar"),
    QT_TRANSLATE_NOOP("SettingNames", "Quick-access commands"),
    QT_TRANSLATE_NOOP("SettingNames", "Quick-access toolbar's commands"),
    QT_TRANSLATE_NOOP("SettingNames", "Quick-access toolbar taken over"),
    QT_TRANSLATE_NOOP("SettingNames", "Pinned recent commands"),
    QT_TRANSLATE_NOOP("SettingNames", "Order of recent commands"),
    QT_TRANSLATE_NOOP("SettingNames", "Scale to the first dimension"),
    QT_TRANSLATE_NOOP("SettingNames", "Click adds to the selection in sketches"),
    QT_TRANSLATE_NOOP("SettingNames", "Esc leaves an unchanged sketch"),
    QT_TRANSLATE_NOOP("SettingNames", "Show profiles when a sketch opens"),
    QT_TRANSLATE_NOOP("SettingNames", "Project the face's edges"),
    QT_TRANSLATE_NOOP("SettingNames", "Projected geometry"),
    QT_TRANSLATE_NOOP("SettingNames", "Hide used sketches"),
    QT_TRANSLATE_NOOP("SettingNames", "Fit when a sketch is edited"),
    QT_TRANSLATE_NOOP("SettingNames", "Fit when a sketch is created"),
    QT_TRANSLATE_NOOP("SettingNames", "Fit zoom"),
    QT_TRANSLATE_NOOP("SettingNames", "Look at the sketch when it opens"),
    QT_TRANSLATE_NOOP("SettingNames", "Circle dimension"),
    QT_TRANSLATE_NOOP("SettingNames", "Own style of constrained curves"),
    QT_TRANSLATE_NOOP("SettingNames", "Constrained curve color"),
    QT_TRANSLATE_NOOP("SettingNames", "Constrained curve width"),
    QT_TRANSLATE_NOOP("SettingNames", "Fade bodies"),
    QT_TRANSLATE_NOOP("SettingNames", "Show viewport size"),
    QT_TRANSLATE_NOOP("SettingNames", "Hide planes while sketching"),
    QT_TRANSLATE_NOOP("SettingNames", "Show sketch points"),
    QT_TRANSLATE_NOOP("SettingNames", "Show center points"),
    QT_TRANSLATE_NOOP("SettingNames", "Show Autoselect after sketching"),
    QT_TRANSLATE_NOOP("SettingNames", "Link projected geometry"),
    QT_TRANSLATE_NOOP("SettingNames", "Add constraints while drawing"),
    QT_TRANSLATE_NOOP("SettingNames", "Project body references as construction"),
    QT_TRANSLATE_NOOP("SettingNames", "Profile fill color"),
    QT_TRANSLATE_NOOP("SettingNames", "Profile fill opacity"),
    QT_TRANSLATE_NOOP("SettingNames", "Keep the selection after a constraint"),
    QT_TRANSLATE_NOOP("SettingNames", "Projected curve width"),
    QT_TRANSLATE_NOOP("SettingNames", "Construction curve color"),
    QT_TRANSLATE_NOOP("SettingNames", "Key that pauses alignment hints"),
    QT_TRANSLATE_NOOP("SettingNames", "Dark value fields"),
    QT_TRANSLATE_NOOP("SettingNames", "Value field width"),
    QT_TRANSLATE_NOOP("SettingNames", "Snap to alignment guides"),
    QT_TRANSLATE_NOOP("SettingNames", "Hide construction geometry of finished sketches"),
    QT_TRANSLATE_NOOP("SettingNames", "Decimals of sketch angles"),
    QT_TRANSLATE_NOOP("SettingNames", "Trim zeros of sketch angles"),
    QT_TRANSLATE_NOOP("SettingNames", "Trim zeros of sketch lengths"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch axes"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch constraints shown"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch dimensions shown"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch points shown"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch open ends shown"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch curvature comb"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch dimension text"),
    QT_TRANSLATE_NOOP("SettingNames", "Point alignment"),
    QT_TRANSLATE_NOOP("SettingNames", "3D sketch curvature comb"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch pen pointer"),
    QT_TRANSLATE_NOOP("SettingNames", "Sketch precision cross"),
    QT_TRANSLATE_NOOP("SettingNames", "Always show corners"),
    QT_TRANSLATE_NOOP("SettingNames", "Corner dot size"),
    QT_TRANSLATE_NOOP("SettingNames", "Preview views while placing"),
    QT_TRANSLATE_NOOP("SettingNames", "Classic drafting selection"),
    QT_TRANSLATE_NOOP("SettingNames", "Drafting backgrounds"),
    QT_TRANSLATE_NOOP("SettingNames", "Create Drawing's last choices"),
    QT_TRANSLATE_NOOP("SettingNames", "Joint's component"),
    QT_TRANSLATE_NOOP("SettingNames", "Warn when no component is grounded"),
    QT_TRANSLATE_NOOP("SettingNames", "Joint names by type"),
    QT_TRANSLATE_NOOP("SettingNames", "Joint names follow the type"),
    QT_TRANSLATE_NOOP("SettingNames", "Motion link names by type"),
    QT_TRANSLATE_NOOP("SettingNames", "Motion link names follow the type"),
    QT_TRANSLATE_NOOP("SettingNames", "Ask to activate a component"),
    QT_TRANSLATE_NOOP("SettingNames", "Warn after a drag"),
    QT_TRANSLATE_NOOP("SettingNames", "Component activation action"),
    QT_TRANSLATE_NOOP("SettingNames", "Edit in Place from a linked component's row"),
    QT_TRANSLATE_NOOP("SettingNames", "Library sources"),
    QT_TRANSLATE_NOOP("SettingNames", "Fetch libraries with git"),
    QT_TRANSLATE_NOOP("SettingNames", "Docked panels"),
    QT_TRANSLATE_NOOP("SettingNames", "Left column's split"),
    QT_TRANSLATE_NOOP("SettingNames", "Command panel width"),
    QT_TRANSLATE_NOOP("SettingNames", "Browser width"),
    QT_TRANSLATE_NOOP("SettingNames", "Inspector width"),
    QT_TRANSLATE_NOOP("SettingNames", "Projects card width"),
    QT_TRANSLATE_NOOP("SettingNames", "Projects panel width"),
    QT_TRANSLATE_NOOP("SettingNames", "Projects panel"),
    QT_TRANSLATE_NOOP("SettingNames", "Projects panel in the top bar"),
    QT_TRANSLATE_NOOP("SettingNames", "Projects panel previews"),
    QT_TRANSLATE_NOOP("SettingNames", "Drawing panel width"),
    QT_TRANSLATE_NOOP("SettingNames", "Configuration card folded"),
    QT_TRANSLATE_NOOP("SettingNames", "Browser card folded"),
    QT_TRANSLATE_NOOP("SettingNames", "Timeline card folded"),
    QT_TRANSLATE_NOOP("SettingNames", "Timeline hidden"),
    QT_TRANSLATE_NOOP("SettingNames", "Toolbar panel hidden"),
    QT_TRANSLATE_NOOP("SettingNames", "Command search width"),
};

// A stored choice reads as a word: "dark", "follow-view".
bool isWord(const QString& text) {
  if (text.isEmpty() || text.size() > 24) {
    return false;
  }
  for (const QChar c : text) {
    if (!c.isLetterOrNumber() && c != QLatin1Char('-') && c != QLatin1Char('_') && c != QLatin1Char(' ')) {
      return false;
    }
  }
  return true;
}

} // namespace

QString settingName(const QString& name) {
  return QCoreApplication::translate("SettingNames", name.toUtf8().constData());
}

QString settingValueText(const QString& key, const QJsonValue& value) {
  if (value.isNull() || value.isUndefined()) {
    return QCoreApplication::translate("SettingNames", "Default");
  }
  if (value.isBool()) {
    return value.toBool() ? QCoreApplication::translate("SettingNames", "On")
                          : QCoreApplication::translate("SettingNames", "Off");
  }
  if (value.isDouble()) {
    return QLocale().toString(value.toDouble(), 'g', 6);
  }
  const QString text = value.toString();
  if (key.startsWith(QLatin1String("shortcuts")) && value.isString()) {
    return text.isEmpty()
               ? QCoreApplication::translate("SettingNames", "None")
               : QKeySequence::fromString(text, QKeySequence::PortableText).toString(QKeySequence::NativeText);
  }
  if (key == QLatin1String("units/newDesigns") || (text.size() == 7 && text.startsWith(QLatin1Char('#')))) {
    return text; // a unit, a color
  }
  if (key == messageBandTimeKey() && value.isString()) {
    return messageBandTimeText(messageBandTimeFromId(text)); // mitcad#6438: "15 s (warnings 25 s)"
  }
  if (!value.isString() || !isWord(text)) {
    return QCoreApplication::translate("SettingNames", "Custom");
  }
  QString word = text;
  word.replace(QLatin1Char('-'), QLatin1Char(' ')).replace(QLatin1Char('_'), QLatin1Char(' '));
  word[0] = word.at(0).toUpper();
  return word;
}

} // namespace mitcad
