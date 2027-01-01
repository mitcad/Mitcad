// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QColor>
#include <QHash>
#include <QIcon>
#include <QJsonObject>
#include <QPair>
#include <QPoint>
#include <QRect>
#include <QRegion>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "../framework/Selection.hpp"
#include "BrowserOrder.hpp"
#include "BrowserPreferences.hpp"
#include "DocumentSnapshot.hpp"
#include "SketchCurveRows.hpp"

class QRegularExpression;
class QScrollBar;
class QTimer;
class QTreeWidgetItem;

namespace mitcad {

class BrowserTree;

// Where rows dragged in the Browser go on a row (mitcad#2103): onto it
// (into a folder, out of one onto its parent's row), or before or after it
// among its siblings; component rows into a component's row or the root's
// as their new parent (mitcad#3194), where the model decides.
enum class BrowserDrop { Onto, Before, After, Into };

// A row of the browser.
struct BrowserNode {
  enum class Type {
    None,
    Settings,   // Design Settings
    Units,      // the document's length unit
    ExportOnSave, // the files a save writes (mitcad#7241)
    NamedViews, // Named Views
    NamedView,  // uid: home, top, front, right; the document's: named:<name>
    Origin,     // an Origin folder: the root's, a component's under its occurrence (mitcad#3322)
    OriginDatum, // uid: xy, xz, yz, x, y, z, origin
    Component,  // the root (occurrence empty) or an occurrence; uid: the component
    Bodies,     // folders of a component (in an occurrence)
    Sketches,
    Construction,
    Body,   // uid: the body
    Sketch, // uid: the sketch feature
    Datum,  // uid: the construction feature
    Analyses, // the Analysis folder (mitcad#41)
    Analysis, // uid: its name
    Joints,   // a component's joints (mitcad#55); joint origins are Datum rows in it
    Joint,    // uid: a joint, as-built joint or rigid group
    // A feature under a sketch it uses (mitcad#177): uid: the feature,
    // sketch: that sketch; one row under each sketch it uses.
    Feature,
    // Sheet metal (mitcad#210), under a sheet-metal body's row: its rules
    // (uid: the rules feature) and its Flat Pattern (uid: the body; the
    // light bulb shows it flat in place of the folded body).
    SheetRules,
    FlatPattern,
    // Motion studies and contact sets (mitcad#454): the root's folders and
    // their rows (uid: the name).
    MotionStudies,
    MotionStudy,
    ContactSets,
    ContactSet,
    // A component's motion links (mitcad#466); a link's row is a Joint row.
    MotionLinks,
    // Annotations (mitcad#702; the measurement objects of mitcad#649): the
    // root's Annotations folder, which opens their window.
    Measurements,
    // Drawings kept in the design (mitcad#707): a component's Drawings
    // folder (the root's too) and its rows (uid: the drawing, D1).
    Drawings,
    Drawing,
    // Image references (mitcad#782): the root's Images folder and its rows
    // (uid: the name).
    ImageReferences,
    ImageReference,
    // The Center of Mass marker (mitcad#1094): a row of the root's under
    // Origin while the design has the marker; its light bulb shows it.
    CenterOfMass,
    // A component's Features folder (mitcad#1699), while Show used sketches
    // under their features is on: its features in timeline order (Feature
    // rows, sketch empty), each with the sketches it uses under it (Sketch
    // rows whose `feature` is that feature).
    Features,
    // CAM (mitcad#1013): the root's CAM folder, its setups (uid: the
    // setup's id) and their operations in order (uid: the operation's id,
    // camSetup: its setup's id). A setup's eye shows and hides its
    // toolpaths in the view.
    CamFolder,
    CamSetup,
    CamOperation,
    // A folder of a component's Bodies folder (mitcad#1802: an imported
    // design's folders): uid and name its name; its bodies under it.
    BodyFolder,
    // A folder of a component's Sketches folder and one of its Construction
    // folder (mitcad#7754): uid and name its name; the sketches or the
    // construction geometry in it under it.
    SketchFolder,
    ConstructionFolder,
    // A curve of a sketch, under the sketch's row while a command's active
    // input takes sketch curves (mitcad#1978, setSketchCurves): uid its
    // sketch, `curve` its id, featureType its geometry (line, arc, ...);
    // `feature` as its sketch row's.
    SketchCurve,
    // Sketch blocks (mitcad#2110): the root's Sketch Blocks folder and a
    // row per block (uid and name its name; featureType its instance count).
    SketchBlocks,
    SketchBlock,
    // A folder of a component's occurrences (mitcad#2103), listed before
    // the occurrences in no folder: uid and name its name, `occurrence` and
    // `component` those of the row it is under; its occurrences under it.
    ComponentFolder,
    // Selection sets (mitcad#2192): the root's Selection Sets folder and a
    // row per set (uid and name its name), each with its members' rows
    // under it. A member's row is a row of its item's own type (Body,
    // Component, Sketch, Datum, Joint or Feature) whose `selectionSet`
    // names the set: it links to the item and leaves it in place.
    SelectionSets,
    SelectionSet,
    // Point clouds (mitcad#2240): the root's Point Clouds folder and its
    // rows (uid: the name), each with its light bulb.
    PointClouds,
    PointCloud,
    // Decals (mitcad#2244): the root's Decals folder and its rows (uid: the
    // name), each with its light bulb.
    Decals,
    Decal,
    // Exploded views (mitcad#2113): a component's Exploded Views folder
    // (the root's too) and its rows (uid and name: the view's name). A
    // double-click shows the design exploded by it, or assembled again.
    ExplodeViews,
    ExplodeView,
    // A lathe setup's block of manual G-code (mitcad#2506), among the
    // setup's operations where the program writes it: uid "<setup>:<n>"
    // (its place from 0 in the setup's `lathe.manual_code`), camSetup its
    // setup's id, name its name. It opens the setup's panel.
    CamManualCode,
    // A lathe setup's points profile (mitcad#2767), after the setup's
    // operations: uid "<setup>:<id>", camSetup its setup's id, name its
    // name; its eye its `visible` (drawn faint in the view). Edit and a
    // double-click open Points Profile on it.
    CamPointsProfile,
    // A mill setup's toolpath pattern (PT1-PT2): a folder among the
    // setup's operations, where its first operation stands, holding its
    // operations (they stand together in the setup's list). uid
    // "<setup>:<n>" (its place from 0 in the setup's `patterns`), camSetup
    // its setup's id, name its name. Edit and a double-click open Pattern
    // on it.
    CamPattern,
    // An operation's tool (2026-12-12): a row under the operation's, "T3
    // 6 mm flat end mill"; uid its operation's id, camSetup its setup's.
    // A double-click opens the operation, as its own row does.
    CamOperationTool,
    // Construction sets (mitcad#2514): a component's sets, before its
    // Bodies folder (uid and name the set's name; `active` the set new
    // items join), each with the rows of its items under it: the item's
    // own Body, Sketch or Datum rows, whose `constructionSet` names the
    // set, moved there from their usual folders.
    ConstructionSet,
    // Simulation studies (mitcad#1335): the root's Simulation Studies
    // folder, a row per study (uid and name its name) and under it a row
    // per support and load (uid and name the item's name, `feature` the
    // study's, featureType `support` or `load`).
    SimulationStudies,
    SimulationStudy,
    SimulationItem,
    // A component's variants (mitcad#2691, BrowserVariants.hpp): the
    // occurrences of a component inserted with options whose source keeps
    // values per occurrence, and those of its variants (the same source and
    // values but for those), under one row among their siblings: uid the
    // family's first component, name the family's name, `occurrence`,
    // `component` and `folder` those of the rows under it. Each of its
    // occurrences' rows shows its own values after its name.
    ComponentVariants,
    // Saved Positions of the assembly (mitcad#3705, follow-up of
    // mitcad#3395): the root's Positions folder and a row per Position (uid
    // its id, name its name). A double-click shows the design there.
    Positions,
    Position,
    // The design's purchased items (mitcad#5005): the Purchased Items
    // folder, the root's last row while the design has any, and a row per
    // item in the secondary text color (uid its designation, name its
    // designation with its quantity when more than 1). A double-click
    // opens Edit Purchased Item…, Delete removes it.
    PurchasedItems,
    PurchasedItem,
    // Display States (mitcad#5530): the root's Display States folder after
    // Named Views while the design has a state, and a row per state (uid
    // and name its name). A double-click applies it in one undo step.
    DisplayStates,
    DisplayState,
    // One annotation (mitcad#8137): a row under the Annotations folder (uid
    // and name its name), its eye its own.
    Annotation,
    // The Notebook (mitcad#8137, BrowserNotebook.hpp): a component's folder
    // (the root's always; its eye its pins'), the root's Open To-dos and
    // Design Instructions first in it, then its page folders (uid: the path,
    // "Tests/Loads") and pages (uid: the page, N1), and its Named Places
    // (uid: the place, P1), each with its eye.
    Notebook,
    OpenTodos,
    InstructionsPage,
    PageFolder,
    Page,
    NamedPlaces,
    NamedPlace,
  };

