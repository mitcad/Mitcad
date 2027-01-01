// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>
#include <utility>

#include <QByteArray>
#include <QColor>
#include <QObject>
#include <QPoint>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/HybridAssembly.hpp"
#include "ActivationFollow.hpp"
#include "BindingList.hpp"
#include "BrowserPanel.hpp"
#include "DesignFolds.hpp"
#include "DocumentSnapshot.hpp"
#include "EyeSwipe.hpp"
#include "FindInDesign.hpp"
#include "MountCard.hpp"
#include "../framework/UndoSteps.hpp"
#include "../print/MaterialsDialog.hpp"
#include "../print/OwnSettingsDialog.hpp"
#include "../print/ProfilesDialog.hpp"
#include "../print/PurgeVolumesDialog.hpp"
#include "../files/LinkedSource.hpp"
#include "PropertySetsDialog.hpp"

class QAction;
class QEvent;
class QMenu;
class QToolButton;
class QWidget;

namespace mitcad {

class AppearanceDialog;
class BindingsCard;
class ConfigurationBar;
class ConfigurationsDialog;
class FavoriteParametersCard;
class FindDialog;
class DocumentHost;
class ParametersDialog;
class DependenciesDialog;
class TimelineWidget;
struct MaterialTargets;
struct FaceAppearanceClearing;

// Material ▸ of several components chosen together (the selection card's
// Component row, mitcad#4398): the local ones (uids) whose bodies a pick
// assigns, and the linked ones (uids) left out because the Assembly policy
// sets their materials in their linked designs (mitcad#3365). Empty: the
// menu of one component or of some bodies.
struct ComponentsMaterial {
  QStringList components;
  QStringList linked;
  bool isEmpty() const { return components.isEmpty() && linked.isEmpty(); }
};

// What the browser, the timeline, the parameters dialog and the status
// bar's list of failed features do (U3): their menus and the model commands
// behind them, the history marker's drags as one undo step, and keeping
// them in step with the model (refresh) and the selection (showSelection).
class BrowserController : public QObject {
  Q_OBJECT

public:
  BrowserController(DocumentHost& host, QWidget* window);

  BrowserPanel* browser() const { return m_browser; }
  TimelineWidget* timeline() const { return m_timeline; }
  bool markerDragActive() const { return m_markerDepth >= 0; }
  // Exact feature context while the controller passes a timeline or feature-row
  // pick to the host. A body-row or any independent view pick has no context.
  QStringList pickingFeatures() const { return m_picking ? m_pickedFeatures : QStringList(); }
  // The status bar's summary of failed features; a click goes to them.
  QToolButton* failures() const { return m_failures; }
  // Beside it, yellow: features with warnings, the import's fallbacks,
  // partial items and placeholders among them (mitcad#170); a click goes
  // to them.
  QToolButton* warnings() const { return m_warnings; }
  // The warnings' button shows only their count beside its triangle (a
  // narrow card's header, mitcad#961); its tooltip and accessible name
  // say the rest.
  void setCompactBadges(bool compact) { m_compactBadges = compact; }
  // Shared issue navigation, anchored by either frontend's actual badge.
  void showIssues(bool warnings, const QPoint& globalPosition);

  // Show All Sketches / Hide All Sketches (mitcad#1931): every sketch's
  // light bulb in the design (`occurrence` empty: the root's menu and the
  // command search) or in an occurrence's component and the components
  // placed in it, set in one undo step; Show All Sketches also shows the
  // Sketches folders hidden by their eyes and View › Show › Sketches, so
  // that what it shows is in the view. Logs "All sketches <path>: shown
  // (n)" / "hidden (n)", or "... already shown" when nothing changes.
  void setAllSketches(const QString& occurrence, bool show);

  // Hide All / Show All in the root's menu (mitcad#3090, GitHub
  // mitcad/Mitcad#1063): the light bulbs of the root's own bodies and of
  // the occurrences placed in the root, in one undo step `Hide All` /
  // `Show All`. Nested occurrences and bodies keep their light bulbs; the
  // origin, construction geometry, sketches and joints are not touched;
  // bodies and occurrences with a Show When condition follow it. Show All
  // also shows the root's Bodies folder hidden by its eye. Logs "All Root:
  // hidden (n)" / "shown (n)", or "All Root: already hidden" when nothing
  // changes.
  void setRootContents(bool show);

  // Show All, Including Nested (mitcad#7392, GitHub mitcad/Mitcad#1999):
  // the light bulbs of every body and occurrence in the design
  // (`occurrence` empty: the root's menu and the command search), or of an
  // occurrence, the hidden ones above it, its component's bodies and all
  // that is placed in it, however deep, turned on in one undo step; also
  // the Bodies folders hidden by their eyes. A linked design's occurrence
  // is one item; bodies and occurrences with a Show When condition follow
  // it; origins, construction geometry, sketches, joints and the isolation
  // are not touched. Logs "All nested <path>: shown (n): <names>", or "All
  // nested <path>: already shown" when nothing changes.
  void showAllNested(const QString& occurrence);

  // After the model or the origin's visibility changed.
  void refresh(const DocumentSnapshot& snapshot);
  // The explode view the 3D view shows (mitcad#2113; empty: none): its
  // Browser row in bold, the rows rebuilt at once.
  void setShownExplodeView(const QString& name);
  // A design was opened (mitcad#426), before its refresh: the browser is
  // rebuilt with the rows' default states, folded when they would not fit
  // (BrowserPanel::designOpened), or with the folds kept for it, the
  // timeline's groups too (mitcad#6572).
  void designOpened(const DesignFolds& folds = {});
  // The shown design's folds to keep; nullopt before its rows were built.
  std::optional<DesignFolds> designFolds() const;
  // Component activation action (mitcad#3417, Preferences > Assembly): an
  // activation of `component` from the row or pick in `occurrence` (its
  // occurrence path, "" for the root or none known) is about to run; an
  // empty `component`: Undo or Redo, any change of the active component.
  // The refresh that shows the active component changed to it applies the
  // saved action (BrowserPanel::foldForActivation) once; a refresh without
  // such an expectation (New Component, a deletion, an opened design) does
  // not. dropActivation forgets it: the activation failed, or Undo or Redo
  // is shown.
  void expectActivation(const QString& component, const QString& occurrence) {
    m_activationFollow.expect(component, occurrence);
  }
  void dropActivation() { m_activationFollow.drop(); }
  // Whether the row's light bulb works in every mode, during commands and
  // while Create Sketch asks for a plane too (mitcad#295); the others only
  // when the model can change.
  static bool visibilityInEveryMode(const BrowserNode& node);
  // The selection outside commands changed (in the view or here).
  void showSelection(const Selection& items);
  // Closes an open rename editor; false when none was open.
  bool cancelEditing();
  // Change Parameters. Without `activate` the keyboard stays where it is
  // (the table opened with the design's tab, mitcad#6691).
  void openParameters(bool activate = true);
  // Its window once opened, else null (mitcad#564: back to the edit when
  // it closes).
  ParametersDialog* parametersDialog() const;
  bool parametersOpen() const;
  // The design's windows hidden with its tab or shown again (mitcad#6691,
  // MainWindow::setPageWindowsShown): what changed meanwhile is read once
  // they are shown.
  void setWindowsHidden(bool hidden);
  // The design's name, tag and Tab Color override (invalid for none) as its
  // window's design cue shows them (mitcad#5185, mitcad#6769): the
  // Parameters window shows them in a row, now and when opened later.
  void setDesignCue(const QString& design, int tag, const QColor& override);
  // Configurations (mitcad#807): the configuration table's window
  // (Options, Rows, Rules); the window follows the model.
  void openConfigurations();
  ConfigurationsDialog* configurationsDialog() const;
  // The Configuration bar (mitcad#807), the content of the Configuration
  // panel above the browser (mitcad#1020).
  ConfigurationBar* configurationBar() const { return m_configurationBar; }
  // The Favorite Parameters card's content (mitcad#2203), the content of
  // its left panel (MainWindowFavoriteParameters.cpp); it follows the model.
  FavoriteParametersCard* favoriteParameters() const { return m_favoriteParameters; }
  // Appearance… of the context menus: the Appearance tool (mitcad#1059)
  // started with the targets (bodies, and faces: mitcad#53); none: the
  // Appearances window (Edit Appearances, mitcad#46), which only manages
  // the appearances.
  void openAppearances(const Selection& targets);
  // Design Policy (mitcad#220) of a component (C0 the root): its seven
  // settings, presets and violations; OK sets it as one undo step.
  // `presetChecks` (mitcad#3547: from the Browser Root's preset icon): the
  // presets the owner's present contents would break are unavailable, with
  // the reason.
  void openPolicy(const QString& component, bool presetChecks = false);
  // Edit Options… (mitcad#810) of an inserted component (its uid): its
  // options chosen or bound to the design's parameters; OK keeps them as
  // one undo step (`set_component_parameters`). `occurrence` is the
  // occurrence path it was asked on (mitcad#2691: the scope's Only this
  // occurrence and the per-occurrence options); empty: its first.
  void editOptions(const QString& component, const QString& name, const QString& occurrence = QString());
  // Show as Envelope… (mitcad#1271) of a linked design's occurrence (its
  // path): the detail size asked (empty: automatic; `current` the one it
  // is shown at, 0 for none), then `set_link_envelope` for this occurrence
  // (mitcad#1276) or, with `all`, every occurrence of its component; Show
  // in Full takes the design's bodies back in this occurrence.
  void showAsEnvelope(const QString& occurrence, const QString& name, double current, bool all);
  void showInFull(const QString& occurrence, const QString& name);
  // Property Sets (mitcad#496) of a body, an occurrence and its component
  // (the window follows the model; another target replaces the shown one).
  void openPropertySets(const PropertyTarget& target);
  // Material ▸ More… and the other Material… entries: the Material tool
  // (mitcad#1059) started with the bodies (uids) or the component (a uid)
  // whose default material it sets; neither: the Materials window (Edit
  // Materials, mitcad#655), which only manages the materials.
  void openMaterial(const QStringList& bodies, const QString& component = QString());
  // The Materials window on the material the bodies (uids) are made of,
  // when they share one, or on the default material of `component` (a
  // uid): 3D Print's Materials pencil (mitcad#655) and the Material row of
  // Property Sets (mitcad#761), which edit it; the window assigns nothing
  // (mitcad#1059: the Material tool does). Logged `Materials opened for
  // bodies F1.b0` (`for component C1`).
  void openMaterialsOf(const QStringList& bodies, const QString& component = QString());
  // Material ▸ of the view's and the Browser's context menus (mitcad#1046,
  // BrowserMaterialMenu.cpp): a submenu of `owner` for the bodies (uids)
  // or a component's default material (`component`, a uid). When it opens:
  // the design's materials with their swatches, the one every target has
  // checked, then the library materials assigned last (MaterialMenuChoices),
  // then More… (openMaterial: the Material tool). A pick assigns, one undo
  // step, logged "Material assigned from menu: PLA Plastic to 2 bodies".
  // `bound`: a target's material follows an expression, the fx mark.
  // A component with bodies of its own stands for them (mitcad#3365): the
  // check mark is their shared material, a pick assigns them (asking
  // first when they differ or a binding drives one), More… starts the
  // Material tool with them, and Default Material… sets the component's
  // default. Under the Assembly policy a linked design's materials are
  // shown as its source gives them and edited there (Edit in Place, Open
  // Linked Design). `several` (mitcad#4398): the components the bodies
  // belong to when several are chosen together; a pick asks first as one
  // component's does, once for all of them, and the menu says that the
  // linked ones left out are set in their linked designs.
  QMenu* materialMenu(QWidget* owner, const QStringList& bodies, const QString& component = QString(),
                      bool bound = false, const ComponentsMaterial& several = ComponentsMaterial());
  // Color ▸ of a component's Browser menu (mitcad#3134, BrowserColorMenu.cpp):
  // a submenu of `owner` with the component palette's eight colors as
  // swatches (the one chosen checked) and Reset (back to the automatic
  // color, while one is chosen). A pick stores the color with the component
  // (`set_component_color`, one undo step), its variants' family's first
  // component for a variant, so that every place shows it.
  QMenu* colorMenu(QWidget* owner, const QString& component);
  // Show in Subassembly ▸ of a component row's menu (mitcad#5530,
  // BrowserDisplayStates.cpp): View › Show's kinds checked while shown in
  // the occurrence (a path; empty: the root's Show in Whole Design ▸, the
  // whole design's kinds), a pick hiding or showing the kind there and
  // below it in one undo step; a kind hidden above it is disabled.
  QMenu* viewKindsMenu(QWidget* owner, const QString& occurrence);
  // Display States (mitcad#5530): the display saved in the design under a
  // name (empty: the next free DisplayState<n>; `replace`: over a state of
  // that name), and one brought back in one undo step.
  void saveDisplayState(const QString& name, bool replace);
  void applyDisplayState(const QString& name);
  // Display State ▸ of a named view's row: None and the design's states,
  // the view's checked; a pick saves the view again with it.
  QMenu* namedViewStateMenu(QWidget* owner, const QString& view);
  // Appearance ▸ of the view's and the Browser's menus of bodies and faces
  // (mitcad#4924, BrowserAppearanceMenu.cpp): a submenu of `owner` with the
  // design's appearances (the one every target shows checked), the recent
  // ones, the library's by class and More… (the Appearance tool with
  // `targets`); filled when it opens. A pick gives the bodies among
  // `targets` the appearance and the faces among them their own, in one
  // undo step. `bound` marks it with fx as materialMenu does.
  QMenu* appearanceMenu(QWidget* owner, const Selection& targets, bool bound = false);
  // The Printers or the Processes manager (mitcad#655, mitcad#1135;
  // Make › 3D Print › Printers… and Processes…, Edit… of 3D Print's and
  // Property Sets' Printer and Process rows): the manager of `kind`
  // (printer or process; the Printers manager for none) with the item
  // `key` ("<place>/<id>") selected, the design's choice for an empty key.
  // With no design open it works on the libraries (ManagerHosts). The
  // window follows the model.
  void openProfiles(const QString& kind, const QString& key);
  // Tools › Libraries › Material, Printer and Process Library… (mitcad#1250)
  // and the Material tool's Material Library…: the manager of `kind`
  // (material, printer or process) on My library (openPlace), with or
  // without a design. `closed` is called once when the manager closes next
  // (the Materials manager only).
  void openLibrary(const QString& kind, std::function<void()> closed = {});
  // Edit Materials… and Edit Appearances… of the Material and Appearance
  // tools' pickers (mitcad#1415): the Materials manager on the material
  // `key` ("<place>/<id>"; empty: This design first, as Edit Materials),
  // the Appearances window on the appearance `id` (empty: the one it
  // showed). `closed` is called once when the window closes next.
  void editMaterialsOn(const QString& key, std::function<void()> closed);
  void editAppearancesOn(const QString& id, std::function<void()> closed);
  // A body's, an occurrence's or a component's own process settings in
  // the settings form (mitcad#655): `owner` its uid, `name` as the design
  // shows it (3D Print's own-settings links, Property Sets' Edit… of
  // Process), `occurrence` its path (OwnSettingsDialog::setOwner).
  void openOwnSettings(const QString& owner, const QString& name, const QString& occurrence = QString());
  // A print plate's own settings in the same window and form (mitcad#1050,
  // Plates…' Plate Settings…): `plate` its id, `name` its name.
  void openPlateSettings(const QString& plate, const QString& name);
  // A manager closed after it changed a library without a design
  // (mitcad#1135): the other managers read the libraries again.
  void librariesChanged();
  // Purge Volumes (mitcad#705; 3D Print's Purge volumes row): the table of
  // the filament slots of `bodies` (uids, in the order printed). The window
  // follows the model.
  void openPurgeVolumes(const QStringList& bodies);
  // Reorient Design (mitcad#502): the whole design turned by quarter turns,
  // previewed while its dialog is open; OK keeps it as one undo step.
  void openReorient();
  // Replace Component (mitcad#2640): the component of the occurrence at
  // `path` ("O1/O4"), in all its places or that one, replaced by a design
  // file or another component, previewed while its dialog is open; OK
  // keeps it as one undo step.
  void openReplaceComponent(const QString& path);
  // File › Design Properties… (mitcad#1088): the design's summary (the
  // root's property set Summary) and statistics; OK sets the summary's
  // edited fields as one undo step (`set_design_summary`).
  void openDesignProperties();
  // Optimize Design… (mitcad#5143): the design's unused resources with
  // their sizes (OptimizeDesignDialog); Remove takes the checked ones out
  // as one undo step (`remove_unused_resources`, Optimize Design).
  void openOptimizeDesign();
  // The design's length unit (the browser rows' Change Active Units and
  // Manage › Design › Units…, mitcad#1982): the Units dialog's Design
  // length unit and Sketch length decimal places (mitcad#3401,
  // UnitsDialog); a new unit, new places or both are one undo step
  // (`set_units`).
  void changeUnits();
  // Find in Browser for an item picked in the view (a face finds its body).
  void findInBrowser(const SelectionItem& item);
  // Dependencies… (mitcad#5752, app/COMMANDS.md "Dependencies of a design
  // object"): the read-only window of what `of` (the `dependencies`
  // query's `of`, browser/DependenciesDialog.hpp's dependencyTarget) is
  // made from and what is made from it, with the view's and the Timeline's
  // highlight of the chosen row and Fit, Find in Browser, Find in Timeline
  // and Edit on it. One modeless window (mitcad#6964): while it is open it
  // shows `of` and comes to the front. False, and nothing opens, for an
  // empty `of`.
  bool showDependencies(const QJsonObject& of);
  // Closes it, its highlight with it: its design's window closes or takes
  // another design.
  void closeDependencies();
  // Whether it is the active window: the 3D mouse moves the view then too.
  bool dependenciesActive() const;
  // Selection sets (mitcad#2192, app/COMMANDS.md "Selection Sets"). The
  // members of a selection for Create Selection Set and a set's Add
  // Selection and Replace with Selection: the selected Browser rows a set
  // takes (a feature's row as the feature), else the items when every one
  // is a member a set takes (browser/SelectionSets.hpp); empty otherwise.
  QJsonArray selectionSetMembers(const Selection& items) const;
  // Create Selection Set: a set of the members under the next free name
  // (SelectionSet1, ...), one undo step, its row then renamed in place;
  // logged "Created selection set SelectionSet1: body F2.b0, feature F1".
  void createSelectionSet(const QJsonArray& members);
  // Construction sets (mitcad#2514, app/COMMANDS.md "Construction Sets").
  // New Construction Set: a set of `component` (the active one when empty)
  // under the next free name (ConstructionSet1, ...), made the active set,
  // one undo step; its row (under the occurrence `occurrence`, the
  // component's first when empty) then renamed in place; logged "Created
  // construction set ConstructionSet1 in Root".
  void createConstructionSet(const QString& component = QString(), const QString& occurrence = QString());
  // Activate and Deactivate on a set's row and the Surface tab: one undo
  // step each, logged "Activated construction set Guides", "Deactivated
  // construction set Guides". Deactivate does nothing while none is active.
  void activateConstructionSet(const QString& name);
  void deactivateConstructionSet();
  // Move to Construction Set and Remove from Construction Set on the rows
  // of bodies, sketches and construction geometry: the row and the rows of
  // the same component selected with it into the set (out of the one they
  // are in), or out of their sets; one undo step per set, logged
  // "Construction set Guides: 3 members".
  void moveToConstructionSet(const QString& set, const BrowserNode& node);
  void removeFromConstructionSets(const BrowserNode& node);
  // The view's context menu Hide submenu (mitcad#347): the bodies (uids) and
  // the occurrences (paths) of the faces, edges, vertices and bodies of the
  // selection, each once; no occurrence for the root component's bodies.
  static QStringList hideableBodies(const Selection& items);
  static QStringList hideableOccurrences(const Selection& items);
  // Hide Body and Hide Component: the same visibility commands as the light
  // bulbs, one undo step.
  void hideBodies(const Selection& items);
  void hideOccurrences(const Selection& items);
  // Its joint origins (a library component's mount frames, mitcad#7679):
  // the features of those selected that are shown, the one component they
  // all belong to (none when they are of several), and Hide Joint Origin:
  // each one's own light bulb, one undo step.
  QStringList hideableJointOrigins(const Selection& items) const;
  QString originsComponent(const Selection& items) const;
  void hideJointOrigins(const Selection& items);
  // Hide Origins and Show Origins of a component (mitcad#3997): its origin
  // and joint origins hidden or shown for it alone, in every occurrence;
  // one undo step, also in a read-only window, as the light bulbs.
  void setOriginsShown(const QString& component, bool show);
  // Individual Opacity… of a component (mitcad#8085, IndividualOpacity.cpp):
  // asks how opaque it is drawn while it is inactive; OK sets it, Use Global
  // clears it.
  void editIndividualOpacity(const QString& component);
  // Hide/Show (`view.toggle_visibility`, key V; mitcad#2356, GitHub
  // mitcad/Mitcad#612): the light bulbs of what the items are, each once:
  // the bodies of the faces, edges, vertices and bodies, the occurrences of
  // the components (not the root), the sketches of the sketches, profiles,
  // sketch curves and sketch points, the construction planes, axes and
  // points (not the origin's), and the joint origins. All hidden when the
  // first is shown, else all shown, one undo step (setTargetsVisible). One target alone goes as its
  // row's eye does (toggleVisibility: Isolate, the hidden occurrences above
  // it, its Show When removed). False when the items have none. The
  // Browser row's Hide/Show (on the rows selected with it) and the view's
  // Hide submenu (hideBodies, hideOccurrences, hideJointOrigins) run the
  // same.
  // Any other row with an eye that is selected (a joint, an analysis, an image
  // reference, a folder, a study) goes with them by its own eye's commands
  // (mitcad#8158).
  bool toggleItemsVisibility(const Selection& items);
  // Isolate and Unisolate (`view.isolate`, `view.unisolate`; mitcad#2482,
  // GitHub mitcad/Mitcad#613), the Browser row menu's entries as commands
  // that Keyboard Shortcuts binds. isolateItems isolates what the items
  // are, each once (isolationTargets): the bodies of the faces, edges,
  // vertices and bodies, in the occurrence picked, and the occurrences of
  // the components (not the root); one undo step run as the light bulbs
  // run theirs (runVisibilityCommands: during a command outside its undo
  // range, mitcad#2769), logged "Isolated body F2.b0, component C1 in O1"
  // once it applied ("... (during Extrude)" in a command; "Isolate ...
  // refused" when refused, the reason said where). False when the items
  // have none. unisolate shows everything again ("Unisolated"); false when
  // nothing is isolated. The row menu's Isolate (the body and component
  // rows selected with the row, or the row alone; mitcad#4572), a selection
  // set's Isolate (its bodies and placed components) and Unisolate run the
  // same.
  bool isolateItems(const Selection& items);
  bool unisolate();
  // Whether isolateItems has a target among the items (the view's context
  // menu offers Isolate then; mitcad#3097).
  bool offersIsolate(const Selection& items) const { return !isolationTargets(items).isEmpty(); }
  // Isolate Component in the view's context menu (mitcad#3400): the
  // occurrence that places the bodies of the items, as its Browser row
  // isolates it (a Component item with the occurrence's full path, its
  // component as the owner), when every item is a face, edge, vertex or
  // body and all of them lie in that one placed occurrence; an invalid item
  // otherwise (the root's geometry, several occurrences, other kinds).
  // isolateItems({target}) isolates it.
  SelectionItem componentIsolationTarget(const Selection& items) const;
  // Transparent (mitcad#1093), in the view's and the browser's context
  // menus: the bodies of the faces, edges, vertices and bodies of the items
  // and the occurrences of their components (not the root), each once.
  // offersTransparent: the items have such a target; allTransparent: every
  // target is transparent now (the entry is checked); setTransparent makes
  // them all transparent or opaque, one undo step (one command as its own),
  // in any mode as the light bulbs, and logs "Transparent: Body2, Part:1"
  // or "Opaque: ...".
  static bool offersTransparent(const Selection& items);
  bool allTransparent(const Selection& items) const;
  void setTransparent(const Selection& items, bool transparent);
  // Transparent by its key (`view.toggle_transparent`, Ctrl+T; mitcad#7412):
  // the items' targets as the menus' entry changes them, all opaque when
  // every one is transparent, else all transparent. False when the items
  // have none.
  bool toggleTransparent(const Selection& items);
  // Keep Screen Size (mitcad#4634): whether the Browser's and the view's
  // menus offer it for a feature (a construction plane or axis of an
  // editable design), whether it is drawn at a size on the screen now, and
  // switching it, one undo step, logged "Keep Screen Size of Plane1: on".
  bool offersScreenSize(const QString& uid) const;
  bool datumScreenSized(const QString& uid) const;
  void setDatumScreenSize(const QString& uid, bool on);
  // Reset Size and Position (mitcad#8084), offered as Keep Screen Size is:
  // why a construction plane or axis has nothing to reset (no size and no
  // shift of its own), empty when it has; and clearing both, one undo step,
  // logged "Size and position of Plane1 reset".
  QString datumResetBlocked(const QString& uid) const;
  void resetDatumDrawing(const QString& uid);
  // Selectable in the view's context menu (mitcad#3292), the rows'
  // Selectable (mitcad#3244) for the selection: each body of the faces,
  // edges, vertices and bodies in the occurrence it was picked in, and the
  // selected components' whole occurrences. Checked while the view picks
  // every target (allSelectable; a new design's are); setSelectable runs
  // set_selectable for those that change, one undo step (one command as its
  // own), in any mode as the light bulbs, and logs "Unselectable: Body2,
  // Part:1" or "Selectable: ...". A body or occurrence inside an occurrence
  // left out stays out until that one is selectable again; the Browser
  // still selects them all.
  static bool offersSelectable(const Selection& items) { return offersTransparent(items); }
  bool allSelectable(const Selection& items) const;
  void setSelectable(const Selection& items, bool selectable);
  // The selection card's Component row (mitcad#4355) for the selected
  // placed components, as their rows' entries: allGrounded while every one
  // is grounded; groundOccurrences grounds (or ungrounds) those that differ,
  // one undo step, logged "Ground Base:1, Lid:1"; componentMaterialMenu is
  // Material ▸ of their bodies (one component's, placed once or more, as its
  // row's Material ▸), a menu of `owner`. Several components (mitcad#4398):
  // a pick asks first once for all of them, and a linked one whose
  // material the Assembly policy sets in its linked design is left out.
  bool allGrounded(const Selection& items) const;
  void groundOccurrences(const Selection& items, bool grounded);
  QMenu* componentMaterialMenu(QWidget* owner, const Selection& items);
  // The view's context menu Delete submenu (mitcad#494), each one undo
  // step: Delete Body takes the bodies out (a remove_body feature in each
  // body's component), Delete Component deletes the occurrences, and a
  // feature is deleted as the browser's Delete does (the features that use
  // it too, when the user says so). `cells`: the features are the
  // timeline's cells, and the folded cell of an operation's mounts stands
  // for all of them (mitcad#7328).
  void deleteBodies(const Selection& items);
  void deleteOccurrences(const Selection& items);
  void deleteFeature(const QString& uid);
  void deleteFeatures(const QStringList& uids, bool cells = false);
  // A mounted component's entries in the Browser's, the view's and the
  // timeline's menus (mitcad#7328): whether Mount Component mounted it, and
  // with others in one operation; Take Out of Set (a mount of its own, its
  // place, holes and fasteners as they are; asks first only when the
  // others' even spacing breaks) and Separate into Features (the mount, or
  // with `whole` all of its operation's, dissolved; always asks). Each one
  // undo step.
  bool isMounted(const QString& component) const;
  bool isMountedInSet(const QString& component) const;
  void takeMountOut(const QString& component);
  void separateMounts(const QString& component, bool whole);
  static QString takeMountOutText();
  static QString separateMountsText();
  static QString separateMountsTip();
  // An unhandled Delete in the view/window uses the same feature selection.
  void deleteSelection(const Selection& items);
  // Why the things of `kept` (the `keep` of `delete_plan`, mitcad#7409, and
  // of `delete_set_plan`, mitcad#7845) stay: a sentence for each cause, the
  // things that share it in one, without its period. `shown` gives a
  // feature's name as it is shown from its uid and its stored name.
  using ShownFeatureName = std::function<QString(const QString& uid, const QString& name)>;
  static QStringList keptReasons(const QJsonArray& kept, const ShownFeatureName& shown);
  // Copy and Paste of bodies between designs (mitcad#4094, reference/solid-features.md
  // "copy_bodies" and "paste_bodies"). copyItems copies the
  // bodies (each where it is shown) and the occurrences among the items
  // (other kinds left out) with the model's `copy_bodies` onto the system
  // clipboard, so that the Paste of any design window of the application
  // takes them; one occurrence alone is also Paste's and Paste New's
  // occurrence in this design, as before (mitcad#3658). offersCopy: the
  // items have a body or an occurrence. offersPaste: Paste has something
  // here (copied bodies, or an occurrence or a sketch copied in this
  // design); pasteHere pastes it into the active component (the view's menu
  // over empty space), as the active component's Browser row's Paste does,
  // and a sketch into its source's component.
  static bool offersCopy(const Selection& items);
  void copyItems(const Selection& items);
  // The planar sketch that the items are, for copySketch; empty when they
  // are anything else, a 3D sketch or several sketches.
  QString sketchToCopy(const Selection& items) const;
  // Copy of a planar sketch as a sketch of its own (mitcad#2904): keeps the
  // sketch for Paste (pasteSketch).
  void copySketch(const QString& uid);
  bool offersPaste() const { return pasteKind() != PasteKind::None; }
  void pasteHere();
  // Find in Design (mitcad#350): the window that finds components and
  // bodies by name and shows, hides, selects or gives them an appearance
  // all at once; opened by the magnifier button (on the browser's title
  // row) or the command.
  QToolButton* findButton() const { return m_findButton; }
  void openFind();
  // Bindings (mitcad#809; Bindings.hpp): Suppress When… of a feature and
  // Show When… of a body or an occurrence (its path, "O1/O4"). Each sets
  // the expression the dialog gives (one undo step), or removes it. An
  // appearance or a material varies with an option by the fx of the
  // Appearance and Material tools (mitcad#861, mitcad#1059).
  void suppressWhen(const QString& feature);
  // Suppress Features and Unsuppress Features (GitHub mitcad/Mitcad#600,
  // mitcad#2314): the features, in timeline order, as one undo step.
  // Suppressing asks once about the union of their active dependents
  // (those whose suppression follows no condition): Suppress All (with
  // the model's `dependents`), Suppress Only This or Cancel; no question
  // when there are none, and none when unsuppressing.
  void setFeaturesSuppressed(const QStringList& uids, bool suppress);
  // The features Suppress Features / Unsuppress Features act on when asked
  // on `uid` (mitcad#2376). From a browser row (a feature or a joint row),
  // Delete's rule: when the row is selected, the features of the selected
  // feature and joint rows (those of its selection set, rowsToDelete);
  // else that row's feature alone. From the timeline (`row` invalid), its
  // selection when the feature is in it, else the feature.
  QStringList featuresToSuppress(const QString& uid, const BrowserNode& row) const;
  void showBodyWhen(const QString& body);
  void showOccurrenceWhen(const QString& path);
  // A message history's row about a feature clicked (mitcad#1042): the
  // feature selected on the timeline and in the Browser, as the failures
  // summary reveals it, without saying its error again. False when the
  // design has no such feature (any more).
  bool selectFeature(const QString& uid) { return reveal(uid, false); }
  // The Drawing workspace's Drawings card (mitcad#1990,
  // drawings/DrawingsPanel): a drawing's row's right-click menu as the
  // Browser's Drawing row has it (Open, Rename, Delete), then Create
  // Drawing… in its component; Rename runs `startRename` (the card edits
  // the name in its own list), and renameDrawing takes the new name.
  void drawingMenu(const QString& drawing, const QString& component, const QString& name, const QPoint& at,
                   const std::function<void()>& startRename);
  void renameDrawing(const QString& drawing, const QString& name);
  // Setups, operations and toolpath patterns in the design's services
  // (mitcad#7223, BrowserControllerCam.cpp; targets as browser/CamRows.hpp
  // has them): the row of a target selected in the Browser, false when it
  // has none (any more); the target of a row, empty for any other row; and
  // its name now, empty when it is deleted.
  bool revealCam(const QJsonObject& target);
  QJsonObject camTargetOf(const BrowserNode& node) const;
  QString camTargetName(const QJsonObject& target) const;
  // The comments whose rows get the comment's mark: each one's target and
  // words. Shown by the refresh() that follows, which has the rows.
  void setCamComments(const QVector<std::pair<QJsonObject, QString>>& comments) { m_camComments = comments; }

protected:
  // Logs where the magnifier button is, for UI tests.
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  // The Materials manager and the Printers or Processes manager, made the
  // first time and shown (openMaterial, openProfiles, openLibrary); `first`
  // whether it was made now.
  MaterialsDialog* showMaterialsManager(bool* first);
  ProfilesDialog* showProfilesManager(bool processes, bool* first);
  // What the window's buttons do with its targets (selected results, or all).
  void findVisibility(bool show);
  void findShow();
  void findHide();
  void findAppearance();
  void findSelect();
  void findPicked();
  void findReveal();
  // The items of results: bodies by uid and occurrence, components by their
  // occurrence.
  static Selection findItems(const QVector<FindResult>& results);
  void logFindButton();