  Type type = Type::None;
  QString uid;
  QString occurrence; // the occurrence path ("O1/O4"); empty in the root
  QString component;  // the component the row belongs to
  QString featureType; // sketches, datums and features: construction_plane, ...
  QString sketch;     // a feature row: the sketch it is under
  // A sketch row under a feature's row (mitcad#1699): that feature; empty
  // in the Sketches folder. A sketch several features use has a row under
  // each, told apart by this.
  QString feature;
  QString curve;      // a SketchCurve row: the curve's id in its sketch (c3)
  QString name;       // as shown, but a mount frame's origin (shownName())
  // The name a rename starts with when it is not `name` (mitcad#2692): an
  // occurrence row's component name as stored (`Bracket` on `Bracket:2`,
  // `Mount:2` on `Mount:2:1`), a mount frame's joint origin's
  // (`mount:end_a` on `End A`, mitcad#7050); empty for every other row.
  // renameText().
  QString editName;
  QString path;       // the names from the root, "Root/Bodies/Body1"
  bool visible = true; // its light bulb
  bool hasEye = false;
  // A body or an occurrence drawn see-through (mitcad#1093): its own state,
  // the half-open eye while it is shown.
  bool transparent = false;
  // A body: a mesh body (mitcad#399); its item's geometry is "mesh".
  bool mesh = false;
  // A body that is a board a Bend Board bent: its shape now, "flat" or
  // "bent", shown as a badge after its name; empty for every other body. A
  // click on the badge switches the board to its other shape.
  QString boardShape;
  // A body, a component or a Bodies folder that Isolate leaves out
  // (mitcad#1700): its eye is off whatever `visible` says (dimmed when only
  // the isolation hides it), and a click adds it to the isolation.
  bool isolatedOut = false;
  // A component's row whose occurrence is itself isolated (mitcad#3243),
  // or a body's row whose body is itself isolated in its occurrence
  // (mitcad#3604): the isolated marker left of its eye, whatever its eye
  // shows. Not a row that Isolate shows only through a parent, a child or
  // a body, nor the same body in another occurrence.
  bool isolatedTarget = false;
  // A body's or a sketch's row whose Selectable is off in its occurrence
  // (mitcad#3244, DocumentSnapshot::unselectable): the view does not pick
  // its geometry; the unselectable marker left of its eye, whatever its
  // eye shows. A placed component's row (mitcad#3292, mitcad#5140) while
  // its occurrence or anything inside it (a body, a sketch, an occurrence)
  // is left out: its Selectable is unchecked and turning it on clears them.
  bool unselectable = false;
  // A placed component's row (mitcad#3494): its Assembly Pose marker left
  // of its eye, in the isolated marker's place when neither that nor the
  // unselectable marker is there: "on" while an unjoined occurrence's
  // Assembly Pose is on (it can be posed in the view), "as_built" while a
  // joined one's is off (it shows where it is built); empty for the
  // defaults. A click on it turns the Assembly Pose off or on.
  QString assemblyPose;
  // A row under a hidden occurrence (mitcad#1995): the nearest one's name
  // (`Fairlead:1`) and the paths of every hidden occurrence above it, the
  // outermost first; empty when none. Its light bulb on, its eye is the
  // dimmed closed one, and a click shows those occurrences.
  QString hiddenWith;
  QStringList hiddenParents;
  // A CAM operation's row: its setup's id; its state (up_to_date,
  // out_of_date, not_generated, suppressed).
  QString camSetup;
  QString camState;
  // A component's or a body's row (mitcad#2103): the folder it is listed
  // in (of its parent's occurrences, of its component's Bodies folder);
  // empty when in none. A sketch's or construction feature's (mitcad#7754):
  // of its component's Sketches or Construction folder.
  QString folder;
  // A member's row of a selection set (mitcad#2192): the set's name; empty
  // for every other row. It stands for its item as the item's own row does
  // (clicks, menu), but Find in Browser, owner marks, drags and folders
  // never take it for that row.
  QString selectionSet;
  // A body's, sketch's or construction feature's row in a construction set
  // (mitcad#2514): the set's name; empty when the item is in none. The row
  // is the item's own row, listed under its set; a set's row: whether it is
  // the active set.
  QString constructionSet;
  bool active = false;
  // A simulation study's row that this run cannot open (mitcad#7998,
  // DocumentSnapshot::unavailableStudies): no eye, and only Delete in its
  // menu.
  bool unavailable = false;

  bool isValid() const { return type != Type::None; }
  bool isSetMember() const { return !selectionSet.isEmpty(); }
  // The row's text: `name`, but a mount frame's joint origin by the frame's
  // name in words (mitcad#7050). `path` and the logs keep `name`.
  QString shownName() const;
  // The text a rename of the row starts with and is compared with: the
  // stored name (editName), else the label.
  QString renameText() const { return editName.isEmpty() ? name : editName; }
  bool isFolder() const {
    return type == Type::Bodies || type == Type::Sketches || type == Type::Construction ||
           type == Type::Origin || type == Type::Analyses || type == Type::Joints ||
           type == Type::MotionLinks || type == Type::Measurements || type == Type::Drawings ||
           type == Type::ImageReferences || type == Type::Features || type == Type::CamFolder ||
           type == Type::BodyFolder || type == Type::SketchBlocks || type == Type::ComponentFolder ||
           type == Type::SketchFolder || type == Type::ConstructionFolder ||
           type == Type::SelectionSets || type == Type::PointClouds || type == Type::Decals ||
           type == Type::ConstructionSet || type == Type::PurchasedItems || type == Type::DisplayStates ||
           type == Type::Notebook || type == Type::PageFolder || type == Type::NamedPlaces;
  }
  // The selection item the row stands for; invalid for folders and settings.
  SelectionItem item() const;
};

// The browser, docked on the left: the document settings, named
// views, the origin and the component tree with each occurrence's bodies,
// sketches (each with the features that use it under it, mitcad#177),
// construction geometry and joints, and the analyses kept in the document.
// A row reads: its component's colour bar (mitcad#1876, as the timeline's
// band), expand arrow, light bulb (an eye; shows and hides), icon,
// name and, for a component, the radio button that activates it (the light
// bulb and the radio button may be in a column at the right edge instead,
// setControlPlaces, mitcad#2223). Selecting
// rows selects in the view and the timeline, and the other way round; a
// slow second click on a selected row renames it in place, as F2 does.
// Ctrl+F (Cmd+F) opens the timeline's search (mitcad#179). What the rows
// do is the BrowserController's.
class BrowserPanel : public QWidget {
  Q_OBJECT

public:
  explicit BrowserPanel(QWidget* parent = nullptr);

  // Toolkit-independent row identities and hierarchy for other
  // presentations of the same browser actions.
  struct PresentationRow {
    QString key;
    QString parent;
    BrowserNode node;
    QString tooltip;
    QIcon icon;
    bool expanded = false;
    bool hasActivation = false;
    bool active = false;
    int bindings = 0; // Same fx count as the shared row's delegate.
    // The name's colour here (mitcad#1079): "failed" (red), "warning",
    // "dimmed" (grey: suppressed, rolled back or hidden) or none.
    QString tone;
    // A light bulb that follows a Show When condition, or a folder's that
    // holds such rows (mitcad#863): its tooltip in place of Hide / Show;
    // `eyeBound`: the row's own condition, the bulb's fx mark.
    QString eyeTip;
    bool eyeBound = false;
    // The Make tab's marker after the name (mitcad#1049): its tooltip,
    // empty without one.
    QString makeTip;
    // A shown transparent body or component (mitcad#1093): the half-open
    // eye. Hidden, its bulb is the closed eye as any other.
    bool transparent = false;
    // What its eye shows (mitcad#1700): its light bulb, off while Isolate
    // leaves the row out (`node.isolatedOut`).
    bool eyeOn = false;
    // A row at one end of a geometry link between components (mitcad#3288):
    // its marker's tooltip, the counterparts one per line; empty without one.
    QString linkTip;
  };
  QVector<PresentationRow> presentationRows() const;
  void setPresentationExpanded(const QString& key, bool expanded);
  // The row under the pointer in another presentation (mitcad#1072: the
  // AppKit outline), an invalid node when it is over none: the same
  // jointHovered and bodiesHovered as the pointer over these rows.
  void hoverNode(const mitcad::BrowserNode& node);

  // Where body or component rows dragged onto `target` go (mitcad#2103),
  // the pointer at `where` of the row's height (0 its top, 1 its bottom):
  // onto a folder of their parent's (a component's occurrences, a Bodies
  // folder's) into it; onto their parent's row or their Bodies folder out of
  // their folders. Component rows onto a sibling's row go before it in its
  // upper edge (`where` below kDropEdge), after it in its lower edge, in its
  // group (mitcad#2104), and into it as their new parent (Into) in its
  // middle (mitcad#3194); onto another component's row or the root's, but
  // their parent's while they are in a folder, anywhere, into it. Into is
  // the model's to decide (setParentCheck): true then means only that the
  // Browser has nothing against it. False when they cannot go there
  // (another component's folder, rows of different kinds or parents, every
  // row already there, onto one of themselves). A lathe setup's block of
  // manual G-code (mitcad#2532), alone, within its own setup: on the
  // setup's row after it (the program's start), on an operation's or another
  // block's row before it, or after it below the row's middle. Body,
  // sketch and construction rows of one occurrence (mitcad#3413) onto a
  // component's row or the root's: Into, their features moved there by
  // Move to Component, the model's to decide (setMoveCheck); sketch or
  // construction rows of one component (mitcad#7754) also onto a folder of
  // their own Sketches or Construction folder, or onto that folder out of
  // their folders (dropsIntoFeatureFolder). Folders' rows of one list
  // (mitcad#8211) onto another folder's row of that list: before it, or
  // after it below the row's middle.
  static bool dropFor(const QVector<BrowserNode>& sources, const BrowserNode& target, double where,
                      BrowserDrop* place);
  static bool dropsIntoFeatureFolder(const QVector<BrowserNode>& sources, const BrowserNode& target);
  // The list a folder's row is in, by the model's name (mitcad#8211,
  // `reorder_folder`): "components", "bodies", "sketches" or "construction";
  // empty for any other row.
  static QString folderList(const BrowserNode& node);
  // Whether two folders' rows are in the same list: of one kind, in the same
  // component's rows.
  static bool sameFolderList(const BrowserNode& a, const BrowserNode& b);
  // The names of the folders in the list of a folder's row, itself with
  // them, in the order of their rows.
  QStringList foldersBeside(const BrowserNode& folder) const;
  // The share of a sibling's row at its top and at its bottom where dragged
  // component rows go before or after it (mitcad#3194): the middle between
  // is a parent change.
  static constexpr double kDropEdge = 0.3;
  // What the model says of each parent the dragged component rows could go
  // into (mitcad#3194: the occurrences' paths, in the tree's order); asked
  // once per drag, the first time the rows are over a component's row they
  // would go into. Without it every parent change is refused.
  void setParentCheck(std::function<browser_order::ParentVerdicts(const QStringList&)> check) {
    m_parentCheck = std::move(check);
  }
  // What the model says of each component, by its occurrence path, that
  // the dragged body, sketch or construction rows (mitcad#3413) could move
  // into: Move to Component's destinations for them; asked once per drag.
  // Without it every such drop is refused.
  void setMoveCheck(std::function<browser_order::ParentVerdicts(const QVector<BrowserNode>&)> check) {
    m_moveCheck = std::move(check);
  }
  // Whether a row may be dragged onto a component's row to move its
  // features there (mitcad#3413): a body's, a sketch's (not a 3D sketch's
  // curve) or a construction feature's, not a joint origin or a selection
  // set's link.
  static bool movesToComponent(const BrowserNode& node);