  // Connects a signal of the browser or the timeline to a slot, queued:
  // the slot may change the model, which rebuilds the widget that emitted
  // it. A call that comes while a job computes the model (P7: posted before
  // the job began, or the end of a drag that the progress dialog cut short)
  // waits until the job is done; a menu is not shown then (dropWhenBusy).
  template <typename Sender, typename... Args>
  void follow(Sender* sender, void (Sender::*signal)(Args...), void (BrowserController::*slot)(Args...),
              bool dropWhenBusy = false);
  void pickItems(const Selection& items);
  // Rows picked in the browser: the items of the rows, and the features of
  // the feature rows under sketches (mitcad#177). Their features are
  // selected in the timeline too.
  void pickRows(const Selection& items, const QStringList& features);
  void pickRowsOfTree(const Selection& items, const QStringList& features);
  // Selects the items; the browser shows the rows of these features too.
  void pick(const Selection& items, const QStringList& features);
  // What selecting features selects: their sketches, datums or bodies, or
  // the features themselves (a command whose active input takes that
  // feature; one that made no body).
  Selection featureItems(const QStringList& uids) const;
  // The item of a feature itself: an Intersection Curve's is its curve
  // (featureCurveItem, mitcad#1417).
  SelectionItem featureItem(const QString& uid) const;
  // Whether the running command's active input takes the feature itself
  // (DocumentHost::takesFeature): an input that takes only Intersection
  // Curves (the sketch's Project and Intersect) leaves other features,
  // whole sketches among them, to their rows' items, as before it took any.
  bool takenAsFeature(const QString& uid) const;
  // The mounted component of the Build mount whose timeline cell is
  // `joint`'s, as a Browser component row picks it (mitcad#4606: a pattern
  // of components takes a mount's cell as its component); none when it
  // has no occurrence.
  SelectionItem mountCellComponent(const QString& joint) const;
  // The features of `uids` that are not taken as features: the browser
  // shows their rows as selected.
  QStringList notTakenAsFeatures(const QStringList& uids) const;
  void editFeature(const QString& uid);
  void markerDragged(int position);
  void browserMenu(const BrowserNode& node, const QPoint& at);
  // What a body row's Appearance… and Material… are for (mitcad#703): every
  // selected body when the row is one of them, else the row's body alone.
  QStringList menuBodies(const BrowserNode& node) const;
  // What a body's or an occurrence's row starts Move/Copy with (mitcad#735):
  // the selected items of the row's kind when the row is one of them, else
  // the row's item alone.
  Selection menuMoveItems(const BrowserNode& node) const;
  // What a body row's Move to Component… starts with (mitcad#3824): the
  // selected bodies of the row's component placed by the row's occurrence,
  // the rows a drag of it would take (mitcad#3413), when the row is one of
  // them; else the row's body alone. The row's body first.
  QStringList menuMoveBodies(const BrowserNode& node) const;
  // Folders in the Browser (mitcad#2103, BrowserOrder.hpp). What a
  // component row's Move to Folder is for: the occurrences (paths) of the
  // selected component rows placed where the row's occurrence is, when the
  // row is one of them, else the row's alone.
  QStringList menuOccurrences(const BrowserNode& node) const;
  // Remove Component (mitcad#8216): ends the placement of the row, and of the
  // component rows selected with it, at the timeline's marker.
  void removeComponents(const BrowserNode& node);
  // Occurrences (paths, of one parent) moved into `folder` of their
  // parent's occurrences, or out of their folders with an empty one; bodies
  // (uids, of `component`) into a folder of its Bodies folder or out. One
  // undo step (`Move 2 Components to Frame`, `Take 3 Bodies out of their
  // Folder`; one occurrence or body: the model's own name), logged
  // ("Moved 2 components to Frame", "Took 3 bodies out of their folder").
  // With `renameNext`, the folder's row is renamed in place next (New Folder,
  // its proposed name selected); `at` is the occurrence path of the rows
  // the folder's row is under.
  void moveOccurrencesToFolder(const QStringList& paths, const QString& folder, bool renameNext = false);
  void moveBodiesToFolder(const QString& component, const QString& at, const QStringList& bodies,
                          const QString& folder, bool renameNext = false);
  // Sketches or construction features (mitcad#7754), as
  // moveBodiesToFolder: into a folder of the component's Sketches or
  // Construction folder, or out (`Move 3 Sketches to Wing`).
  void moveFeaturesToFolder(bool sketches, const QString& component, const QString& at, const QStringList& features,
                            const QString& folder, bool renameNext = false);
  // Dissolve Folder on a folder's row: everything in it out of it, nothing
  // deleted; one undo step `Dissolve Folder Frame`, logged "Dissolved
  // folder Frame".
  void dissolveFolder(const BrowserNode& folder);
  // A selection set's row (mitcad#2192): Select picks every member, as a
  // click on the row does; Add Selection and Replace with Selection change
  // its members to the selection's (one undo step, logged "Selection set
  // Favourites: 3 members"); Remove from Set on a member's row takes it out.
  void selectSet(const QString& name);
  void changeSetMembers(const QString& name, bool replace);
  void removeFromSet(const BrowserNode& member);
  // Clear Selection Set (mitcad#3102): the set emptied and kept, one undo
  // step (`set_selection_set_members` with no members), logged "Cleared
  // selection set Favourites". Find All in Browser: every member's own
  // rows opened to and selected (BrowserPanel::revealSetMembers), logged
  // "Found the 3 members of Favourites in the browser".
  void clearSet(const QString& name);
  // Remove Set (mitcad#3268): the set alone, asked first when it has items.
  void removeSet(const BrowserNode& set);
  void findSetInBrowser(const QString& name);
  // The number of members the model lists for a set (none for an unknown
  // set).
  int setMemberCount(const QString& name) const;
  // Delete on member rows (mitcad#2219): their links leave their sets
  // (setMemberRemovals), one undo step; their items stay. Logged per set
  // "Removed Block, Sketch1 from selection set Favourites".
  void removeSetMembers(const QVector<BrowserNode>& members);
  // The members of a row's menu: the selected rows a set takes when the
  // row is one of them, else the row's own.
  QJsonArray menuSetMembers(const BrowserNode& node) const;
  // The occurrences of a folder's row (ComponentFolder), by path, and every
  // body's folder in the component of a body folder's row, by uid.
  QStringList folderOccurrences(const BrowserNode& folder) const;
  QHash<QString, QString> bodyFoldersOf(const QString& component) const;
  // Sketches and construction geometry (mitcad#7754): every sketch's or
  // construction feature's folder in the component, by uid, and those
  // folders in the Browser's order, also of features after
  // the timeline marker or in a construction set, which keep theirs; what a
  // folder's row lists; and what a row's Move to Folder is for, the
  // selected rows of its kind and component when the row is one of them,
  // else the row's own (none for a row its Sketches or Construction folder
  // does not list: in a construction set, under the feature that uses it).
  QHash<QString, QString> featureFoldersOf(bool sketches, const QString& component) const;
  QStringList featureFolderNames(bool sketches, const QString& component) const;
  QStringList featureFolderRows(const BrowserNode& folder) const;
  QStringList menuFolderFeatures(const BrowserNode& node) const;
  // Body or component rows dragged onto a row that takes them
  // (BrowserPanel::dropFor): into its folder, or out of their folders;
  // component rows before or after a sibling's row (mitcad#2104); a block of
  // manual G-code moved in its setup (mitcad#2532, moveCamManualCode).
  void rowsDropped(const QVector<BrowserNode>& sources, const BrowserNode& target, BrowserDrop place);
  // Rows dropped on a selection set's row (mitcad#3261,
  // BrowserPanel::rowsDroppedOnSet): their members added to the set's
  // (`set_selection_set_members` with `add`, which keeps the set's members
  // and skips those it has), one undo step; their items stay where they
  // are. Logged "Dropped on selection set Favourites: body F2.b0" and
  // "Selection set Favourites: 4 members".
  void addDroppedToSet(const QVector<BrowserNode>& sources, const QString& set);
  // Component rows dropped into another parent's row or the root's
  // (mitcad#3194, BrowserDrop::Into): Move to Component's move without its
  // dialog. A rigid group's other members are offered to go along (Move
  // Together, the default; Move Alone; Cancel), the move is checked by the
  // model again before the one `reparent_occurrence` (one undo step,
  // `Move Pin:1 to Base`), a refusal changes nothing and says why in the
  // status line; logged "Moved Pin:1 to Root/Base:1".
  void reparentDropped(const QVector<BrowserNode>& sources, const BrowserNode& target);
  // What the model says of each parent for dragged occurrences
  // (BrowserPanel::setParentCheck): as Move to Component lists them, with
  // the rest of their rigid group as it offers by default, the reasons in
  // the interface language; every parent refused while the design cannot
  // be changed.
  browser_order::ParentVerdicts parentVerdicts(const QStringList& occurrences);
  // Body, sketch and construction rows of one occurrence dropped onto a
  // component's row or the root's (mitcad#3413, GitHub mitcad/Mitcad#1143):
  // Move to Component into that component, checked by the model again
  // first; a refusal changes nothing and says why in the status line. When
  // more goes with them than was dragged (the features that use a sketch
  // or a plane, bodies a feature ties), the Move to Component dialog asks,
  // on that destination; else the one `move_to_component` (one undo step),
  // logged "Moved Plane1 to Root/Child:1".
  void moveDropped(const QVector<BrowserNode>& sources, const BrowserNode& target);
  // What the model says of each component the dragged body, sketch or
  // construction rows could move into (BrowserPanel::setMoveCheck): Move to
  // Component's destinations for them, by occurrence path, the reasons in
  // the interface language; every one refused while the design cannot be
  // changed or the move has a problem of its own.
  browser_order::ParentVerdicts moveVerdicts(const QVector<BrowserNode>& sources);
  // The order of components among their siblings (mitcad#2104,
  // BrowserOrder.hpp): occurrences (paths, of one parent) put into the
  // group `folder` of their siblings (empty: no folder) before `anchor`
  // (after it with `after`; at the group's end without one), one undo step
  // (`Reorder Rail:1`, `Reorder 2 Components`; with a change of folder its
  // name), logged "Reordered Rail:1 before Post:1". Move Up and Move Down
  // of a component's row: before the row above it in its group, after the
  // one below.
  void reorderOccurrences(const QStringList& paths, const QString& folder, const QString& anchor, bool after);
  // Folders' rows of one list (mitcad#8211) put before the folder's row
  // `anchor` of that list, or after it with `after`: one undo step
  // (`Reorder Frame`, `Reorder 2 Folders`), logged "Reordered Frame before
  // Rails"; a drop, and Move Up and Move Down of a folder's row.
  void reorderFolders(const QVector<BrowserNode>& folders, const BrowserNode& anchor, bool after);
  void timelineMenu(const QString& uid, const QPoint& at);
  // A feature's menu, the same in the timeline and on its rows under
  // sketches in the browser (mitcad#177): `row` is the browser's row, or
  // none in the timeline.
  // `mount`: the menu of that component's mount alone, `uid` its joint: a
  // row of the list on hover over an operation's folded cell (mitcad#7328),
  // which has no cell of its own.
  void featureMenu(const QString& uid, const QPoint& at, const BrowserNode& row, const QString& mount = QString());
  // The timeline's menu on one of several selected features (mitcad#7409),
  // `selected`, `uid` among them: no entry that works on `uid` alone.
  void selectedFeaturesMenu(const QString& uid, const QPoint& at, const QStringList& selected);
  void findInTimeline(const QString& uid);
  // The timeline's search was cleared (mitcad#179): the selection from
  // before it again.
  void restoreSearchSelection();
  // A slow second click on a browser row (mitcad#177).
  void renameClicked(const BrowserNode& node);
  // A slow second click on a timeline feature (mitcad#4576): its rename in
  // the timeline's presentation, as F2 there starts it.
  void timelineRenameClicked(const QString& uid);
  // Timeline groups (P9): a group's menu, and grouping features.
  void groupMenu(const QString& name, const QPoint& at);
  void groupFeatures(const QStringList& uids);
  void ungroupFeatures(const QString& group);
  // Auto Fix (mitcad#1223): whether any of the features has a warning the
  // model can write into its definition, and the model's auto_fix of them
  // (one undo step), its summary logged and shown in the status bar.
  bool autoFixable(const QStringList& uids) const;
  void autoFix(const QStringList& uids);
  // Bring the Holes Along (mitcad#4374): a mount's linked points and holes
  // moved after the step that moved its component (`build_mount_refresh`);
  // `name` is the one logged. `whole`: those of every mount of its
  // operation that is out of date (mitcad#7328).
  void bringHolesAlong(const QString& component, const QString& name, bool whole = false);
  // Project Again (mitcad#1303): the sketch's linked projections that no
  // longer follow their sources made anew (one undo step), what stays on
  // the old curves shown in the status bar.
  void projectAgain(const QString& sketch);
  // Project Sketch Again (mitcad#4678): the sketch opened, and the
  // command's panel started in it (DocumentHost::startSketchCommand,
  // mitcad#4799), its preview listing what changes before OK keeps it.
  void projectSketchAgain(const QString& sketch);
  // Detach from Source and Link to Source (mitcad#3200): a Reference Faces
  // or Reference Edges keeps the shape it has now, or follows its sources
  // again (one undo step); a refusal (a source gone) shown in the status
  // bar.
  void setReferenceLinked(const QString& uid, bool linked);
  // Acknowledged warnings (mitcad#1935): the features' warnings marked seen
  // (`acknowledged`), or shown again; one undo step, logged.
  void acknowledgeWarnings(const QStringList& uids, bool acknowledged);
  // Show Dimensions of a sketch's row (mitcad#1772): its dimensions drawn
  // in the view outside sketch mode, or no longer; one undo step, display
  // state as a light bulb (in every mode, also in a read-only design).
  void setSketchDimensionsShown(const QString& sketch, bool shown);
  // Selectable of a body's or a sketch's row (mitcad#3244): the view picks
  // its geometry in the row's occurrence again, or leaves it out while it
  // stays shown; one undo step, display state as a light bulb (in every
  // mode, also while sketching or in a command).
  void setSelectable(const BrowserNode& node, bool selectable);
  void browserDoubleClicked(const BrowserNode& node);
  // A plain click on a named view's row (mitcad#5677): the view shown.
  void namedViewClicked(const BrowserNode& node);
  // CAM (mitcad#1013): a setup's or an operation's place among its
  // siblings (-1: not found); a setup moved to `index`, an operation moved
  // to `index` of `setup` (another setup takes it there), one undo step
  // each; an operation dragged onto another operation (into its place) or
  // onto a setup (last in it), logged "Browser CAM drop: <source> onto
  // <target>".
  int camIndex(const BrowserNode& node) const;
  void moveCamSetup(const BrowserNode& node, int index);
  void moveCamOperation(const BrowserNode& node, int setup, int index);
  void camDropped(const BrowserNode& source, const BrowserNode& target);
  // A lathe setup's block of manual G-code dragged within its setup
  // (mitcad#2532, BrowserPanel::dropFor) and let go on `target`: it follows
  // the operation before that place in the program (cam::manualCodeMoved),
  // one undo step (Move <block>), logged "CAM manual G-code <block> moved
  // after <operation> of <setup>" (or "to the program start of <setup>").
  // Its Delete (the menu's and the Delete key's) is deleteNodes'.
  void moveCamManualCode(const BrowserNode& node, const BrowserNode& target, BrowserDrop place);
  void toggleVisibility(const BrowserNode& node);
  // The commands of a row's eye that set it to `show` (a body's, an
  // occurrence's, a sketch's, a folder's, a joint's, a CAM row's ...), and
  // the undo step's name when it is not the model's own; false for a row
  // without one. toggleVisibility's after its rules for Isolate, the hidden
  // occurrences above and the joint origins; the eye swipe's (mitcad#5167).
  bool eyeCommands(const BrowserNode& node, bool show, QJsonArray& commands, QString& label);
  // Assembly Pose (mitcad#3494): a placed component's turned off or on for
  // the session (`set_assembly_pose`), from its row's marker or its menu;
  // logged "Assembly Pose on Arm:1" ("off"). No undo step.
  void toggleAssemblyPose(const BrowserNode& node);
  // A click on the Flat or Bent of a bent board's row: the board switched
  // to its other shape (commands/BoardSwitchCommands.hpp).
  void switchBoardShape(const BrowserNode& node);
  // Hide/Show (mitcad#2356): what a light bulb shows or hides, the body
  // (uid), the occurrence (path) or the sketch, construction feature or
  // joint origin (uid), with its name, its light bulb and its Show When
  // condition.
  struct VisibilityTarget {
    enum class Kind { Body, Occurrence, Feature };
    Kind kind = Kind::Body;
    QString id;
    QString name;
    bool visible = true;
    QString condition;
    SelectionItem item; // its row's
    // The component whose hidden origins hide this joint origin
    // (mitcad#3997); showing it shows them.
    QString hiddenOriginsOf;
  };
  VisibilityTarget bodyTarget(const QString& uid) const;
  VisibilityTarget occurrenceTarget(const QString& path) const;
  VisibilityTarget featureTarget(const QString& uid) const;
  QVector<VisibilityTarget> visibilityTargets(const Selection& items) const;
  QVector<BrowserNode> selectedEyeRows(const Selection& items) const;
  void toggleEyeRows(const QVector<VisibilityTarget>& targets, const QVector<BrowserNode>& rows);
  // The targets' light bulbs set to `show`, one undo step named `label`
  // when it has several commands. One target loses its Show When condition
  // (the model's rule, the status bar says so); of several, those with a
  // condition are left to it (mitcad#863). The names of those set go into
  // `changed`; false when nothing ran or the model refused.
  bool setTargetsVisible(const QVector<VisibilityTarget>& targets, bool show, const QString& label,
                         QStringList* changed);
  // The command that sets a target's light bulb.
  static QJsonObject targetCommand(const VisibilityTarget& target, bool show);
  // The commands that hide or show it: the one above, for a joint origin of
  // a component whose origins are hidden also (or only) theirs.
  void appendTargetCommands(const VisibilityTarget& target, bool show, QJsonArray& commands) const;
  // set_folder_visible of a component's origins.
  static QJsonObject originsCommand(const QString& component, bool show);
  // A selection set's eye (mitcad#3263, BrowserPanel::setEyeRows): the
  // light bulbs of its bodies, occurrences, sketches and construction
  // geometry, the selection as it is. Hidden while every one of them is
  // shown, else shown, one undo step (Show Favourites). Showing follows
  // the eyes' rules: a row left out by Isolate joins the isolation, the
  // hidden occurrences above a row are shown; of several, those with a
  // Show When condition are left to it (mitcad#863). One item: its own
  // row's eye.
  void toggleSetVisibility(const BrowserNode& set);
  // The commands of a set's eye that set the light bulbs of its rows
  // (BrowserPanel::setEyeRows) to `show`, as toggleSetVisibility runs them;
  // the names of the rows they set, and those left to Show When. Rows left
  // out by Isolate join it: their items added to `joining` when given (the
  // eye swipe during a command's panel), else an isolation command.
  void setEyeCommands(const QVector<BrowserNode>& rows, bool show, QJsonArray& commands, QStringList& names,
                      QStringList& kept, Selection* joining = nullptr) const;
  // The Browser row's Hide/Show: the selected rows' items when the row is
  // one of several selected (Hide/Show on all of them), else the row's eye.
  void rowVisibility(const BrowserNode& node);
  // An eye while Isolate is on (mitcad#1700): a row left out by the
  // isolation alone joins it, a row isolated on its own (with other items
  // isolated too) leaves it, one undo step that changes no light bulb.
  // False when the click is the light bulb's as before.
  bool toggleIsolated(const BrowserNode& node);
  // An eye hidden with an occurrence above its row (mitcad#1995): a click
  // shows every hidden occurrence above it, one undo step, its own light
  // bulb as it is. False when the row is not hidden so.
  bool showHiddenParents(const BrowserNode& node);
  // The isolation with a row's items added: the body, the occurrence, or
  // a Bodies folder's bodies.
  Selection isolationWith(const BrowserNode& node) const;
  // What Isolate isolates of the items (isolateItems, mitcad#2482).
  Selection isolationTargets(const Selection& items) const;
  // The eye of a component's Bodies, Sketches or Construction folder
  // (mitcad#1771), or of the root's Annotations folder (mitcad#2041): the
  // model's set_folder_visible, display state that changes no light bulb in
  // the folder.
  static QJsonObject folderCommand(const BrowserNode& node, bool visible);
  // The eye of a joint's row or of a Joints folder (mitcad#4351): the
  // commands that show (`show`) or hide it, appended to `commands` to run
  // as one undo step (JointEyes.hpp's jointEyeCommands); false for a row
  // without that eye or when nothing changes.
  bool jointEyeCommands(const BrowserNode& node, bool show, QJsonArray& commands) const;
  // A folder's Show All / Hide All: every light bulb in it set (the bodies
  // without a Show When condition, mitcad#863), Show All showing the folder
  // too, one undo step.
  void setFolderContents(const BrowserNode& node, bool show);
  // The sketches or construction features a Sketches or Construction
  // folder lists (not the sketches shown under their features, mitcad#1699).
  QStringList folderFeatures(const BrowserNode& node) const;
  // Whether a folder shows anything by its eye and its items' light bulbs:
  // Show All or Hide All in its menu.
  bool folderContentsShown(const BrowserNode& node) const;
  // The names of a component's bodies that follow a Show When condition,
  // which the Bodies folder's Show All / Hide All leave as they are
  // (mitcad#863), and what the folder says when they are all it holds.
  QStringList conditionedBodies(const QString& owner) const;
  static QString bodiesFollowConditions(const QStringList& bodies);
  // "Body2 follows its Show When and is left as it is." (mitcad#863): the
  // tooltip of Show All / Hide All of a folder that holds such bodies.
  static QString leftToConditions(const QStringList& bodies);
  // An occurrence's Show When condition by its path, or empty.
  QString occurrenceCondition(const QString& path) const;
  // One item set by hand lost its condition: the status bar says so.
  void conditionRemoved(const QString& name);
  // A bulk change (a folder, several items of the view's Hide, Find in
  // Design's Show or Hide) left items with conditions to them: logged
  // ("<label>[ <where>]: kept 1 following Show When: Body2") and said in
  // the status bar.
  void keptByConditions(const QString& label, const QString& where, const QStringList& kept);
  void activate(const BrowserNode& node);
  // A linked component's row (mitcad#3617, app/COMMANDS.md "Linked
  // component editing from the Browser"): the linked design it stands for
  // (linkedSourceOwner; empty for any other row), the source commands
  // offered for it (no Edit in Place in a read-only window, nothing for a
  // MitCad Cloud file the user cannot read), the control its row shows in
  // the Activate radio button's place (BrowserPanel::setLinkedRows), and
  // Edit in Place started from the row, logged "Browser linked Edit in
  // Place <component> (<how>)": the row's component, the linked design or a
  // component inside a design linked with its components, which that design
  // is then edited with as its active component (mitcad#3894).
  QString linkedOwnerOf(const BrowserNode& node) const;
  LinkedSourceCommands linkedCommandsOf(const QString& owner) const;
  BrowserPanel::LinkedRowControl linkedRowControl(const QString& component) const;
  void editLinkedInPlace(const QString& component, const QString& how);
  // The gear of a configurable component's row (mitcad#2778): its options'
  // card, as Edit Options… opens it. Logged "Browser gear click <path>".
  void optionsClicked(const BrowserNode& node);
  void rename(const BrowserNode& node, const QString& name);
  // Rename's fx on a component's or a body's row (mitcad#3861): the Formula
  // Editor on the name's formula (a new one starts with the name quoted);
  // OK names the row by it, and a formula the model refuses keeps the
  // editor open with the reason.
  void editNameFormula(const BrowserNode& node);
  void renameFeature(const QString& uid, const QString& name);
  void deleteNode(const BrowserNode& node);
  // A body row deletes only its body (mitcad#1287): Delete Body's
  // remove_body, with the other rows' deletions in one undo step.
  void deleteNodes(const QVector<BrowserNode>& nodes);
  // The features, the components of `otherCommands` and the bodies go in one
  // `delete_set` (mitcad#7845); its plan tells what goes with them. What this
  // design cannot change, or a feature that one it cannot change uses, stays
  // (mitcad#7409): the question then lists what goes, what stays and why.
  // `othersGone`: other items of the same Delete are gone already (a Build
  // mount's), so that a message does not say that nothing was deleted.
  void deleteTargets(const QStringList& features, const QJsonArray& otherCommands,
                     const QStringList& otherNames, const QStringList& skipped,
                     const QStringList& bodies = {}, bool othersGone = false);
  // Says that a Delete deleted nothing: everything of it is in `kept`
  // (the `keep` of `delete_set_plan`), with the linked design's actions when
  // they all stay for one.
  void showNothingDeleted(const QJsonArray& kept, bool othersGone);
  // The Delete key in the browser and the timeline: as deleteNode and
  // deleteFeature, except of model items while a drawing is open.
  bool keyDeletesModel();
  void deleteKeyed(const QVector<BrowserNode>& nodes);
  void deleteFeatureKeyed(const QStringList& uids);
  // Opens Flat Pattern on a sheet-metal body: its settings, or a new one
  // (mitcad#210).
  void editFlatPattern(const QString& body);
  // A saved Position's row (mitcad#3705): the design's joints driven there
  // (Show Position), and the Position captured again where they are now;
  // one undo step each, logged.
  void showPosition(const BrowserNode& node);
  void capturePositionAgain(const BrowserNode& node);
  void featuresClicked(const QStringList& uids);
  void reorder(const QString& uid, int index);
  // The marker to a place among the timeline's items
  // (DocumentSnapshot::timelinePlace), the model command of it, and the
  // log line of where it is: "Marker at 2 of 5" and, where entries of made
  // and copied components lie (mitcad#6671), ", after 1 of 2 entries
  // there".
  void setMarker(int position);
  // A playback button's: setMarker, then the marker in view (mitcad#6609).
  void playMarker(int position);
  bool runSetMarker(int place);
  void logMarker(int place) const;
  // The menu of such an entry: the marker rolled to right after it, and
  // its occurrence found in the Browser.
  void entryMenu(const QString& uid, const QPoint& at);
  void markerDragFinished(int position);
  void newComponent(const BrowserNode& node);
  // Hybrid assemblies (mitcad#171): the question before a component is made
  // in a root with modelled bodies, and Move to Component.
  HybridModel hybridModel();
  void componentsFromBodies(const BrowserNode& node);
  // Find Repeated Parts on a base feature (mitcad#1277).
  void findRepeatedParts(const QString& feature);
  void moveToComponent(const QJsonObject& selection);
  // Move to... on an occurrence: another parent for it (mitcad#219).
  void moveOccurrence(const BrowserNode& node);
  void moveHistory(const QString& uid);
  // Paste and Paste New from a component's Browser row: `target` is that
  // row's component, `targetName` its text; the copy goes into the active
  // component, so another row is refused with guidance (mitcad#3658).
  void paste(bool asNew, const QString& target, const QString& targetName);
  // Paste and Paste New of several copied occurrences (mitcad#4355): each
  // placed again (or as a new component) where its original is, Move/Copy
  // on all of them, one undo step.
  void pasteOccurrences(bool asNew);
  // Move/Copy on pasted components, by their occurrences' uids and names:
  // OK makes the paste (the undo steps after `depth`, `steps` of them) and
  // their places one step `label`, Cancel takes the paste back.
  void placePasted(int depth, int steps, const QStringList& uids, const QStringList& names, const QString& label);
  // The components copied in another design with their history, on the
  // system clipboard (mitcad#8101): `copied`, or `refused` with the reason;
  // empty when there are none or a sketch was copied here since.
  // offersPasteComponents: whether there are, without reading them.
  QJsonObject componentClip() const;
  bool offersPasteComponents() const;
  // Paste New of them into the active component; `target` as paste's.
  void pasteComponents(const QString& target, const QString& targetName);
  // What Paste takes (mitcad#4094): the occurrence copied in this design
  // (m_clipboard, Paste and Paste New as before; several, mitcad#4355:
  // m_clipboardOccurrences) while the clipboard holds this window's own
  // copy of them, or nothing of ours (text copied since); copied bodies of
  // this or another design otherwise.
  // Sketch: a copied sketch, unless bodies were copied after it.
  enum class PasteKind { None, Occurrence, Bodies, Sketch };
  PasteKind pasteKind() const;
  // The bodies on the system clipboard (`copy_bodies`' answer with the
  // design and the copy it came from); empty when there are none.
  static QJsonObject bodyClip();
  // Paste of copied bodies into the active component as the bodies of one
  // base feature (`paste_bodies`), then Move/Copy on them; one undo step,
  // Cancel takes it back. `target` as paste's (empty: the active one).
  void pasteBodies(const QString& target, const QString& targetName);
  // The occurrence path the active component is shown through (empty for
  // the root): where pasted bodies are selected for Move/Copy.
  QString activeOccurrencePath() const;
  // Paste of the sketch that copySketch keeps: its copy at the marker.
  // sketchToPaste: it is there and is what was copied last.
  bool sketchToPaste() const;
  void pasteSketch();
  // `say`: its error or warning on the status line too.
  bool reveal(const QString& uid, bool say = true);
  void updateFailures();
  bool canChange(bool visibilityOnly = false);
  // What canChange shows when the model cannot change: the design's
  // read-only reason, else the edit guard's changeBlockedReason.
  QString changeRefusal() const;
  // Material ▸ (mitcad#1046): its entries when it opens, and a pick.
  void fillMaterialMenu(QMenu* submenu, QAction* more, const QStringList& bodies, const QString& component,
                        const ComponentsMaterial& several);
  // The linked components left out of a pick of several (mitcad#4398):
  // a line saying that their materials are set in their linked designs,
  // with Edit in Place and Open Linked Design for one; the entries' texts
  // added to `entries`.
  void addLinkedLeftOut(QMenu* submenu, const QStringList& linked, QStringList& entries);
  // Edit in Place and Open Linked Design (or why it cannot be opened) for
  // a material change (mitcad#3365) of `component`: a linked one, or one
  // inside a design linked with its components, whose own design the two
  // actions find (mitcad#7209).
  void addSourceActions(QMenu* submenu, const QString& component, QStringList& entries);
  // A Material ▸ entry's pick (mitcad#4398): at once, or, in a menu that
  // queueMaterialPicks marked (one deleted as it hides, as the selection
  // card's), from the main loop after the menu has closed, so that a
  // question's event loop never runs inside the menu's own slot.
  void queueMaterialPicks(QMenu* menu);
  void runMaterialPick(const QMenu* menu, const std::function<void()>& pick);
  // What a Material pick on the component (a uid; else the bodies) changes
  // (mitcad#3365, the `material_targets` query); an invalid answer when it
  // cannot be read. Under the Assembly policy, the entries of a linked
  // design's Material ▸: what its source gives, the overrides set here,
  // Edit in Place and Open Linked Design.
  MaterialTargets materialTargetsOf(const QStringList& bodies, const QString& component);
  void fillSourceMaterialMenu(QMenu* submenu, const MaterialTargets& targets);
  // `appearance`: one of the material's appearances (Material ▸ PLA ▸
  // Black, mitcad#1055); empty: as the Materials window's Assign.
  void assignMaterialFromMenu(const LibraryItem& item, const QStringList& bodies, const QString& component,
                              const QString& appearance = QString(),
                              const ComponentsMaterial& several = ComponentsMaterial());
  // Appearance ▸ (mitcad#4924): its entries when it opens, and a pick.
  void fillAppearanceMenu(QMenu* submenu, QAction* more, const Selection& targets);
  void assignAppearanceFromMenu(const Selection& targets, const QString& id);
  // Its Clear Face Appearances (mitcad#5475).
  void clearFaceAppearancesFromMenu(const FaceAppearanceClearing& clearing);
  const DocumentSnapshot::Occurrence* occurrence(const QString& path) const;
  // Whether a component has joints or constraint sets of its own, which a
  // flexible occurrence of it moves in its parent (mitcad#1793).
  bool hasOwnJoints(const QString& component) const;
  int undoDepth() const;
  // The undo steps made since the depth was `start` (mitcad#6469).
  UndoSteps undoSteps(int start);

  DocumentHost& m_host;
  QWidget* m_window;
  BrowserPanel* m_browser = nullptr;
  TimelineWidget* m_timeline = nullptr;
  QToolButton* m_failures = nullptr;
  QToolButton* m_warnings = nullptr;
  bool m_compactBadges = false;
  // The windows below that are shown read the design again; without
  // `parameters` not the Parameters window.
  void refreshOpenWindows(bool parameters = true);
  bool m_windowsHidden = false; // with the design's tab (mitcad#6691)
  bool m_refreshMissed = false; // a refresh came while they were
  QPointer<ParametersDialog> m_parameters;
  // The Parameters window's design row (mitcad#5185, mitcad#6769).
  QString m_designName;
  int m_designTag = -1;
  QColor m_designTagOverride;
  QPointer<ConfigurationsDialog> m_configurations; // mitcad#807
  ConfigurationBar* m_configurationBar = nullptr;   // mitcad#807
  FavoriteParametersCard* m_favoriteParameters = nullptr; // mitcad#2203
  QPointer<AppearanceDialog> m_appearances;
  QPointer<PropertySetsDialog> m_propertySets;
  QPointer<MaterialsDialog> m_materials;     // mitcad#655
  QPointer<ProfilesDialog> m_printers;      // mitcad#655, mitcad#1135
  QPointer<ProfilesDialog> m_processes;     // mitcad#1135
  QPointer<OwnSettingsDialog> m_ownSettings; // mitcad#655
  QPointer<PurgeVolumesDialog> m_purgeVolumes; // mitcad#705
  QPointer<FindDialog> m_find;
  // Dependencies… while it is open: refresh() tells it that the design
  // changed (mitcad#5799).
  QPointer<DependenciesDialog> m_dependencies;
  // Its chosen row's object (the answer's node; empty: none, or a row that
  // highlights only what its dependency uses, DocumentHost::showUsedGeometry,
  // mitcad#7005), highlighted
  // whenever the pointer highlights nothing else (mitcad#6964): a feature
  // in the Timeline and the view, an occurrence's bodies in the view.
  QJsonObject m_dependencyNode;
  // Of a setup's or an operation's node (mitcad#7223): its row's icon as
  // the Browser has it (another node's too), its editor opened (false for
  // another node), and the names of what the `dependents` query's `cam`
  // lists, but for what `commands` delete.
  QString dependencyIcon(const QJsonObject& node) const;
  bool editCamDependency(const QJsonObject& node);
  static QStringList camUserNames(const QJsonArray& users, const QJsonArray& commands);
  void showDependencyHighlight();
  void showDependencyBodies();
  // What Fit frames of a node: a feature's sketch, datum or faces, what a
  // joint or a rigid group joins, an occurrence or a component's first one,
  // an origin plane; empty for a node with nothing in the view.
  Selection dependencyItems(const QJsonObject& node) const;
  QToolButton* m_findButton = nullptr;
  QString m_loggedFindButton;
  // Replaced by refresh() inside every model command the controller runs
  // (m_host.runModelCommand, runVisibilityCommands): a pointer or reference
  // into it (feature(), component(), occurrence()) is not read after one;
  // copy what is needed first (mitcad#4110: a name read so ended 0.85.0
  // with std::bad_alloc).
  DocumentSnapshot m_snapshot;
  // setCamComments, and their marks on the rows there are (mitcad#7223).
  void showCamCommentMarks();
  QVector<std::pair<QJsonObject, QString>> m_camComments;
  bool m_shown = false;      // something was shown
  bool m_originShown = false; // as the browser shows it
  // Component activation action (mitcad#3417): the switch asked for and
  // not yet shown (expectActivation), and the occurrence of the active
  // component's row it went to.
  ActivationFollow m_activationFollow;
  QString m_clipboard;        // a copied occurrence's path
  // The copied occurrences' paths when only occurrences were copied (one:
  // m_clipboard's; several, mitcad#4355); m_clipboardName their names.
  QStringList m_clipboardOccurrences;
  QString m_clipboardName;
  QString m_sketchClipboard; // a copied sketch's uid (mitcad#2904)
  QString m_sketchClipboardName;
  // The id of the copied bodies (another window's) that were on the system
  // clipboard when the sketch was copied; empty: none.
  QString m_sketchClipboardOver;
  // The id of this window's last Copy put on the system clipboard
  // (mitcad#4094): its own copy there is told from another window's.
  QString m_ownCopy;
  int m_markerDepth = -1; // undo depth when a marker drag began
  int m_markerStart = 0;
  // While a pick of features runs: the features whose browser rows show it.
  bool m_picking = false;
  bool m_fromTree = false; // the pick came from the browser's rows (mitcad#318)
  QStringList m_pickedFeatures;
  // The selection shown in the browser, and the features whose rows show it.
  Selection m_shownItems;
  QStringList m_shownFeatures;
  // The owners' marks (mitcad#1704): the selection shown came from the
  // browser's rows or the timeline (no marks), as decided when it was
  // first shown; and the marks for a selection.
  bool m_shownFromRows = false;
  void showOwners(const Selection& items, bool scroll);
  // The features that insert, move or join picked bodies and occurrences
  // (mitcad#3536: the model's `placement_features` query, each pick
  // {occurrence, body}), in timeline order; the last answer kept for the
  // same picks of the same snapshot.
  QStringList placementFeatures(const QJsonArray& picks);
  QJsonArray m_placementPicks;
  QByteArray m_placementKey;
  QStringList m_placementFeatures;
  // What was selected when the timeline's search began (mitcad#179).
  Selection m_searchItems;
  QStringList m_searchFeatures;
  QString m_loggedFailures;
  QString m_loggedWarnings;
  QString m_loggedBadge; // the warnings badge (mitcad#170)
  QString m_loggedAcknowledged; // the acknowledged warnings (mitcad#1935)
  QString m_loggedDof;
  QString m_loggedJoints;