  // Rebuilds the rows, keeping what was expanded, selected and scrolled to.
  // The same items as before (mitcad#7018): the rows stay, open or folded
  // and selected as they are, and take what is new about them.
  void rebuild(const DocumentSnapshot& snapshot, bool originShown);
  // How many rows took something new in the last rebuild; -1 when it made
  // every row again.
  int rowsTaken() const { return m_rowsTaken; }
  // The explode view the 3D view shows (mitcad#2113; empty: none): its row
  // in bold. Takes effect at the next rebuild.
  void setShownExplodeView(const QString& name) { m_shownExplodeView = name; }
  // Show used sketches under their features (mitcad#1699, Preferences >
  // General; off by default): on, each component gets a Features folder
  // after its Bodies with its features in timeline order (those without
  // rows of their own: not sketches, construction geometry, joints or
  // motion links), each feature with the sketches of its component it uses
  // under it; a sketch several features use is under each of them, with
  // the shared mark on its icon (a small link badge in the theme's accent)
  // and "Used by <n> features" in its tooltip, logged with the rows
  // ("Browser shared Root/Features/Extrude1/Sketch1: used by 2 features").
  // The Sketches folder keeps the sketches no feature uses. Off, the rows
  // are as before: the features under the sketches they use (mitcad#177).
  // Takes effect at the next rebuild; logged "Browser used sketches under
  // their features: on" when it changes.
  void setConsumeSketches(bool on);
  // While the active command input takes another component's origin
  // (mitcad#6000, InputDef::takesOtherOrigins: the joint family's origins),
  // the root's Origin folder rows are selectable and not greyed also while
  // another component's origin is drawn elsewhere (rootOriginAside), so
  // that the assembly's own origin can be a side. Applied in place; logged
  // "Browser root origin rows: selectable for the input" and "...: set
  // aside" when it changes while the root's origin is set aside.
  void setOtherOriginsTaken(bool on);
  // The curves listed under the sketches' rows (mitcad#1978), by sketch
  // uid: while a command's active input takes sketch curves, each sketch's
  // rows (in its folder, under its features, in every occurrence) get a
  // row per curve, named in words (SketchCurveRows.hpp); a click picks the
  // curve for the input as a click in the view does, and the pointer over
  // it paints it in the view (curveHovered). Folded under the sketch's row
  // until opened. An empty map takes the rows away (the command ended or
  // its input takes no sketch curves). Changed in place, kept over
  // rebuilds; logged when it changes: "Browser sketch curves: 2 sketches,
  // 5 curves", "Browser sketch curves: none".
  void setSketchCurves(const QHash<QString, QVector<BrowserSketchCurve>>& curves);
  const QHash<QString, QVector<BrowserSketchCurve>>& sketchCurves() const { return m_sketchCurves; }
  bool consumeSketches() const { return m_consumeSketches; }
  // The active sketches of `component` that its features use (those the
  // Features folder lists), by uid, with how many of them use each: what
  // setConsumeSketches moves out of the Sketches folder.
  static QHash<QString, int> sketchUsers(const DocumentSnapshot& snapshot, const QString& component);
  // Selects the rows of these items (from the view) and the feature rows
  // of these features (picked in the timeline or here); others are
  // deselected. Emits nothing. With scroll, it scrolls to the newest
  // selected row when none of them is in sight (mitcad#318), or to the row
  // the user folded over it, which stays folded (mitcad#8049); a selection
  // picked in the tree itself does not scroll it. With keepPicked, the rows
  // selected in the tree stay selected too, also a folder or the origin
  // that stands for no item: the user's own pick of rows.
  void showSelection(const Selection& items, const QStringList& features = {}, bool scroll = true,
                     bool keepPicked = false);
  // The owners of what is selected in the view (mitcad#1704): the rows of
  // these bodies, sketches and occurrences (Body, Sketch and Component
  // items, by uid and occurrence path; a sketch's rows in every occurrence
  // when none is the item's) get a secondary mark, an outline of the accent
  // colour without the selection's fill, in either layout and background;
  // so do the folders on each marked body's or sketch's path up to its
  // component's row (mitcad#1792: Bodies, Sketches, Construction,
  // Features), open or folded. They are not selected: Delete and the row
  // menus act on the selected rows alone. With scroll, when the marks
  // changed and no selected or marked row (a folder aside) is in sight,
  // the tree scrolls to the row of the last body or sketch given (else of
  // the last occurrence), or to the row the user folded over it, which
  // stays folded (mitcad#8049). Kept over rebuilds;
  // an empty list takes them away. Logged when they change: "Browser owner
  // marks: Root/Bodies, Root/Bodies/Body1, Root/Sketches, Root/Sketches/Sketch2"
  // (sorted), "Browser owner marks: none"; a scroll as showSelection's,
  // "Browser scrolled to <path>".
  void setOwnerMarks(const Selection& owners, bool scroll = true);
  // The row whose Browser menu is open (mitcad#3262): painted as a
  // selected row is (the band, or the box with the Rows background, and
  // the name in semibold) in either layout, without being selected, so the
  // selection stays what the menu's entries act on (a selection set's Add
  // Selection and Replace with Selection). An invalid node, or a node
  // without a row, takes the highlight away. Logged when it changes:
  // "Browser menu row: Root/Selection Sets/Favourites", "Browser menu row:
  // none".
  void setMenuRow(const BrowserNode& node);
  // The drawn joint under the 3D view's pointer (mitcad#4351): its Joint
  // row placed by `occurrence` ("" the root's) painted as the row under the
  // pointer (HoverFill; the Rows background's box tint), an empty uid for
  // none. Never selects, scrolls or opens a folded parent: a row out of
  // sight stays as it is. Logged when it changes: "Browser row pointed
  // from the view: Root/Joints/Rigid1", "...: none".
  void pointFromView(const QString& uid, const QString& occurrence);
  // Whether the row at `path` is painted as selected now (for tests): it is
  // selected, or it is the menu's row (setMenuRow).
  bool rowShownSelected(const QString& path) const;
  QVector<BrowserNode> selectedNodes() const;
  // Those rows selected again after a refresh, which keeps only the rows of the
  // window's selection: the ones an item stands for (mitcad#8158).
  void selectAgain(const QVector<BrowserNode>& rows);
  QStringList selectedPresentationKeys() const;
  void setPresentationSelection(const QStringList& keys);
  // The rows of a feature: its sketch or datum, or the bodies it made; not
  // a selection set's links to them.
  QVector<BrowserNode> nodesOfFeature(const QString& feature) const;
  // A selection set's member rows (mitcad#2192), in the set's order; none
  // when the set has no row.
  QVector<BrowserNode> setMemberNodes(const QString& set) const;
  // The rows a selection set's eye acts on (mitcad#3263): for each member
  // that is a body, an occurrence, a sketch or construction geometry, the
  // item's own row when it has an eye (the first of several), each once,
  // in the set's order. A feature, a joint or a member whose item has no
  // row is left out; none: the set's row has no eye.
  QVector<BrowserNode> setEyeRows(const QString& set) const;
  // Whether a row's eye shows its item as shown: its light bulb on, not
  // left out by Isolate, not hidden with an occurrence above it.
  static bool eyeShown(const BrowserNode& node);
  // Why a study this run cannot open does not open, in words: its row's
  // tooltip and what a double-click says.
  static QString unavailableStudyText(const QString& study);
  // The simulation study whose results the view shows (mitcad#5924), empty
  // for none: its row's eye on, every other study's off; kept for the
  // rebuilds, the rows there are changed now. Logged when it changes:
  // "Browser study eyes: Static1 on" ("none on").
  void setSimulationResultsShown(const QString& study);
  // The simulation study whose solve, meshing or parameter range runs
  // (mitcad#6426), empty for none, and that work in words ("Static1 is
  // being solved"): its row has Solve's icon as a badge on its own and the
  // words first in its tooltip; kept for the rebuilds. Logged when it
  // changes: "Browser study working: Static1 is being solved" ("none").
  void setSimulationWorking(const QString& study, const QString& text);
  // The eye swipe (mitcad#5167): the row of a key eyeSwipePassed gives, as
  // it is now (an invalid node when it has none), and a row's eye drawn on
  // or off before its change runs (the swipe during a command's panel, which
  // runs its rows' light bulbs at its end); the next rebuild draws it as
  // the design has it.
  BrowserNode nodeOfKey(const QString& key) const;
  void previewEye(const QString& key, bool shown);
  // The selected rows Delete acts on when asked on `asked` (mitcad#2219):
  // those of its selection set, when it is a set's member row (their links
  // go, as Remove from Set), else those of no set (the items go, and with
  // them their links). A click on an item's row selects its rows in the
  // sets too, and one on a member row the item's own rows (showSelection),
  // so the row Delete was asked on tells which the user meant. On a
  // selection set's own row the selected set rows alone (mitcad#3030): the
  // sets go, never the items a click on a set's row selected with it.
  static QVector<BrowserNode> rowsToDelete(const QVector<BrowserNode>& selected, const BrowserNode& asked);
  // Expands to, selects and scrolls to the rows of a feature, its rows under
  // its sketches too; false when it has none (Find in Browser).
  bool reveal(const QString& feature);
  // The same for the row of a body (of a face, edge or vertex picked in
  // the view), a sketch or a datum.
  bool revealItem(const SelectionItem& item);
  // The same for the row of a node of a type and an id, as keyOf tells it
  // (a CAM setup, operation or toolpath pattern, mitcad#7223).
  bool revealNode(const BrowserNode& node) { return revealKeys({keyOf(node)}); }
  // Where the first row of a node `is` tells lies on the screen, from the
  // Browser's one edge to the other; empty when none is in sight.
  QRect rowOnScreen(const std::function<bool(const BrowserNode&)>& is) const;
  // The same for a component's own row (activationRowOf), which also becomes
  // the current row and gets the keyboard, as after a click on it
  // (mitcad#7598: New Component's row, for F2). A hidden Browser takes no
  // keyboard. False when the component has no row.
  bool focusComponentRow(const QString& component, const QString& occurrence);
  // The same for every member of a selection set (Find All in Browser,
  // mitcad#3102): the own rows of its items, never the set's links, each
  // row's folded parents opened (none folded); false when none has a row.
  bool revealSetMembers(const QString& set);
  // A feature's rows as reveal finds them, in one placement (mitcad#3255:
  // Find in Browser on a name of a model path in Edit Parameters): those
  // placed by the occurrence path `occurrence` ("O1/O4", empty in the
  // root), else every row of the feature; hasFeatureRows only says whether
  // there is one.
  bool revealFeatureAt(const QString& feature, const QString& occurrence);
  bool hasFeatureRows(const QString& feature, const QString& occurrence) const;
  // For the UI tests (mitcad#6351): scrolls to the first row whose place
  // logLayout would log as a line that matches (its name, "Browser <path>
  // at x,y", or its eye, radio button, arrow or badge) and that is not in
  // sight, as logLayout says; false when there is none, or when a row in
  // sight matches. A row in a folded folder stays there.
  bool scrollToPlace(const QRegularExpression& line);
  // The item's own row as revealItem finds it (not a selection set's link
  // to it), the first of several; an invalid node when it has none
  // (Hide/Show of one item, mitcad#2356).
  BrowserNode nodeOfItem(const SelectionItem& item) const;
  // Collapses every row below the top row, the descendants of a folded row
  // too, and forgets what was open: the remembered states of those rows are
  // "folded", so neither an arrow click (which opens only that row) nor a
  // rebuild reopens a subtree (mitcad#312). The top row (the root) is open,
  // its children in sight and folded (mitcad#426); its own arrow still folds
  // it. Only the presentation changes.
  void collapseAll();
  // A row's own branch (mitcad#3257: its context menu's Expand or
  // Collapse): None for a row without children (a leaf: no fold control)
  // or no row, else whether it is open now. setBranchOpen opens or folds
  // that row alone, as its fold control does; nothing for a leaf row. The
  // row is found by its key, as startRename finds it.
  enum class Branch { None, Folded, Open };
  Branch branchOf(const BrowserNode& node) const;
  void setBranchOpen(const BrowserNode& node, bool open);
  // Component activation action (mitcad#3417, Preferences > Assembly): the
  // active component changed from `previous` to `target` (component uids),
  // after the rebuild that shows it. Each side's row is the component's own
  // row in the occurrence given (the clicked or picked one; a selection
  // set's link stands for the component's own row there), else its first
  // row in sight in the Browser's order, else its first row. A collapse
  // folds the row and every row under it, an expansion opens them, as
  // `action` says (activationCollapsesPrevious and the others); the root's
  // own row stays open when it is folded. When Previous holds Target, the
  // rows between them stay open and only Previous's other branches fold;
  // when Target holds Previous and Target expands, Previous's branch is
  // folded within it. The rows above Target are opened, so that its row is
  // in sight, and the tree scrolls to it. Rows outside these branches and
  // that path keep their states; the states set are remembered over
  // rebuilds as a fold control's are. Logged "Browser activation action
  // <id>: <previous path> to <target path>, <n> folded, <m> opened".
  // Returns Target's occurrence path as resolved ("" for the root, also
  // when Target has no row).
  QString foldForActivation(ComponentActivationAction action, const QString& previous,
                            const QString& previousOccurrence, const QString& target,
                            const QString& targetOccurrence);
  // Cycle Bodies (mitcad#3251): the bodies' own rows in the Browser's order
  // (not a selection set's links), each placement once, as their items.
  QVector<SelectionItem> bodyRowItems() const;
  // Opens the folded rows above the item's own row, as their fold controls
  // do, and gives those rows, the outermost first (empty: none was folded,
  // or no row): each one's key and whether the user had folded it
  // (m_userFolds). foldRowKeys folds those of them again that are still
  // there and open, the innermost first, each as the user's fold or MitCad's
  // own as it was; a key's path for the log by rowPathOf (empty when the
  // row is gone). keysAbove: the keys of every row above the item's own
  // row, open or folded.
  struct OpenedRow {
    QString key;
    bool byUser = false;
  };
  QVector<OpenedRow> openAbove(const SelectionItem& item);
  QStringList keysAbove(const SelectionItem& item) const;
  void foldRowKeys(const QVector<OpenedRow>& rows);
  QString rowPathOf(const QString& key) const;
  // A design was opened (mitcad#426): the next rebuild gives the rows their
  // default states (what the design before left open is forgotten). Once the
  // panel shows with its size, a tree with more rows in sight than
  // availableHeight holds opens with the top row open and every row under it
  // folded; a tree that fits stays as it opened. Logged: "Browser opened
  // folded: <n> rows would not fit (<visible> visible)" or "Browser opened
  // expanded: <n> rows (<visible> visible)". Later rebuilds keep the rows as
  // they are. With `folds` (mitcad#6572: the states rowFolds gave when the
  // design was last closed) the rows open as they were left and nothing is
  // fitted; a row they do not name takes its default, a state of a row that
  // is gone does nothing. Logged: "Browser opened as left: <n> rows
  // remembered".
  void designOpened(const QHash<QString, bool>& folds = {});
  // The states to keep for the design's next opening, by row key: those of
  // the rows there are with rows under them. None while every row is as the
  // design opened by itself (its defaults, or folded to fit).
  QHash<QString, bool> rowFolds() const;
  // Fold state that follows an occurrence moved to another parent
  // (mitcad#3632, GitHub mitcad/Mitcad#1229): Move to Component…, a drag
  // onto another component's row, several rows or a rigid group at once,
  // and the Undo and Redo of it. A moved occurrence keeps its uid and its
  // component and only its path changes, so each rebuild pairs the
  // occurrence paths gone since the last one with the new ones of the same
  // uid and component (`before` and `after`: path and "uid|component", in
  // the tree's order). A component placed twice moves in both placements;
  // each new path takes the gone one that shares the most of its path, the
  // first in the tree's order on a tie. Returned: by old path, the new one.
  static QHash<QString, QString> movedOccurrences(const QVector<QPair<QString, QString>>& before,
                                                  const QVector<QPair<QString, QString>>& after);
  // The rows' fold states (by row key, whose occurrence is the part after
  // its last @) re-keyed to the new paths of `moved`; a state left at a new
  // path from an earlier visit is dropped first.
  static void moveFoldKeys(QHash<QString, bool>& expanded, const QHash<QString, QString>& moved);
  // Paste and Paste New of a component (mitcad#3665, GitHub
  // mitcad/Mitcad#1256): the copy's rows open and fold as the copied
  // occurrence's (`source`, its path) do when Paste is chosen. Taken before
  // the paste command runs: its rebuild gives the first new occurrence that
  // is not inside another new one the source's states, matched row by row
  // by kind and name, else by kind in order (Paste New's renamed rows), so
  // that rows the copy has and the source has not keep their defaults.
  // carryFoldTo then names the pasted occurrence's path (empty: the paste
  // was refused, nothing is carried); it is applied there at once if its
  // rows are already built and the rebuild did not carry it. Logged:
  // "Browser folds carried from <source row> to <copy row>".
  void carryFoldFrom(const QString& source);
  void carryFoldTo(const QString& path);
  // An inserted component (mitcad#5418): Insert Component, Insert from a
  // Project, From an Open Design…, Insert from Library and a design dropped
  // from the Projects panel name the occurrence insert_component added by
  // its uid (MainWindow::noteInserted). Its row comes in folded, every row
  // under it folded, and the rows above it open, so that it is in sight
  // under its parent; each placement of it where the component it went
  // into is placed more than once. Applied at once when the rebuild that
  // added it came before the call, else by the next rebuild that adds
  // occurrences, which forgets the uids it did not add. The states are
  // remembered as the user's: a row opened afterwards stays open. New
  // Component, Create Components from Bodies and Paste do not call it.
  // Logged: "Browser inserted rows folded: <row paths>".
  void foldInserted(const QString& uid);
  // The height the rows can have without scrolling, which designOpened fits
  // them to: the tree's viewport (the Docked layout's dock), unless a
  // layout whose panel grows with its rows gives its largest height here
  // (the Floating layout: FloatingLayout::maximumContentHeight; a negative
  // height, before its first layout, falls back to the viewport).
  int availableHeight() const;
  void setAvailableHeight(std::function<int()> height);
  // Renames a row in place: in these rows' editor, or in another
  // presentation's when one is set (mitcad#1356: the AppKit outline). The
  // presentation gets the row's presentation key (PresentationRow::key) and
  // returns false when it shows no such editable row. Logged "Renaming
  // <path>" when an editor opens.
  void startRename(const BrowserNode& node);
  // Whether a slow second click on `node` is still a rename attempt when
  // its wait ends (mitcad#5426): its row is current, the only one selected
  // and editable.
  bool isSlowRenameTarget(const BrowserNode& node) const;
  void setPresentationRenamer(std::function<bool(const QString& key)> renamer) {
    m_presentationRenamer = std::move(renamer);
  }
  // Another presentation's own keyboard row (mitcad#7598, focusComponentRow):
  // called with the row's presentation key instead of focusing these rows.
  void setPresentationFocuser(std::function<void(const QString& key)> focuser) {
    m_presentationFocuser = std::move(focuser);
  }
  // The control a linked component's row shows in its Activate radio
  // button's place (mitcad#3617, BrowserController): None, the radio button
  // as on any component's row; Unavailable, the radio button disabled (a
  // click on it changes nothing); EditInPlace, the Edit in Place button
  // (the `edit` icon). `tooltip` is the control's tooltip and the row's
  // accessible description. Asked for each component row (its component's
  // uid) when the rows are built; a click on the control is activateClicked
  // as before. Logged "Browser linked control <path>: unavailable|Edit in
  // Place" when a row's control changes.
  enum class LinkedControl { None, Unavailable, EditInPlace };
  struct LinkedRowControl {
    LinkedControl control = LinkedControl::None;
    QString tooltip;
  };
  void setLinkedRows(std::function<LinkedRowControl(const QString& component)> rows) {
    m_linkedRows = std::move(rows);
  }
  // What a sketch lies on (mitcad#4296, sketchPlaneText), asked when a
  // sketch row's tooltip shows (not for every row as the tree is made): a
  // line after its constraint state, logged as "Browser sketch plane
  // <path>: On: …".
  void setSketchPlaneText(std::function<SketchPlaneText(const QString& sketch)> text) {
    m_sketchPlaneText = std::move(text);
  }
  // The Copy and Paste keys on rows other than CAM's (mitcad#6585): the
  // window copies the selected components and bodies or pastes
  // (MainWindow::clipboardKey). False when the key is not the design's, as
  // Copy with no component or body selected: the row's text is copied then,
  // as in any list.
  void setClipboardKeys(std::function<bool(bool paste, bool autoRepeat)> keys) { m_clipboardKeys = std::move(keys); }
  // Closes an open rename editor without renaming; false when none is open.
  bool cancelEditing();
  // Rename's fx on a component's or a body's row (mitcad#3861): ends the
  // rename editor and asks for the row's name formula
  // (nameFormulaRequested).
  void nameFormulaClicked(QTreeWidgetItem* item);
  // Logs where the rows are, for UI tests (when it changed): "Browser <path>
  // at x,y" for a row whose middle is in sight (also "Browser eye ...",
  // "Browser radio ..."), and "<the same> out of sight" once, for a place
  // logged before whose row has left it (scrolled away, folded, gone), so
  // that a test never clicks a place that is not valid any more. Logged again
  // when the tree scrolls and when the panel moves in its window.
  void logLayout();
  // The height of all the rows in sight (a floating card is as high as
  // they, up to a share of the view).
  int contentHeight() const;
  // A compact width, which the dock opens with (mitcad#10).
  QSize sizeHint() const override;