  // Bindings at a glance (mitcad#862): the fx card of a browser row or a
  // timeline feature, and what its Edit… and the Configurations window's
  // Bindings tab do (BindingsCard.hpp, ConfigurationBindingsPage.hpp).
  void browserBindings(const BrowserNode& node, const QRect& anchor, bool pinned);
  void timelineBindings(const QString& uid, const QRect& anchor, bool pinned);
  void showBindingsCard(const BindingItem& item, const QRect& anchor, bool pinned);
  // The editor of a property: the Appearance window for a body or a face,
  // Materials for a body, Show When… or Suppress When….
  void editBinding(const BindingEntry& entry);
  // Selects the item and shows its row (Find in Browser; a feature in the
  // timeline too).
  void selectBinding(const BindingEntry& entry);
  void showAllBindings();
  QPointer<BindingsCard> m_bindingsCard;

  // A Build mount's timeline cell (mitcad#4578): the list of what it
  // contains above the cell while the pointer rests on it (MountCard), its
  // rows marking their items in the view. A click on a row edits the item:
  // the component's row edits the mount; any other row asks first (a
  // warning, every time), then dissolves the mount (build_mount_dissolve)
  // and opens the item's own panel; OK merges the two into one undo step,
  // Cancel takes the dissolve back.
  void showMountList(const QString& joint, const QRect& anchor);
  // Opens a placed piping component's cell in the Piping panel; false where
  // Piping does not edit it (it is in a component that is not active).
  bool editPipingCell(const QJsonObject& cell);
  void mountHoverLeft();
  void hoverMountRow(const MountCard::Row* row);
  void editMountItem(const MountCard::Row& row);
  QPointer<MountCard> m_mountCard;
  // The mounts of one operation (mitcad#7328): the components a cell or a
  // row stands for marked in the view, an item's row of the History list
  // marked and clicked as the list's, and the menu of a whole operation
  // (`key`: its first mount's component).
  void hoverMounts(const QStringList& components);
  void hoverMountItem(const QString& component, int item);
  void clickMountItem(const QString& component, int item);
  void openMountSetMenu(const QString& key, const QPoint& at);
  // What a Count set loses without the mount; empty when nothing.
  QString brokenSpacingText(const QString& component) const;
  // A warning before a mount is taken apart: true for Continue.
  bool askAboutMounts(const QString& title, const QString& question, const QString& details);
  // The mount of a component removed, or with `whole` its operation's.
  bool removeMounts(const QString& component, bool whole);