  // The Rows background of the Floating layout (mitcad#419,
  // BrowserBackground.hpp): no card behind the tree; each row in sight on a
  // small box of the card's material, from its arrow to the end of its name
  // or radio button, the selection and the pointer shown on the box. A place
  // beside the rows is logged for UI tests ("Browser view beside the rows at
  // x,y", logLayout).
  void setRowsBackground(bool rows);
  bool rowsBackground() const { return m_rows; }
  // Where the rows' Activate radio button and Show eye are (mitcad#2223,
  // Preferences > Display, BrowserPreferences.hpp), in every layout and
  // background: Classic (the default) as described above; Right puts it in
  // one column at the right edge of the visible row (the viewport's, also
  // with a horizontal scroll bar), the same x on every row whatever its
  // depth or name, the eye left of the radio button when both are there
  // (the radio button's place kept on rows without one, so that the eyes
  // line up). The name is elided before the column; the fx badge and the
  // Make marker stay after it. With the Rows background every row's box
  // reaches the column at the card's right, and the widest row counts the
  // column in (rowsWidth). Applied at once; logged with the rows ("Browser
  // controls: activate right, eye classic", and while a control is on the
  // right "Browser right edge at x,y": the viewport's last column).
  void setControlPlaces(BrowserControlPlace activate, BrowserControlPlace eye);
  BrowserControlPlace activatePlace() const { return m_activatePlace; }
  BrowserControlPlace eyePlace() const { return m_eyePlace; }
  // The rows' spacing (mitcad#2513, Preferences > Display > Browser row
  // spacing): Standard, the default, each layout's row height as it always
  // was (Floating at least 26 px, Docked at least panel::kRowHeight);
  // Compact a fifth less, never so little that the icon, the name or the
  // light bulb and radio button are cut; Comfortable a quarter more
  // (spacedBrowserRowHeight). Applied at once: the rows laid out again, the
  // row at the top of the view kept there, the selection, the open folders
  // and the controls' places as they were; the card's height follows
  // (contentHeightChanged). Logged with the rows ("Browser row spacing
  // compact: rows 21 px high").
  void setRowSpacing(BrowserRowSpacing spacing);
  BrowserRowSpacing rowSpacing() const { return m_rowSpacing; }
  // The active component's highlight (mitcad#2618, Preferences > Display >
  // Highlight the active component in the Browser): while on, the header row
  // of the active component (the root's, or each occurrence of the active
  // component, as their radio buttons show) is tinted with its component's
  // colour (its bar's) at one intensity (browserRows::activeComponentTint),
  // in the Docked, the Floating Card and the Floating Rows layout. No other
  // row is tinted. A selected header shows the selection instead, and its
  // tint again once the selection moves to another row. The tint follows
  // every activation and the rows of each rebuild. Off, the default, the
  // rows look as before. Logged ("Browser active highlight on").
  void setHighlightActive(bool on);
  // The components' bars taken again from the palette in effect and the
  // rows' palette (mitcad#3134: Preferences › Display › Component colors
  // changed, or the theme), without a rebuild: the rows, their tint and the
  // log line follow at once.
  void refreshComponentColors();
  bool highlightActive() const { return m_highlightActive; }
  // Sketch buttons on feature rows (mitcad#3199, GitHub mitcad/Mitcad#676,
  // Preferences > General; off by default): while on, a feature row of the
  // Features folder (setConsumeSketches) with sketch rows under it ends
  // with a button for each of those sketches, its icon as its row has it,
  // a wider gap after the row's other parts; open or folded, so that a
  // folded feature's sketches are a click away. The pointer on a button
  // shows its sketch's name (and its row's tooltip); `click` opens the
  // sketch, as a double-click on its row does (Edit Sketch: a double-click
  // by default, a single click with SketchButtonClick::Single); a right
  // click shows the sketch row's own context menu. Neither selects a row,
  // as the rows' other inline buttons (the eye, the gear): a click
  // anywhere else on the row selects the feature. Where the row has no
  // room for a button each beside its whole name, it has one button with
  // their list instead (the first sketch's icon and how many; a single
  // sketch keeps its own button), which shows their names; choosing one
  // opens it, a right click or the Menu key on one shows its menu, and a
  // right click on the list's button lists them for their menus. Alt+Down
  // on a feature row with buttons shows the list too, for the keys. Rows
  // without sketches under them have no button; the Timeline does not
  // change. Applied at once; logged ("Browser sketch buttons on, open with
  // a double-click"), with the rows' places ("Browser sketch button
  // Root/Features/Extrude1/Sketch1 at x,y", "Browser sketch list button
  // Root/Features/Extrude1 at x,y", "Browser sketch buttons
  // Root/Features/Extrude1: Sketch1, Sketch2 as a list"), the list
  // ("Browser sketch list Root/Features/Extrude1: Sketch1 | Sketch2") and
  // what a button did ("Browser sketch button open <sketch row's path>",
  // "Browser sketch button menu <path>").
  void setSketchButtons(bool on, SketchButtonClick click);
  bool sketchButtons() const { return m_sketchButtons; }
  // The Show eye after each sketch button (mitcad#7398, GitHub
  // mitcad/Mitcad#2016, Preferences > Browser and Timeline; off by default;
  // only while the buttons are on): the eye of the sketch's own row, open,
  // crossed or dimmed as there, 2 px after its button; the button of a
  // hidden sketch is faded as its row's icon. A click shows or hides the
  // sketch as one on its row's eye (eyeClicked with the sketch row),
  // whatever click opens a sketch, and selects or opens no row; the pointer
  // on it shows that eye's tooltip, a right click the sketch row's menu.
  // The list's button has no eyes. Applied at once; logged ("Browser sketch
  // eyes on"), with the rows' places ("Browser sketch eye
  // Root/Features/Extrude1/Sketch1 at x,y", "Browser sketch eyes
  // Root/Features/Sweep1: Sketch2 shown, Sketch3 hidden") and the clicks
  // ("Browser sketch eye click <sketch row's path> (press)").
  void setSketchEyes(bool on);
  bool sketchEyes() const { return m_sketchEyes; }
  // The design policy's badges (mitcad#4042, Preferences > General > Show
  // design policy in the Browser; off by default): while on, every
  // component's row and the Root row show the component's design policy
  // as a small badge right after the name (and the Activate radio button
  // in its Classic place), before the Make marker, the link marker and the
  // fx badge: Hybrid, Component (the part preset), Assembly or Custom for
  // settings that are no preset, each its own shape (solid, outlined,
  // faintly filled, dashed); its tooltip says what the policy allows (for
  // Custom, what it does not). The name is elided before it. Off, the rows
  // as before. Applied at once; logged ("Browser design policy on").
  void setShowDesignPolicy(bool on);
  bool showDesignPolicy() const { return m_showDesignPolicy; }
  // The badge's word on the row at `path` now and its tooltip (for tests):
  // empty without a badge (no such row, no policy, or the badges off; the
  // tooltip is kept while they are off).
  QString policyBadge(const QString& path) const;
  QString policyTip(const QString& path) const;
  SketchButtonClick sketchButtonClick() const { return m_sketchButtonClick; }
  // The tint behind the row at `path` now (for tests): its component's
  // colour, translucent; invalid for a row without one (not an active
  // header, selected, the highlight off, or no such row).
  QColor activeTint(const QString& path) const;
  // Where a row's parts are in the tree's viewport (for tests): its name,
  // light bulb and radio button (empty without one), whether the name is
  // cut short; all empty for a row not laid out or no row at `path`
  // (BrowserNode::path, "Root/Bodies/Body1").
  // A feature row's sketch buttons (mitcad#3199): one per sketch in the
  // order of its sketch rows, or with `sketchList` the one button with the
  // list of them; empty without them. `sketchEyes` the Show eye after each
  // button (mitcad#7398); empty without them and with `sketchList`.
  struct RowPlaces {
    QRect name;
    QRect eye;
    QRect radio;
    bool elided = false;
    QVector<QRect> sketches;
    bool sketchList = false;
    QVector<QRect> sketchEyes;
    QRect policy; // the design policy's badge (mitcad#4042; empty without one)
    QRect board;  // a bent board's Flat or Bent (empty without one)
  };
  RowPlaces rowPlaces(const QString& path) const;
  // Whether `at` (in the tree's viewport) is on `row`'s Show eye where a
  // click there toggles the row's visibility (BrowserTree::clickPart's hit
  // area, in the eye's place, Classic or Right): a tutorial step that asks
  // to select the row holds such a press back (mitcad#3802).
  bool eyeAt(QTreeWidgetItem* row, const QPoint& at) const;
  // With the Rows background, where the panel takes the mouse, in its own
  // coordinates: the rows' boxes in sight and the gaps between adjacent
  // boxes (mitcad#2414: the wheel there scrolls the rows, not the camera),
  // the scroll bars shown and an open rename editor.
  QRegion rowsRegion() const;
  // With the Rows background, what the panel puts off after a change of its
  // rows or its height done now (mitcad#8197): the rows laid out, the left
  // scroll bar shown or gone, and rowsRegionChanged, by which the bare card
  // covers no more of the view than the rows now take.
  void settleRows();
  // The panel's width at which every row in sight shows its whole name on
  // its box (mitcad#1932: the bare card widens to it, up to a limit), the
  // panel `height` high; 0 without rows in sight. By the rows alone, not by
  // the panel's size now, so that it is the same before the panel is laid
  // out and while its card is collapsed (mitcad#7577).
  int rowsWidth(int height) const;
  // The Rows background's vertical scroll bar at the left edge, beside the
  // rows' start (mitcad#425), instead of the tree's at the right: a bar of
  // the panel's own that mirrors the tree's, shown while the rows overflow
  // (the tree moves right of it); in rowsRegion. Logged with the rows
  // ("Browser scroll bar at x,y", either bar).
  void setScrollBarOnLeft(bool left);
  // A bar above the rows, which the panel takes: its height counts in
  // contentHeight while it is shown, and with the Rows background it is in
  // rowsRegion on a box of its own. (The Configuration bar of mitcad#807
  // was one; it is a panel of its own since mitcad#1020.)
  void setTopBar(QWidget* bar);
  // The Make tab's markers (mitcad#1049): a small dot after the name of the
  // rows of these bodies (by uid, every occurrence's row), whose tooltip is
  // the text given (what of the body's material and print settings differs
  // from its component's). Kept over rebuilds; none to take them away.
  // Logged when they change: "Browser Make markers: Root/Bodies/Body1:
  // Own print settings: Walls", "Browser Make markers: none".
  void setMakeMarkers(const QHash<QString, QString>& markers);
  // The comments' marks (mitcad#7223): the comment icon after the name of
  // the rows of these nodes, each told by its type and uid as revealNode
  // does, with its tooltip. Kept over rebuilds; none to take them away.
  // Logged when the marked rows change: "Browser comment marks:
  // Root/CAM/Setup 1/Pocket 1", "Browser comment marks: none".
  void setCommentMarks(const QVector<std::pair<BrowserNode, QString>>& marks);
  // What the view found of a kept analysis it shows (mitcad#1230), by the
  // analysis' name: a warning (the Section Analysis shows bodies whole
  // because their clip failed) gives its row the warning's badge and
  // colour, and the text is its tooltip; a note that is no warning (its
  // plane cuts no shown body) only its tooltip. An analysis whose plane
  // cannot be found stays an error. Kept over rebuilds; an empty map takes
  // them away. Logged when a row's note changes: "Browser analysis note
  // Root/Analysis/Section1: warning <text>" (the text's lines joined by
  // " | "), "...: none".
  struct AnalysisNote {
    bool warning = false;
    QString text;
    bool operator==(const AnalysisNote& other) const { return warning == other.warning && text == other.text; }
    bool operator!=(const AnalysisNote& other) const { return !(*this == other); }
  };
  void setAnalysisNotes(const QHash<QString, AnalysisNote>& notes);

signals:
  // With the Rows background, rowsRegion changed (the rows scrolled, opened,
  // folded, were rebuilt, renamed or selected; the panel was resized).
  void rowsRegionChanged();
  // The rows in sight changed in number.
  void contentHeightChanged();
  // Rows were selected: the items of the rows that stand for one, and the
  // features of the feature rows under sketches (mitcad#177).
  void rowsPicked(const mitcad::Selection& items, const QStringList& features);
  // The items of rows another presentation selected.
  void itemsPicked(const mitcad::Selection& items);
  void eyeClicked(const mitcad::BrowserNode& node);
  // The eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700): a press on an
  // eye (eyeClicked, its row toggled as a click) that moves past the drag
  // distance starts it, with the row as it was before the press (and its
  // key, as nodeOfKey takes it); then each further row with an eye the
  // pointer passes, up or down, that is of the first row's type under the
  // same parent row (mitcad#6255), each once (its key: nodeOfKey); the
  // release ends it, Esc during it cancels it. A swipe selects nothing.
  void eyeSwipeStarted(const mitcad::BrowserNode& first, const QString& key);
  void eyeSwipePassed(const QString& key);
  void eyeSwipeEnded(bool cancelled);
  // The Assembly Pose marker left of a component row's eye (mitcad#3494).
  void assemblyPoseClicked(const mitcad::BrowserNode& node);
  // The Flat or Bent after a bent board's name.
  void boardShapeClicked(const mitcad::BrowserNode& node);
  void activateClicked(const mitcad::BrowserNode& node);
  // The Root row's preset icon clicked (mitcad#3547): Design Policy for the
  // root, its presets checked against what the root holds.
  void rootPresetClicked();
  // The gear of a configurable component's row (mitcad#2778: a library
  // part's or a linked design's, shown while the pointer is over the row or
  // the row is selected, its place logged "Browser gear <path> at x,y")
  // was clicked: its options' card opens.
  void optionsClicked(const mitcad::BrowserNode& node);
  void renamed(const mitcad::BrowserNode& node, const QString& name);
  // A slow second click on a selected row that can be renamed (mitcad#177).
  void renameClicked(const mitcad::BrowserNode& node);
  // Rename's fx was clicked (mitcad#3861): the row's name is to be given by
  // a formula, in the Formula Editor.
  void nameFormulaRequested(const mitcad::BrowserNode& node);
  void doubleClicked(const mitcad::BrowserNode& node);
  // A plain left click on a named view's row (mitcad#5677): the view is
  // shown, as by its menu's Show View.
  void namedViewClicked(const mitcad::BrowserNode& node);
  // The Delete key: the selected rows rowsToDelete gives for the current
  // row (a selection set's member rows alone on a member row, mitcad#2219).
  void deleteRequested(const QVector<mitcad::BrowserNode>& nodes);
  // Ctrl+C or Ctrl+V on a CAM row (idea C2, user 2026-12-14): its copy or
  // paste, as its right-click has them.
  void camClipboardRequested(const mitcad::BrowserNode& node, bool paste);
  void contextMenuRequested(const mitcad::BrowserNode& node, const QPoint& globalPosition);
  // Ctrl+F (Cmd+F on macOS) in the rows: the timeline's search (mitcad#179).
  void searchRequested();
  // The pointer came over a joint's, as-built joint's or constraint set's
  // row (mitcad#523), placed by `occurrence`; an empty uid when it left
  // the joint rows.
  void jointHovered(const QString& uid, const QString& occurrence);
  // The pointer came over a body's, a component's or an occurrence's row
  // (mitcad#1022), or left them (an invalid node: another row, or out of
  // the rows). The root's row stands for no bodies of its own here.
  void bodiesHovered(const mitcad::BrowserNode& node);
  // The pointer came over a feature's, a sketch's or a construction
  // feature's row, or left them (an empty uid; mitcad#1327: the view paints
  // the places its notices name).
  void featureHovered(const QString& uid);
  // The pointer came over a sketch curve's row (mitcad#1978), or left them
  // (an invalid node): the view paints the curve.
  void curveHovered(const mitcad::BrowserNode& node);
  // An origin or construction plane, axis or point (mitcad#4506).
  void datumHovered(const mitcad::BrowserNode& node);
  // The pointer came over a sketch's row (mitcad#4947: in the Sketches
  // folder, under a feature using it or in an occurrence), or left it (an
  // invalid node): the view draws the sketch's curves and points with the
  // places its notices name. A sketch row sends this, not featureHovered.
  void sketchHovered(const mitcad::BrowserNode& node);
  // The fx badge of a bound row (mitcad#862): the pointer rests on it
  // (`pinned` false) or it was clicked; `anchor` is the badge in global
  // coordinates. The controller shows the row's bindings card.
  void bindingsRequested(const mitcad::BrowserNode& node, const QRect& anchor, bool pinned);
  // CAM (mitcad#1013): a CAM operation's row dragged onto another
  // operation's row or a setup's row (Browser CAM drop: …), and the
  // operation whose row is selected (0: none) after the rows' selection
  // changed.
  void camOperationDropped(const mitcad::BrowserNode& source, const mitcad::BrowserNode& target);
  void camOperationSelected(int operation);
  // The simulation study whose row, or a row of whose supports, loads or
  // other items, is selected first after the rows' selection changed
  // (mitcad#5712: its type's tab in the Simulate workspace); not sent when
  // no such row is selected.
  void simulationStudySelected(const QString& study);
  // Body or component rows dragged and let go where they may go
  // (mitcad#2103, dropFor): `sources` the rows dragged (the selected rows
  // of the pressed row's kind when it is one of them, else that row), in
  // the tree's order; `target` the row they were let go on. A block of
  // manual G-code is dragged alone (mitcad#2532).
  void rowsDropped(const QVector<mitcad::BrowserNode>& sources, const mitcad::BrowserNode& target,
                   mitcad::BrowserDrop place);
  // Rows let go on a selection set's row (mitcad#3261) while the set lacks
  // one of their items (setDropMembers): `sources` the rows a set takes of
  // the selected rows dragged (of any kind, not a set's links; else the
  // pressed row alone), in the tree's order; `set` the set's name.
  void rowsDroppedOnSet(const QVector<mitcad::BrowserNode>& sources, const QString& set);
  // The rows' looks changed in place, without a rebuild (mitcad#1352): the
  // Make markers (setMakeMarkers) or an analysis row's note
  // (setAnalysisNotes). Another presentation reads presentationRows again.
  void rowsRestyled();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  // The theme changed (mitcad#1104): the rows painted again in its colours
  // and their name colours logged (logRowColours).
  void changeEvent(QEvent* event) override;
  // Out of sight (the Start page, a folded card): the rows' places are
  // logged again when it shows, also where they were (mitcad#6943).
  void hideEvent(QHideEvent* event) override;

private:
  friend class BrowserTree;