  // A light bulb of the timeline's History list (mitcad#2427): a sketch's
  // or a construction feature's own (as its Browser row's), or the bodies
  // the feature made or last changed (DocumentSnapshot::bodiesByFeature):
  // hidden while any is shown, else shown, in one undo step ("Hide
  // Extrude1"), those that follow Show When left as they are; logged
  // "Visibility History/<name>: shown|hidden".
  void timelineEye(const QString& uid);

  // Find in Browser and Find in Timeline on the names of Edit Parameters'
  // model paths (mitcad#3255): a sketch's or a feature's rows in the
  // path's placement (BrowserPanel::revealFeatureAt), a body's or a
  // component occurrence's own row; in the timeline the sketch, the
  // feature or a body's creating feature (a filter or a closed group
  // that hides it opened, as Find in Timeline does), and a component by
  // its timeline filter (Show in Timeline Only).
  void setParameterNavigation();

  // Invert Visibility (mitcad#3857): the light bulbs it changed, each with
  // the state it had before, and the isolation before it; empty while no
  // inversion is remembered.
  QVector<VisibilityTarget> m_invertedBefore;
  Selection m_invertedIsolation;
  // The bodies of the active component and the occurrences placed directly
  // in it (every placement of it), each once.
  QVector<VisibilityTarget> inversionTargets() const;
  // Whether one of the remembered light bulbs is still as the inversion
  // set it (not undone or set back by hand).
  bool inversionStillApplied() const;

public:
  // Invert Visibility (`view.invert_visibility`; mitcad#3857, GitHub
  // mitcad/Mitcad#1292), a command Keyboard Shortcuts binds. The first use
  // swaps the light bulbs of the active component's bodies and of the
  // occurrences placed directly in it: the shown ones are hidden, the
  // hidden ones shown (one placed in several occurrences once), those that
  // follow Show When left to it; an isolation ends with it, so that what
  // it shows is seen. One undo step "Invert Visibility" (runVisibility-
  // Commands, also during a command outside its undo range), logged
  // "Visibility inverted: shown Body2; hidden Body1, Component1:1". The
  // second use, while one of those light bulbs is still as the inversion
  // set it, puts every one of them back as it was and the isolation too,
  // one undo step "Restore Visibility", logged "Visibility restored: ...";
  // once the inversion was undone or set back by hand, the next use inverts
  // again. Nothing: no body or occurrence to swap (or all follow Show
  // When).
  enum class Inversion { Nothing, Inverted, Restored, Refused };
  Inversion invertVisibility();
  // Whether a second use restores (the command's checked state).
  bool visibilityInverted() const { return !m_invertedBefore.isEmpty() && inversionStillApplied(); }
  // Another design replaced this one in the window: nothing to restore.
  void forgetVisibilityInversion() {
    m_invertedBefore.clear();
    m_invertedIsolation.clear();
  }
  // Copy of CAM operations (idea C2): their ids, pasted into a setup of
  // this design as copies (cam_operation_duplicate with setup and index).
  void pasteCamOperations(int setup, int index);
  void camClipboardKeyed(const BrowserNode& node, bool paste);
  QList<int> camChosenOperations(const BrowserNode& node) const;
  QList<int> m_camCopied;

private:
  // The eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700;
  // BrowserEyeSwipe.cpp, the signals BrowserPanel::eyeSwipeStarted ...): a
  // press on a row's eye toggles it as a click (eyePressed, the undo depth
  // before it remembered); moved past the drag distance, every further row
  // of its type under the same parent row (mitcad#6255) whose eye the
  // pointer passes is set to the first row's new state, each through its own
  // eye's commands. Left as they are: rows already so, rows
  // dimmed by Isolate, rows hidden by an occurrence above, rows that follow
  // Show When (eye_swipe::pass). Outside a command's panel each row changes
  // at once (the view shows it) and the release makes them one undo step
  // named as Hide/Show's (Hide Bodies, Show Components, Hide Selection),
  // logged "Eye swipe Root/Bodies/Pin 1: hidden 3 (Pin 2, Pin 3, Pin 4)";
  // Esc takes every row back, logged "Eye swipe ...: taken back 4". During
  // a command's panel the rows' eyes show the change and their light bulbs
  // change at the release, outside the command's undo range.
  void eyePressed(const BrowserNode& node);
  void eyeSwipeStarted(const BrowserNode& first, const QString& key);
  void eyeSwipePassed(const QString& key);
  void eyeSwipeEnded(bool cancelled);
  // A row as the swipe reads it.
  eye_swipe::Row swipeRow(const BrowserNode& node) const;
  // The commands that set a passed row to `show` (BrowserController.cpp):
  // its eye's (eyeCommands), a selection set's rows' (setEyeCommands), a
  // joint origin's Show Origins; a hidden row left out by Isolate joins the
  // isolation: its items added to `joining` when given (the swipe during a
  // command's panel, one isolation command at its end), else a command of
  // its own. False when the row has none.
  bool swipeRowCommands(const BrowserNode& node, bool show, QJsonArray& commands, QString& label,
                        Selection* joining);
  // The command that isolates `items` (set_isolation).
  static QJsonObject swipeIsolationCommand(const Selection& items);
  struct EyeSwipe {
    bool active = false;
    bool show = false;
    int mark = -1; // the undo depth before the first row's press; -1: at the release
    BrowserNode first;
    QString firstKey;
    QVector<eye_swipe::Kind> kinds; // of the first row and the rows set
    QStringList set;                // the names of the rows set after the first
    QStringList left;               // those left for Isolate, a parent, Show When
    QJsonArray deferred;            // the commands run at the release
    Selection joining;              // the items joining the isolation then
  };
  EyeSwipe m_swipe;
  // The undo depth before the last eye press, and its row's path.
  int m_eyeMark = -1;
  QString m_eyeMarkPath;
  // The eye's signals (the press, the swipe's start, its rows and its end)
  // connected as follow() connects, their calls run in the order they came
  // also when the model is busy at the press (mitcad#5186, m_eyeCalls): the
  // press's step is made before the swipe starts and joins its one step.
  template <typename Sender, typename... Args>
  void followInOrder(Sender* sender, void (Sender::*signal)(Args...), void (BrowserController::*slot)(Args...));
  // The host's modelBusy and whenIdle (the constructor).
  eye_swipe::InOrder m_eyeCalls;
};

} // namespace mitcad