  // With the Rows background: rowsRegionChanged once the changes in hand
  // are laid out.
  void queueRowsRegion();
  // designOpened: the fit, once the panel shows with its size.
  void queueFit();
  void fitOpenedDesign();
  // Folds every row below the top row, which is opened; remembered so.
  // byUser: by Collapse All, not to fit an opened design (m_userFolds).
  void foldBelowTop(bool byUser);
  // The rows in sight: those whose parents are all open; and a row's height.
  int shownRows() const;
  int rowHeight() const;

  // The features under each sketch (mitcad#177), by the sketch's uid, and
  // the components each feature's bodies are in, by the feature's uid.
  struct SketchUses {
    QHash<QString, QVector<const DocumentSnapshot::Feature*>> features;
    QHash<QString, QSet<QString>> resultComponents;
  };

  // The rows of a snapshot, all of them: into the empty tree, or under
  // m_beside while a rebuild compares them with the tree's (mitcad#7018).
  void addRows(const DocumentSnapshot& snapshot, bool originShown);
  // The items a snapshot has, whatever is shown of them: a rebuild of the
  // same ones tries takeRows first.
  static QByteArray itemsOf(const DocumentSnapshot& snapshot);
  // Gives the tree's rows (`shown`: their nodes) what is new about them in
  // the rows made `beside`, each value that differs, and m_nodes back their
  // rows. False, with the tree as it is, when they are not the same rows in
  // the same order.
  bool takeRows(QTreeWidgetItem& beside, const QHash<QTreeWidgetItem*, BrowserNode>& shown);
  // Opens or folds a row being made, or keeps it for takeRows.
  void openRow(QTreeWidgetItem* item, bool open);
  QTreeWidgetItem* m_beside = nullptr;
  QHash<QTreeWidgetItem*, bool> m_openBeside;
  QByteArray m_itemsShown; // itemsOf the rows in the tree
  int m_rowsTaken = -1;
  QTreeWidgetItem* addRow(QTreeWidgetItem* parent, const BrowserNode& node, const QString& icon,
                          const QString& tooltip = QString());
  // A component's Notebook with its pages and Named Places (mitcad#8137).
  void addNotebookRows(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot, const QString& component,
                       const QString& occurrence, bool shown);
  void addComponentRows(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot,
                        const QString& component, const QString& occurrence, bool shown,
                        const SketchUses& uses, const QString& envelope = QString());
  // The rows of the features that use a sketch, under its row (mitcad#177).
  void addFeatureRows(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot,
                      const DocumentSnapshot::Feature& sketch, const QString& occurrence, bool shown,
                      const SketchUses& uses);
  // A sketch's or a construction feature's row (`sketch` false) under
  // `parent`: in its folder, or under the row of the feature `under` that
  // uses it (mitcad#1699), where `users` features use it (more than one:
  // the shared mark). `kindShown`: View › Show shows its kind.
  QTreeWidgetItem* addSketchRow(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot,
                                const DocumentSnapshot::Feature& feature, const QString& occurrence,
                                const QString& component, bool sketch, bool shown, bool kindShown,
                                const QString& under = QString(), int users = 0);
  // A feature row's looks, under a sketch or in the Features folder: the
  // linked mark for a result in `linked` components (mitcad#177), its
  // level, grey when `off` (suppressed, rolled back) or not shown, and the
  // fx badge of a Suppress When condition (mitcad#809).
  void markFeatureRow(QTreeWidgetItem* row, const DocumentSnapshot::Feature& feature, const QStringList& linked,
                      bool off, bool shown);
  // The Features folder of a component (mitcad#1699, setConsumeSketches):
  // its features, each with the sketches it uses (`users`: sketchUsers).
  void addFeaturesFolder(QTreeWidgetItem* parent, const DocumentSnapshot& snapshot, const QString& component,
                         const QString& occurrence, bool shown, const SketchUses& uses,
                         const QHash<QString, int>& users);
  // A sheet-metal body's rules and Flat Pattern under its row (mitcad#210).
  void addSheetRows(QTreeWidgetItem* bodyRow, const DocumentSnapshot& snapshot, const BrowserNode& body,
                    bool shown);
  // A body's Infill Zones under its row (mitcad#6068): the feature's row,
  // edited, renamed and deleted as the timeline's.
  void addInfillRows(QTreeWidgetItem* bodyRow, const DocumentSnapshot& snapshot, const BrowserNode& body,
                     bool shown);
  // A constraint set's rows under its row (mitcad#148).
  void addConstraintRows(const DocumentSnapshot& snapshot, const DocumentSnapshot::Feature& feature,
                         QTreeWidgetItem* parent, bool shown);
  // A failed feature's or a warned one's row (mitcad#1040): its level's
  // badge on its icon, its name in the level's colour and the level's word
  // in its tooltip; logged ("Browser level <path>: warning") when it
  // changes. False for a feature with neither.
  bool markLevel(QTreeWidgetItem* row, const DocumentSnapshot::Feature& feature);
  // A body's row whose sheet metal a feature took away (mitcad#7363): the
  // warning's badge on its icon and its name in the warning's colour (its
  // tooltip says why); logged as markLevel's when it changes.
  void markLostSheet(QTreeWidgetItem* row, bool lost);
  // A placed component's row whose source has features that failed
  // (mitcad#7658): the warning's badge on its icon, its name in the
  // warning's colour and what failed in its tooltip, as `warning`, the
  // feature that warns of it, has it; an acknowledged one is only in the
  // tooltip. Logged as markLevel's when it changes.
  void markSourceFailures(QTreeWidgetItem* row, const DocumentSnapshot::Component& component,
                          const DocumentSnapshot::Feature* warning);
  // A component's row whose linked file is not at `file` (mitcad#7826;
  // empty: it is there, or there is none): the same mark, unless the row is
  // `marked` already, and in its tooltip where the file is expected and that
  // the bodies shown are the saved ones. Logged when it changes.
  void markMissingLink(QTreeWidgetItem* row, const QString& file, bool marked);
  QSet<QString> m_loggedMissing; // the rows' paths
  // A component's row whose linked file changed since its bodies were read
  // (mitcad#8096, `changedLinkFile`): the same mark, unless the row is
  // `marked` already, and in its tooltip the file and how it is taken;
  // `linkedIn` is the name of the linked design it is inside, for one that
  // links the file itself. Logged when it changes.
  void markChangedLink(QTreeWidgetItem* row, const DocumentSnapshot::Component& component, const QString& linkedIn,
                       bool marked);
  QSet<QString> m_loggedChangedLinks; // the rows' paths
  BrowserNode nodeOf(const QTreeWidgetItem* item) const;
  QString keyOf(const BrowserNode& node) const;
  // A component's own row for foldForActivation (mitcad#3417): the one of
  // `occurrence`, else the first in sight, else the first; null when the
  // component has no row.
  QTreeWidgetItem* activationRowOf(const QString& component, const QString& occurrence) const;
  // The markers of setMakeMarkers on the rows there are (mitcad#1049).
  void applyMakeMarkers();
  QHash<QString, QString> m_makeMarkers; // by body uid
  QString m_loggedMakeMarkers;           // the markers' log line, as last logged
  // The marks of setCommentMarks on the rows there are (mitcad#7223).
  void applyCommentMarks();
  QHash<QString, QString> m_commentMarks; // by the row's key (keyOf)
  QString m_loggedCommentMarks;           // the marked rows, as last logged
  // "Browser Root preset: hybrid" (mitcad#3547), as last logged.
  QString m_loggedRootPreset;
  // "Browser active component: Root/Child:1" (mitcad#3637), as last logged.
  QString m_loggedActiveComponent;
  // The geometry link markers (mitcad#3288) of the rows just built: each
  // end of every feature's `geometryLinks` marks its feature's rows at its
  // occurrence, or where the arrangement has none, its body's rows, the
  // bodies the feature made, else its occurrence's row; the tooltip lists
  // the counterparts. Logged as one line when they change.
  void applyGeometryLinks(const DocumentSnapshot& snapshot);
  QString m_loggedGeometryLinks;
  // An analysis row as its entry of the `analyses` query and its note
  // (setAnalysisNotes) give it: icon, tooltip and name colour (mitcad#1230).
  void styleAnalysisRow(QTreeWidgetItem* item, const QJsonObject& analysis);
  // The notes of setAnalysisNotes on the analysis rows there are.
  void applyAnalysisNotes();
  QHash<QString, AnalysisNote> m_analysisNotes;   // by analysis name
  QHash<QString, QJsonObject> m_analysisRows;     // the rows' analyses, by name
  QHash<QString, QString> m_loggedAnalysisNotes;  // the notes last logged, by path
  QHash<QString, QString> m_loggedAnalysisErrors; // the model's reasons last logged, by name (mitcad#4158)
  // Logs the rows whose names have a colour role, by role, with the colour
  // it gives on the rows' palette now (mitcad#1104), when it changed:
  // "Browser row colours: dark, hidden #d0d4da: Root/Bodies/Body1, Root/Origin".
  // A value that is no level's role is logged as "unknown <n>: <paths>"
  // (mitcad#1143), so that a test sees a wrong role.
  void logRowColours();
  QString m_loggedRowColours; // its line, as last logged
  // The components' bars (mitcad#1876): every row of a component has a bar
  // of its component's colour at its left, before its arrow, light bulb and
  // icon, the timeline's colour of that component (ComponentColors.hpp), the
  // default orange for the root's rows; Design Settings and Named Views have
  // none. By component uid, as the last rebuild took them from its snapshot.
  QHash<QString, QColor> m_componentColors;
  // The name formulas of components and bodies (mitcad#3861), as the last
  // rebuild took them from its snapshot: by "component:<uid>" and
  // "body:<uid>", each its formula and why the name is not its value
  // (empty: it is); a row with none still offers Rename's fx.
  QHash<QString, QStringList> m_nameFormulas;
  // The components they were taken from and whether for a dark palette
  // (mitcad#3134: a pre-made accessible palette has lighter values for dark
  // surfaces), so that a theme or a palette change takes them again.
  QVector<DocumentSnapshot::Component> m_colorComponents;
  bool m_componentColorsDark = false;
  void takeComponentColors();
  // Logs the component, occurrence and body rows' bars in the tree's order
  // after a rebuild, when the line changed: "Browser colors: Root #f29e1a,
  // Root/Bodies/Body1 #f29e1a, Root/Bolt:1 #e0892a, Root/Bolt:1/Bodies/Body2
  // #e0892a, ..." (a row without one "none").
  void logComponentColors();
  QString m_loggedComponentColors; // its line, as last logged
  bool revealKeys(const QSet<QString>& keys);
  // The keys of a feature's own rows (reveal) and of an item's own rows
  // (revealItem), never a selection set's links.
  QSet<QString> featureRowKeys(const QString& feature) const;
  QSet<QString> itemRowKeys(const SelectionItem& item) const;
  // A feature's row keys in one placement, else all of them (mitcad#3255).
  QSet<QString> featureRowKeysAt(const QString& feature, const QString& occurrence) const;
  void selectionChanged();
  void itemEdited(QTreeWidgetItem* item, int column);
  void logSelection();

  BrowserTree* m_tree = nullptr;
  QHash<QTreeWidgetItem*, BrowserNode> m_nodes;
  QHash<QString, bool> m_expanded; // by row key
  // The rows the user folded, by row key: with the fold control, the keys,
  // the context menu, Collapse All or a Component activation action, or as
  // the design was left. A selection shown or an owner marked scrolls to such
  // a row and never opens it. Not the folds MitCad makes itself (a design
  // folded to fit, an inserted component), which a pick opens.
  QHash<QString, bool> m_userFolds;
  // Remembers a row's state over rebuilds, and whether the user folded it.
  void noteFold(const QString& key, bool expanded, bool byUser);
  // The outermost row the user folded over `row`, else `row` itself.
  QTreeWidgetItem* foldedOver(QTreeWidgetItem* row) const;
  // Whether the row's middle is in the view (as logLayout tells it).
  bool rowInSight(const QTreeWidgetItem* row) const;
  QHash<QString, bool> m_fittedFolds; // m_expanded as fitOpenedDesign folded it (rowFolds)
  // The occurrences of the last rebuild (mitcad#3632): path and
  // "uid|component", in the tree's order (movedOccurrences), and the paths
  // the current rebuild added that no gone occurrence moved to, in the
  // tree's order (mitcad#3665).
  QVector<QPair<QString, QString>> m_occurrenceIds;
  QStringList m_newOccurrences;
  // A copied occurrence's rows' fold states (mitcad#3665, carryFoldFrom):
  // each row by kind and name, with its rows below.
  struct FoldTemplate {
    BrowserNode::Type type = BrowserNode::Type::None;
    QString name;
    bool expanded = false;
    bool byUser = false; // folded by the user (m_userFolds)
    bool branch = false; // the source row had rows under it: `expanded` counts
    std::vector<FoldTemplate> children;
  };
  bool m_carryFold = false; // a template waits for its copy's rows
  FoldTemplate m_carriedFold;
  QString m_carriedFoldSource; // the source row's path, for the log line
  QString m_carriedFoldTarget; // empty: the first new occurrence of the next rebuild
  void captureFold(const QTreeWidgetItem* item, FoldTemplate* into) const;
  void applyFold(QTreeWidgetItem* item, const FoldTemplate& from);
  // Applies the waiting template to the occurrence at `path` when its row
  // is built; true when it did.
  bool applyCarriedFold(const QString& path);
  // The occurrences the last rebuild added (mitcad#5418): the paths no
  // occurrence of the rebuild before had or moved to, in the tree's order,
  // also on the first rebuild of a design without occurrences before (where
  // m_newOccurrences has none); and the inserted occurrences' uids waiting
  // for their rows (foldInserted).
  QStringList m_addedOccurrences;
  QStringList m_foldInserted;
  // Folds the rows of the outermost added occurrences whose uid is in
  // `uids` and opens the rows above them; the uids found are taken out of
  // `uids`. True when it folded any.
  bool applyInsertedFold(QStringList& uids);
  // The occurrence's own row at `path` (not a selection set's link).
  QTreeWidgetItem* occurrenceRow(const QString& path) const;
  QHash<QString, QString> m_loggedLevels; // the rows' levels last logged, by path (mitcad#1040)
  // A linked subassembly's row and failure last logged, by path (mitcad#2695).
  QHash<QString, QString> m_loggedLinkRows;
  QHash<QString, QString> m_loggedMilestones; // by the row's path (mitcad#8118)
  // The explode view shown in the 3D view, and the Exploded Views rows as
  // last logged (mitcad#2113).
  QString m_shownExplodeView;
  QString m_loggedExplodeViews;
  // Each component's construction sets as last logged (mitcad#2514).
  QHash<QString, QString> m_loggedConstructionSets;
  // The rows whose transparent eye was logged last, by path (mitcad#1093).
  QSet<QString> m_loggedTransparent;
  // The Sketch Blocks folder's rows as last logged (mitcad#2110).
  QString m_loggedSketchBlocks;
  QString m_loggedPurchasedItems; // mitcad#5005
  QString m_loggedDisplayStates;  // mitcad#5530
  // The Selection Sets folder's rows as last logged (mitcad#2192).
  QString m_loggedSelectionSets;
  // The selection sets' eyes (mitcad#3263), set after the rebuild built
  // every row: on while every row of setEyeRows is shown, off while one of
  // them is hidden; none for a set without such rows. Logged when the line
  // changes: "Browser set eyes: Favourites on 3/3; Parts off 1/2" ("none").
  void applySetEyes();
  QString m_loggedSetEyes;
  // The owners' marks of setOwnerMarks (mitcad#1704) on the rows there are:
  // the row to scroll to (null: none marked).
  QTreeWidgetItem* applyOwnerMarks();
  Selection m_ownerMarks;     // as given
  QString m_loggedOwnerMarks = QStringLiteral("none"); // the marked rows' paths, as last logged
  // The rows logged last as left out by Isolate, by path (mitcad#1700).
  QSet<QString> m_loggedIsolatedOut;
  // The rows logged last with the isolated marker, by path (mitcad#3243).
  QSet<QString> m_loggedIsolatedTargets;
  // The bodies and sketches whose Selectable is off, each in one
  // occurrence, of the snapshot being shown (mitcad#3244), and the rows
  // logged last with the unselectable marker, by path.
  Selection m_unselectable;
  QSet<QString> m_loggedUnselectable;
  // The rows logged last with an Assembly Pose marker, by path, with the
  // marker (mitcad#3494).
  QHash<QString, QString> m_loggedAssemblyPoses;
  // The rows logged last with a bent board's shape, by path, with it.
  QHash<QString, QString> m_loggedBoards;
  // The rows logged last as hidden with a parent, by path (mitcad#1995),
  // and the hidden occurrences above the rows being added now (their
  // nearest one's name, their paths).
  QSet<QString> m_loggedHiddenWith;
  QString m_hiddenWith;
  QStringList m_hiddenParents;
  // The CAM rows' states as last logged ("Browser CAM: …", mitcad#1013).
  QString m_loggedCam;
  QString m_loggedCamProfiles; // "Browser CAM points profiles: …" (mitcad#2767)
  QString m_loggedSimulation;
  // setSimulationResultsShown's study and its line as last logged (mitcad#5924).
  QString m_simulationResultsShown;
  QString m_loggedStudyEyes;
  // setSimulationWorking's (mitcad#6426), and the marked row's icon and
  // tooltip as they were without it.
  QString m_simulationWorking;
  QString m_simulationWorkingText;
  QString m_loggedStudyWorking;
  QHash<QTreeWidgetItem*, std::pair<QIcon, QString>> m_workingRowBase;
  void markSimulationWorking(QTreeWidgetItem* item, const QString& study);
  QString m_loggedSimulationMaterials; // "Browser simulation materials: …" (mitcad#5925)
  QString m_loggedCamPatterns; // "Browser CAM patterns: …" (PT2), once there are some
  QString m_loggedCamErrors;
  QString m_loggedCamStock;  // "Browser CAM stock material: …" (mitcad#7215)
  QString m_loggedCamNest;   // "Browser CAM nest out of date: …" (mitcad#7222)
  QString m_loggedCamCrib;   // "Browser CAM error rows: …" (mitcad#2891)
  QString m_loggedCamDrills; // "Browser CAM drill warnings: …" (mitcad#7220), once there are some
  QSet<QString> m_shownSelection;  // what showSelection last selected (items and features)
  bool m_building = false;
  // The row renamed in the tree (mitcad#2687), until a rebuild shows its
  // new name: its key and its parent's before the rename, and the row as
  // it is to come back (its new name). A row whose key holds its name (a
  // folder, a selection set) comes back with a new key; the rebuild finds
  // it by its new name in its old place and keeps it the current and
  // selected row as it was.
  struct RenamedRow {
    QString key;
    QString parentKey;
    BrowserNode node;
  };
  RenamedRow m_renamed;
  // The end of a rebuild: the rows selected before it (by key) selected
  // again, the current row current again (mitcad#2687), the renamed row
  // found under its new key.
  void restoreRows(const QSet<QString>& selected, const QString& current);
  bool m_consumeSketches = false;    // setConsumeSketches (mitcad#1699)
  bool m_originShown = false;        // the Origin folder's light bulb, as last rebuilt
  bool m_originsKindShown = true;    // View › Show's Origins (mitcad#1287), as last rebuilt
  // A component other than the root active (mitcad#3322): the root's
  // origin rows greyed and not selectable, as last rebuilt.
  bool m_rootOriginAside = false;
  bool m_otherOriginsTaken = false; // setOtherOriginsTaken (mitcad#6000)
  QString m_rootOriginName;         // the root component's name, as last rebuilt
  // The origin's rows greyed by its light bulb or View › Show.
  void styleOriginRows(QTreeWidgetItem* folder);
  QString m_logged;
  QSet<QString> m_loggedPlaces; // what logLayout logged a place for, and has not logged out of sight
  QString m_loggedSelection;
  QString m_loggedMenuRow; // setMenuRow (mitcad#3262): the path logged, empty for none
  // pointFromView (mitcad#4351): the joint and occurrence pointed at (kept
  // over rebuilds) and the row's path logged, empty for none.
  QString m_viewPointedJoint;
  QString m_viewPointedOccurrence;
  QString m_loggedViewPointed;
  bool m_rows = false; // the Rows background (mitcad#419)
  bool m_rowsQueued = false;
  // setControlPlaces (mitcad#2223).
  BrowserControlPlace m_activatePlace = BrowserControlPlace::Classic;
  BrowserControlPlace m_eyePlace = BrowserControlPlace::Classic;
  BrowserRowSpacing m_rowSpacing = BrowserRowSpacing::Standard; // setRowSpacing (mitcad#2513)
  bool m_highlightActive = false;                               // setHighlightActive (mitcad#2618)
  // setSketchButtons (mitcad#3199): on, and the click that opens a sketch.
  bool m_sketchButtons = false;
  SketchButtonClick m_sketchButtonClick = SketchButtonClick::Double;
  bool m_sketchEyes = false; // setSketchEyes (mitcad#7398)
  bool m_showDesignPolicy = false; // setShowDesignPolicy (mitcad#4042)
  // The sketch row a feature row's sketch button `button` stands for, an
  // invalid node for none.
  BrowserNode sketchButtonNode(QTreeWidgetItem* feature, int button) const;
  // A sketch button's sketch opened (doubleClicked with its sketch row) and
  // its sketch row's menu shown (contextMenuRequested), each logged.
  void openSketchButton(QTreeWidgetItem* feature, int button);
  void sketchButtonMenu(QTreeWidgetItem* feature, int button, const QPoint& globalPosition);
  // The Show eye after a sketch button clicked (mitcad#7398): eyeClicked
  // with its sketch row, logged.
  void clickSketchEye(QTreeWidgetItem* feature, int button, bool doubleClick);
  // The list of a feature row's sketches under `anchor` (global), once the
  // event that asks for it is done with; `menus`: an entry chosen shows its
  // sketch row's menu rather than opening it.
  void queueSketchList(QTreeWidgetItem* feature, const QRect& anchor, bool menus);
  void showSketchList(const QString& featureKey, const QRect& anchor, bool menus);
  // setScrollBarOnLeft (mitcad#425): the bar at the left, and its place.
  void placeLeftScrollBar();
  // The room the bar above the rows (setTopBar) takes; 0 while it is hidden.
  int topBarHeight() const;
  bool m_scrollBarLeft = false;
  QScrollBar* m_leftBar = nullptr;
  bool m_fitPending = false; // designOpened, until the panel showed with its size
  bool m_fitQueued = false;
  std::function<int()> m_availableHeight; // setAvailableHeight
  std::function<bool(const QString&)> m_presentationRenamer; // setPresentationRenamer
  std::function<void(const QString&)> m_presentationFocuser; // setPresentationFocuser (mitcad#7598)
  std::function<LinkedRowControl(const QString&)> m_linkedRows; // setLinkedRows (mitcad#3617)
  std::function<SketchPlaneText(const QString&)> m_sketchPlaneText; // setSketchPlaneText (mitcad#4296)
  std::function<bool(bool, bool)> m_clipboardKeys; // setClipboardKeys (mitcad#6585)
  QString m_loggedSketchPlane;
  // A row's tooltip `own` as shown (BrowserTree): a sketch row's with what
  // the sketch lies on (mitcad#4296), rich text in the warning colour when
  // its plane or face is gone; any other row's as it is.
  QString rowTip(const QTreeWidgetItem* item, const QString& own);
  // A component row's linked control (setLinkedRows) set on its item, and
  // the controls last logged, by path.
  void markLinkedControl(QTreeWidgetItem* item, const QString& component);
  QHash<QString, QString> m_loggedLinkedControls;
  // The joint row under the pointer (mitcad#523): jointHovered when it
  // changes ("uid@occurrence", empty: none).
  void hoverJoint(const BrowserNode& node);
  QString m_hoveredJoint;
  // The body, component or occurrence row under the pointer (mitcad#1022):
  // bodiesHovered when it changes (its key, empty: none).
  void hoverBodies(const BrowserNode& node);
  QString m_hoveredBodies;
  // The feature row under the pointer (mitcad#1327): featureHovered when
  // it changes (its uid, empty: none); a sketch's row (mitcad#4947):
  // sketchHovered, its key "sketch-row:" and the row's keyOf.
  void hoverFeature(const BrowserNode& node);
  QString m_hoveredFeature;
  // The sketch curve row under the pointer (mitcad#1978): curveHovered
  // when it changes (its key, empty: none).
  void hoverCurve(const BrowserNode& node);
  QString m_hoveredCurve;
  void hoverDatum(const BrowserNode& node);
  void updateDatumUnderPointer();
  QString m_hoveredDatum;
  // setSketchCurves: the curves by sketch uid, their rows under a sketch's
  // row (`sketchRow`), and the count line last logged.
  void addCurveRows(QTreeWidgetItem* sketchRow);
  QHash<QString, QVector<BrowserSketchCurve>> m_sketchCurves;
  QString m_loggedSketchCurves = QStringLiteral("none");
  QWidget* m_topBar = nullptr; // setTopBar (mitcad#807)
  // The pointer resting on a row's fx badge (mitcad#862): after a moment
  // bindingsRequested (not pinned). The row's key, empty: on no badge.
  void hoverBindings(QTreeWidgetItem* item, const QPoint& at);
  void bindingsRested();
  QString m_bindingsHover;
  QTimer* m_bindingsTimer = nullptr;
  // setParentCheck (mitcad#3194).
  std::function<browser_order::ParentVerdicts(const QStringList&)> m_parentCheck;
  // setMoveCheck (mitcad#3413).
  std::function<browser_order::ParentVerdicts(const QVector<BrowserNode>&)> m_moveCheck;
};

} // namespace mitcad
