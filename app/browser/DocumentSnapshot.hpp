// SPDX-License-Identifier: MIT
#pragma once

#include <memory>
#include <optional>

#include <QByteArray>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QPair>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

#include "../framework/Command.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../sketch/SketchLengthText.hpp"

namespace mitcad {

// What the browser, the timeline and the view show of the document's
// structure, read once per change from the model's queries (timeline,
// components, bodies, profiles, document).
struct DocumentSnapshot {
  // A feature's direct reference to another component's geometry
  // (mitcad#3288: the timeline's `geometry_links`): the feature whose
  // geometry it uses, the occurrence paths of that geometry (`source`) and
  // of the using feature's component (`target`), "" for the root, and the
  // body the geometry is on when the reference names it.
  struct GeometryLink {
    QString feature;
    QString source;
    QString target;
    QString body;
  };
  struct Feature {
    QString uid;
    QString name;
    QString type;   // sketch, extrude, construction_plane, ...
    QString status; // ok, warning (ok with warnings, P9), error, suppressed, rolled_back, pending
    // The error, or the import note and the warnings: its notices' messages
    // (mitcad#1040).
    QString error;
    // Its level from the model (mitcad#1040): error, warning, info (an
    // import note only), or empty when it has nothing to say.
    QString level;
    // What the importer that made it said (mitcad#170): a fallback, an item
    // that came in partly, a placeholder of a skipped item; also in `error`.
    QString importNote;
    QString component; // C0 for the root
    // The component a new-component operation makes, which its bodies are
    // in (mitcad#2185: the timeline's `made_component`); empty for others.
    QString madeComponent;
    // All the components it makes (the timeline's `made_components`): New
    // Components' one for each selected area (mitcad#7513), whose
    // `madeComponent` is empty.
    QStringList madeComponents;
    // The component its timeline mark is coloured by: the one it makes,
    // else (none, or several) its own.
    const QString& markComponent() const { return madeComponent.isEmpty() ? component : madeComponent; }
    int index = 0;
    // A sketch's degrees of freedom (P9: 0 is fully constrained); -1 when
    // it has no result or is no sketch.
    int dof = -1;
    bool suppressed = false;
    // A sketch's or construction feature's light bulb as the model decides
    // it (mitcad#7: a sketch is hidden while a feature uses it), and whether
    // the user set it (set_feature_visible) or it follows that default.
    bool visible = true;
    bool visibleSet = false;
    // The folder of its component's Sketches or Construction folder a
    // sketch or construction feature is in (mitcad#7754); empty: none.
    QString folder;
    // The sketches it uses (profiles, paths, curves, points), in timeline
    // order: the browser lists it under each (mitcad#177).
    QStringList sketches;
    // The condition it is suppressed under (mitcad#800); empty: none.
    QString suppressedWhen;
    // How many of its warnings Auto Fix can write into its definition
    // (mitcad#1223: the timeline's `auto_fix`); 0: Auto Fix is not offered.
    int autoFix = 0;
    // A thread's fit that would change a named parameter other places use
    // (mitcad#1632: the timeline's `auto_fix_choices`): each
    // {parameter, others}; Auto Fix asks which way first.
    QJsonArray autoFixChoices;
    // How many of a sketch's linked projections Project Again repairs
    // (mitcad#1303: the timeline's `project_again`); 0: not offered.
    int projectAgain = 0;
    // How many earlier sketches a sketch projects, linked (mitcad#4678:
    // the timeline's `sketch_projections`); 0: Project Sketch Again is
    // not offered.
    int sketchProjections = 0;
    // A Reference Faces' or Reference Edges' link to its sources
    // (mitcad#3200: the timeline's `source_link`): "linked" or "detached";
    // empty for another feature.
    QString sourceLink;
    // The places its notices name (mitcad#1327: the faces of a fillet's
    // corner that folds, its farthest point), painted in the view while
    // the pointer is over the feature's notice; empty for none.
    QJsonArray places;
    // Its warning acknowledged by the user (mitcad#1935: the timeline's
    // `acknowledged`): still `warning` in status and level, but shown as
    // ok (not yellow, not in the badge's count) while it reads the same.
    bool acknowledged = false;
    // A curve feature (mitcad#5358: the timeline's `curve_feature`, the
    // model's FeatureDef::curve_feature): makesCurve() follows it, so that
    // a curve type of the model is never missed here.
    bool curveFeature = false;
    // A linked point or hole of a mount whose holes are out of date
    // (mitcad#4374, the build_mounts query): the mounted component's uid
    // and the model's message; empty for any other feature. The timeline
    // marks it as a warning and its menu offers Bring the Holes Along.
    QString staleMountComponent;
    QString staleMount;
    // Its direct references to other components' geometry (mitcad#3288):
    // the Browser marks its rows and the used features' rows.
    QVector<GeometryLink> geometryLinks;
    // Where a sketch of a component was made, saved with the design
    // (mitcad#4478: the timeline's `place`, the model's set_sketch_place):
    // an occurrence path; empty when none is kept.
    QString place;
    // An Infill Zones feature's body and its zones' densities in percent
    // (mitcad#6068: the timeline's `infill_zones`): the Browser lists it
    // under the body; empty for any other feature.
    QString infillBody;
    QVector<double> infillDensities;
    // The occurrence of an entry of the timeline that is no feature
    // (mitcad#6671, timelineItems()): a component made or copied there;
    // empty for a feature.
    QString entryOccurrence;
    bool isEntry() const { return !entryOccurrence.isEmpty(); }

    // Whether it has something to tell as information: an import note, or
    // infos of a feature that built (mitcad#1106: a fillet built 0.1 %
    // smaller than asked), its level `info`.
    bool noted() const { return !importNote.isEmpty() || level == QStringLiteral("info"); }

    bool isSketch() const { return type == QStringLiteral("sketch"); }
    // A 3D sketch (mitcad#1524): a sketch of its own kind, edited with
    // the sketch3d commands. The Browser's Sketches folder, light bulbs,
    // Edit Sketch and the view's sketch display take both kinds; what
    // only a planar sketch has (profiles, Redefine Sketch Plane, Project
    // Again, DXF export) asks isSketch().
    bool isSpatialSketch() const { return type == QStringLiteral("spatial_sketch"); }
    bool isAnySketch() const { return isSketch() || isSpatialSketch(); }
    // A feature whose output is a 3D curve that paths, Project and the view
    // take: an Intersection Curve (mitcad#1405), a Helix Curve
    // (mitcad#1777), an Isoparametric Curve (mitcad#2522), a Blend Curve
    // (mitcad#3116), a Reference Edges (mitcad#3200), a 3D Equation
    // Curve (mitcad#3222), a Curve on Face or an Offset Curve (mitcad#3532,
    // mitcad#5358), a Composite Curve (mitcad#3866), a Curve Through
    // Points (mitcad#4130) or a Silhouette Curve (mitcad#7003). The types for the places that have only a type;
    // the model's FeatureDef::CURVE_FEATURE_TYPES are the list, and its
    // test the_application_lists_every_curve_feature_type reads this one.
    static bool makesCurve(const QString& featureType) {
      return featureType == QStringLiteral("intersection_curve") || featureType == QStringLiteral("helix_curve") ||
             featureType == QStringLiteral("isoparametric_curve") || featureType == QStringLiteral("blend_curve") ||
             featureType == QStringLiteral("reference_edges") || featureType == QStringLiteral("equation_curve") ||
             featureType == QStringLiteral("curve_on_face") || featureType == QStringLiteral("offset_curve") ||
             featureType == QStringLiteral("composite_curve") || featureType == QStringLiteral("curve_through_points") ||
             featureType == QStringLiteral("silhouette_curve");
    }
    // A curve feature: the model's mark (the timeline's `curve_feature`),
    // or its type.
    bool makesCurve() const { return curveFeature || makesCurve(type); }
    // Construction planes, axes and points, the curve features
    // (mitcad#1405, mitcad#1777) and coordinate systems (mitcad#1775): the
    // Browser's Construction folder, their light bulbs.
    bool isConstruction() const {
      return type.startsWith(QStringLiteral("construction_")) || makesCurve() ||
             type == QStringLiteral("coordinate_system");
    }
    // Joints, as-built joints, joint origins and rigid groups (mitcad#55):
    // the browser's Joints folder.
    bool isJoint() const {
      return type == QStringLiteral("joint") || type == QStringLiteral("as_built_joint") ||
             type == QStringLiteral("joint_origin") || type == QStringLiteral("rigid_group") ||
             type == QStringLiteral("constraint_set");
    }
    // Motion links (mitcad#466): the browser's Motion Links folder.
    bool isMotionLink() const { return type == QStringLiteral("motion_link"); }
    // The name as the Browser, the timeline and the cards show it
    // (mitcad#7050): a mount frame's joint origin ("mount:end_a") by the
    // frame's name in words ("End A", mountOriginWords), any other as it
    // is. Commands, a rename and the logs take `name`.
    static QString shownName(const QString& featureType, const QString& name);
    QString shownName() const { return shownName(type, name); }
    // "End A: the face is gone": the name and what it has to say, for a
    // tooltip, a menu and the message band.
    QString noticeLine() const { return QStringLiteral("%1: %2").arg(shownName(), error); }
    // Evaluated without an error (perhaps with warnings).
    bool succeeded() const { return status == QStringLiteral("ok") || status == QStringLiteral("warning"); }
    // Built with a warning the user has not acknowledged (mitcad#1935):
    // yellow, counted in the warnings badge.
    bool warned() const { return status == QStringLiteral("warning") && !acknowledged; }
    // Built with a warning the user acknowledged (mitcad#1935).
    bool warningAcknowledged() const { return status == QStringLiteral("warning") && acknowledged; }
    // The status as rows and cells paint it: an acknowledged warning as
    // `ok` (mitcad#1935).
    QString shownStatus() const { return warningAcknowledged() ? QStringLiteral("ok") : status; }
    // Its level for the UI (mitcad#1040): Error, Warning, Information, or
    // Hint when it has nothing to say.
    NoticeLevel noticeLevel() const { return noticeLevelFromModel(level, NoticeLevel::Hint); }
    // Before the marker and not suppressed: its result exists.
    bool isActive() const { return succeeded() || status == QStringLiteral("error"); }
  };
  struct Occurrence {
    QString uid;
    QString name;      // Component1:1
    QString path;      // occurrence uids from the root, "O1/O4"
    QString component; // C1
    bool grounded = false;
    bool visible = true;
    bool transparent = false; // drawn see-through with its contents (mitcad#1093)
    // Its component's joints move in its parent's solve, for it alone
    // (mitcad#1793).
    bool flexible = false;
    // A linked tree presents this envelope for this occurrence alone.
    double envelope = 0;
    QString envelopeBody;
    // Where it places its component in the design: 4 rows of 4 numbers.
    QJsonArray world;
    QVector<Occurrence> children;
    // The condition it is shown under (mitcad#800); empty: none.
    QString visibleWhen;
    // The folder of its parent's occurrences the Browser lists it in
    // (mitcad#2103); empty: none.
    QString folder;
    // Machined by cuts made in an assembly (mitcad#2131): what the row and
    // the selection card say of it; empty when it is not.
    QString machinedNote;
    // A copy a pattern of components made (mitcad#3657): the pattern's
    // uid, for Release from Pattern; empty for any other occurrence.
    QString pattern;
    // Its Assembly Pose for this session (mitcad#3494, the tree's
    // `assembly_pose`): on, posed (a pose is kept for it) and joined
    // (joints, constraints or a rigid group hold it). Off, not posed and
    // not joined when the model leaves it out.
    bool assemblyPoseOn = false;
    bool posed = false;
    bool joined = false;
  };
  struct Component {
    QString uid;
    QString name;
    // The text formula its name follows (mitcad#3861, the `components`
    // query's `name_formula`), empty for a literal name, and why the name
    // is not its value now (translated; empty: it is).
    QString nameFormula;
    QString nameProblem;
    QStringList bodies; // at the marker
    // The order given to its folders (mitcad#8211, the `components` query's
    // `folder_order`), by list: "components", "bodies", "sketches",
    // "construction"; the folders it does not name come after them.
    QHash<QString, QStringList> folderOrder;
    bool linked = false;
    // Inserted from a library (its record, mitcad#64): it may have options
    // of its own (Edit Options…, mitcad#810).
    bool library = false;
    // It has options to change, which its Edit Options card shows as
    // fields (mitcad#2865, the `components` query's `has_options`): the
    // gear on its Browser row.
    bool hasOptions = false;
    // Features of its source failed while others of its bodies are here
    // (mitcad#7658, the `components` query's `source_failures`): the
    // feature that warns of them, the source's name and each failed
    // feature with its reason. Empty for any other component.
    QString failedSourceFeature;
    QString failedSource;
    QStringList sourceFailures;
    // A linked design shown by its envelope (mitcad#1271): its detail size
    // in mm; 0 when shown in full.
    double envelope = 0;
    // The link's path as the design saves it (mitcad#1416); empty when not
    // linked.
    QString link;
    // Where the name of a component linked from a design file is from
    // (mitcad#7917, the `components` query's `name_from`): "source" (it
    // follows its design's), "own" (given in this design) or "unknown"
    // (linked before that was recorded); empty for any other component.
    QString nameFrom;
    // A design linked with its components, joints and grounding, read only.
    bool linkTree = false;
    // A component of such a design: the linked component it is part of
    // (read only like it); empty for any other component.
    QString linkedIn;
    // Such a design linked in a configuration row or with options of its
    // own (mitcad#2695, the `components` query's `link_options`): the row
    // it starts from (empty: the design's default row), the row its values
    // match (empty: none) and why it cannot be made (empty: it can); and
    // whether its rows are the only combinations (`closed`: else they are
    // presets, mitcad#2691).
    bool linkOptions = false;
    QString linkConfig;
    QString linkRow;
    bool linkClosed = false;
    QString linkError;
    // Inserted with options whose source keeps values per occurrence
    // (mitcad#2691, the `components` query's `per_occurrence`): those
    // values as texts by parameter, sorted by name; empty for
    // any other component.
    QVector<QPair<QString, QString>> perOccurrence;
    // A component with variants (the same source and values but for those
    // kept per occurrence; the query's `variants`), which the Browser shows
    // as one entry: the family's first component and the entry's name;
    // empty without variants.
    QString variantsOf;
    QString variantsName;
    // The empty component an import made for a referenced file it did not
    // find: the file's path as saved (mitcad#2658, Locate Missing File…);
    // empty for any other component.
    QString missingFile;
    // The file its link names is not there (mitcad#7826): where it is
    // expected, absolute; empty: it is there, or not linked. Put in by the
    // window (MainWindow::markMissingLinks), not read from the model's
    // `components`.
    QString missingLinkFile;
    // The file it is linked from is another design than the one it shows
    // (mitcad#8096): that file, absolute; empty: it is up to date, or not
    // linked. For a component inside a linked design that links the file
    // itself, `changedLinkIn` is that linked design's component here. Put in
    // by the window too (MainWindow::markChangedLinks).
    QString changedLinkFile;
    QString changedLinkIn;
    // The milestone of its linked design whose content it shows
    // (mitcad#8118), also once the file has moved on; empty: none. Put in by
    // the window too.
    QString milestone;
    // A circuit board linked from its .kicad_pcb file (the `components`
    // query's `board`, mitcad#2847): Board Options… changes how it is read.
    bool board = false;
    // The palette colour chosen for it in the Browser (mitcad#3134, the
    // `components` query's `color`): 0 to 7, -1 for the automatic one
    // (ComponentColors.hpp).
    int color = -1;
    // Its design policy (mitcad#4042, the `components` query's `policy`):
    // whether the answer had one, its preset ("hybrid", "part",
    // "assembly"; empty for settings that are no preset) and the settings
    // it does not allow, by their keys in the model's order.
    bool policyKnown = false;
    QString policyPreset;
    QStringList policyOff;
    // How its components move (mitcad#5279, the policy's `movement`):
    // "free", "joints" or "play".
    QString policyMovement = QStringLiteral("free");
  };
  struct Body {
    QString uid;
    QString name;
    // Its name's text formula and why the name is not its value now, as a
    // component's (mitcad#3861).
    QString nameFormula;
    QString nameProblem;
    QString component;
    bool visible = true;
    bool transparent = false; // drawn see-through (mitcad#1093)
    bool mesh = false; // triangles without surfaces (mitcad#399)
    // A wing that only shows where its structure is (mitcad#7196, the
    // `bodies` query's `reference`).
    bool reference = false;
    // What it is made of (mitcad#4534, the `bodies` query's `kind`):
    // "solid", "sheet" (a surface body: faces and no solid), "mesh" or
    // "empty"; empty when the model did not say.
    QString kind;
    // Its Browser icon by its kind (mitcad#4534): `surface-body` for a
    // surface body, `mesh-body` for a mesh body, else the solid's `body`.
    bool isSurface() const { return kind == QStringLiteral("sheet"); }
    bool isMesh() const { return mesh || kind == QStringLiteral("mesh"); }
    QString icon() const {
      return isMesh() ? QStringLiteral("mesh-body")
                      : (isSurface() ? QStringLiteral("surface-body") : QStringLiteral("body"));
    }
    // The folder of its component's Bodies folder it is listed in
    // (mitcad#1802: an imported design's); empty: the Bodies folder itself.
    QString folder;
    // The last feature before the marker that made or changed it (the
    // `bodies` query's `last_feature`, mitcad#1704); empty when unknown.
    QString lastFeature;
    // The face that lies on the print bed (mitcad#731): its name as
    // assigned (empty: none), the faces it finds at the marker, and why it
    // cannot lie on the bed when it cannot.
    QString printBedFace;
    QStringList printBedFaces;
    QString printBedError;
    // Its print orientation when it is a direction, not a face
    // (mitcad#2910): down onto the bed in the body's own coordinates, three
    // numbers (empty: none or a face); printBedError says why it cannot be
    // used, as for a face.
    QVector<double> printDown;
    // The depth of its print appearance's relief, mm (mitcad#6169, the
    // `bodies` query's `print_appearance`): its own or the one it takes from
    // the body it was made from; 0 for none.
    double printDepth = 0.0;
    // A grain direction of its own (mitcad#4366, the `bodies` query's
    // `grain_own`): its wood textures run along a chosen direction.
    bool ownGrain = false;
    // Bindings (mitcad#800): the expressions its appearance, material and
    // visibility follow (empty: none), its faces' ({face: expression}),
    // and why one gives no value.
    QString appearanceExpr;
    QString materialExpr;
    QString visibleWhen;
    QJsonObject faceAppearanceExprs;
    QStringList warnings;
    bool bound() const {
      return !appearanceExpr.isEmpty() || !materialExpr.isEmpty() || !visibleWhen.isEmpty() ||
             !faceAppearanceExprs.isEmpty();
    }
  };

  QVector<Feature> features; // in timeline order
  // The features' places in `features` by uid, for feature(): the browser
  // and the view look up a feature per row, body and profile, which a
  // search through the timeline made quadratic in a large design (an
  // imported building's thousands of features, mitcad#833).
  QHash<QString, qsizetype> featureIndex;
  int marker = 0;
  // Timeline groups (P9): a name and its features, a run in timeline order;
  // `folded`: shown folded when the timeline first shows it (mitcad#5579: a
  // BUILD frame along sketch lines).
  struct Group {
    QString name;
    QStringList features;
    bool folded = false;
  };
  QVector<Group> groups;
  // When components were made and copied, where no feature says so
  // (mitcad#6671: the timeline's `entries`), in timeline order: the
  // operation (`new_component`, `paste`, `paste_new`, ...), the occurrence
  // it placed with its name as the Browser shows it, its component and the
  // one it is placed in, and how many features are before it. They lie
  // between the features and count as none: `marker` and a feature's
  // `index` are feature counts.
  struct TimelineEntry {
    QString occurrence;
    QString kind;
    QString name;
    QString component;
    QString parent;
    int position = 0;
    bool beforeMarker = true;
    // Its uid among the timeline's items: "entry:O5".
    QString uid() const { return QStringLiteral("entry:") + occurrence; }
    // The operation and the name: "Paste Bolt:2".
    QString title() const;
  };
  QVector<TimelineEntry> timelineEntries;
  // An entry by its uid as an item, or null.
  const TimelineEntry* timelineEntry(const QString& uid) const;
  // What the timeline shows, in order: the features and, between them, the
  // entries as items of their own (Feature::isEntry; `component` the one
  // the occurrence is placed in, `madeComponent` its own).
  QVector<Feature> timelineItems() const;
  // The marker among those items, and an item's index (-1: none).
  int markerPlace() const;
  int timelineIndex(const QString& uid) const;
  // The uid of the item right before the marker; empty at the start.
  QString itemBeforeMarker() const;
  // A place among the items as commands take it: the features before it
  // and, of the `there` entries between those and the next feature, how
  // many are before it.
  struct TimelinePlace {
    int position = 0;
    int entries = 0;
    int there = 0;
  };
  TimelinePlace timelinePlace(int place) const;
  // The same for a feature moved to an index among the items.
  TimelinePlace reorderPlace(const QString& uid, int index) const;
  QVector<Component> components; // the root first
  QString activeComponent = QStringLiteral("C0");
  // The preset the design is by its root's policy and structure
  // (mitcad#3547: the `components` query's `design_preset`, the Browser
  // Root's icon): hybrid, assembly, part, or "" for a custom layout.
  QString designPreset;
  QVector<Occurrence> occurrences; // placed in the root
  QHash<QString, Body> bodies;
  QString lengthUnit = QStringLiteral("mm");
  // The formats each save writes besides the design (mitcad#7241): "step",
  // "stl", "3mf".
  QStringList exportOnSave;
  // How the design shows lengths (mitcad#3252).
  LengthDisplay lengthDisplay = LengthDisplay::Decimal;
  // The decimal places sketch lengths are shown with in `lengthUnit`, and
  // in each length unit by its symbol (mitcad#3401: the Units dialog's
  // Sketch length decimal places; 4 for a unit without a choice).
  int sketchLengthDecimals = 4;
  QHash<QString, int> sketchLengthDecimalsByUnit;
  // How sketch readouts show lengths and angles (mitcad#3618: the places
  // above with the trailing-zero choice, the angles' places and theirs),
  // and the `units` answer they were read from.
  sketch::SketchNumberStyles sketchNumbers;
  QJsonObject units;
  // Shown sketches and construction features, by uid: the model's `visible`
  // (what the user set, else a sketch while no feature uses it and
  // construction geometry always).
  QHash<QString, bool> featureShown;
  // The document's named views (U5): the `named_views` query's entries.
  QJsonArray namedViews;
  // Analyses kept in the document (mitcad#41): the `analyses` query's
  // entries (name, type, visible, the definition, and the section's plane
  // at the marker or why it cannot be found).
  QJsonArray analyses;
  // Joints between occurrences (mitcad#55): the `joints` query's answer
  // (joints, rigid groups, degrees of freedom per component).
  QJsonObject joints;
  // Sheet-metal bodies (mitcad#210): the `sheet_bodies` query's entries
  // (body, rules and their name and values, Flat Pattern state).
  QJsonArray sheets;
  // Boards that a Bend Board bent: the `board_states` query's entries
  // (body, shape, last switch between flat and bent).
  QJsonArray boardStates;
  // Motion studies and contact sets (mitcad#454): the `motion_studies` and
  // `contact_sets` queries' entries.
  QJsonArray motionStudies;
  QJsonArray contactSets;
  // Saved Positions of the assembly (mitcad#3705, the Browser's Positions
  // folder): the `assembly_positions` query's `positions` (id, name,
  // joints, parameters, users), in the order they were captured.
  QJsonArray assemblyPositions;
  // Measurement objects (mitcad#649): the `measurements` query's entries
  // (name, kind, colour, light bulb, picks, and their value and drawing at
  // the marker or why they cannot be measured there).
  QJsonArray measurements;
  // The Notebook (mitcad#8137): the `notebook` query's pages, folders,
  // places, files, component_todos and hidden_pins (BrowserNotebook.hpp).
  QJsonObject notebook;
  // A measurement by name, or an empty object.
  QJsonObject measurement(const QString& name) const;
  // Drawings kept in the design (mitcad#707): the `drawings` query's
  // entries (drawing, name, component, sheets), and those of a component.
  QJsonArray drawings;
  QJsonArray drawingsOf(const QString& component) const;
  // Exploded views (mitcad#2113): the `explode_views` query's entries
  // (name, component, component_name, seconds, steps), those of a
  // component, and one by name (an empty object when none).
  QJsonArray explodeViews;
  QJsonArray explodeViewsOf(const QString& component) const;
  QJsonObject explodeView(const QString& name) const;
  // Image references (mitcad#782): the `image_references` query's entries
  // (settings, pixels, size, digest, and the corners at the marker or why
  // the plane is not there), and one by name (an empty object when none).
  QJsonArray imageReferences;
  QJsonObject imageReference(const QString& name) const;
  // Sketch blocks (mitcad#2110): the `sketch_blocks` query's blocks (name,
  // instances, outline).
  QJsonArray sketchBlocks;
  // Selection sets (mitcad#2192): the `selection_sets` query's sets (name,
  // members: each with its kind, reference, occurrence path, live name,
  // feature type, `exists` and `active`), in the order they were added.
  QJsonArray selectionSets;
  // Point clouds (mitcad#2240): the `point_clouds` query's clouds (name,
  // visible, occurrence, placement, file, count, bounds), in the order
  // they were inserted.
  QJsonArray pointClouds;
  // Decals (mitcad#2244): the `decals` query's entries (settings, pixels,
  // digest, and the face's kind, corners and grid at the marker or why
  // the face is not there), and one by name (an empty object when none).
  QJsonArray decals;
  QJsonObject decal(const QString& name) const;
  // Construction sets (mitcad#2514): the `construction_sets` query's sets
  // (name, component, component_name, active, members: each with its
  // kind, `feature` or `body`, live name, type, `exists` and `active`), in
  // the order they were added; those of a component; the set an item of a
  // component is in (its `feature` or `body` uid; empty when none); the
  // active set's name (empty when none).
  QJsonArray constructionSets;
  QJsonArray constructionSetsOf(const QString& component) const;
  QString constructionSetOf(const QString& component, const QString& item) const;
  QString activeConstructionSet() const;
  // CAM (mitcad#1013): the `cam_setups` query's setups (each with its
  // operations and their states, its work frame) and the design's
  // machines; empty when the design has none. A setup's `visible` is its
  // eye (its toolpaths in the view), kept in the design. A setup and an
  // operation by id (an empty object when none; `setup` gives the
  // operation's setup).
  QJsonArray camSetups;
  QJsonArray camMachines;
  // Mounted components whose holes are out of date (mitcad#4374, the
  // build_mounts query: a later step moved the component): the component's
  // uid, the model's message in words. Their rows are marked and their
  // menu offers Bring the Holes Along.
  QHash<QString, QString> staleMounts;
  // The design's Build mounts as the build_mounts query lists them
  // (mitcad#4578): the timeline shows each as one cell standing for what
  // it made (its joint, `adds`, `hardware`), with its list of them.
  QJsonArray buildMounts;
  // The design's own purchased items (mitcad#5005): the `purchased_items`
  // query's items (designation, quantity and length as written, supplier,
  // part number, product page, `value` and `error`), in the order added;
  // the Browser's Purchased Items folder.
  QJsonArray purchasedItems;
  // Their linked points and holes (mitcad#4374): the feature's uid, the
  // mounted component's.
  QHash<QString, QString> staleMountFeatures;
  // The design's tools whose machine's crib has other values (Tool
  // Library…'s "crib changed"), by machine id: set by the window, which
  // reads the crib files only when the design's machines change or a
  // library window closes, not on every edit.
  QHash<QString, QList<int>> camCribChanged;
  QJsonObject camSetup(int id) const;
  // Simulation studies (mitcad#1335): the `simulation_studies` query's
  // studies (their file form with `body_names`), and what keeps each one
  // from being solved (`simulation_check`'s problems, by the study's
  // name; none: ready). A study by name (an empty object when none).
  // Without those that this run cannot open (`available` false,
  // mitcad#7998), which stay in the design: `unavailableStudies`, each with
  // its `name` and `why`.
  QJsonArray simulationStudies;
  QJsonArray unavailableStudies;
  QHash<QString, QStringList> simulationProblems;
  // What the check says besides the problems (`simulation_check`'s notes,
  // mitcad#3896: a support or load on a body placed more than once
  // applies in each placement), by the study's name; not a problem.
  QHash<QString, QStringList> simulationNotes;
  QJsonObject simulationStudy(const QString& name) const;
  bool studyUnavailable(const QString& name) const;
  QJsonObject camOperation(int id, QJsonObject* setup = nullptr) const;
  // Saved in the document (P9): the root's Origin folder shown, and what
  // the view is isolated to (bodies and occurrences; none: everything).
  bool originShown = false;
  Selection isolation;
  // Isolate as the view decides it (MainWindow::isIsolated; mitcad#1700):
  // whether `isolation` shows a body of an occurrence ("" the root's), and
  // whether it shows anything of an occurrence (the occurrence lies in an
  // isolated one, or holds an isolated body or occurrence). Both are true
  // while nothing is isolated.
  static bool isolationShows(const Selection& isolation, const QString& body, const QString& occurrence);
  static bool isolationReaches(const Selection& isolation, const QString& occurrence);
  // Whether `occurrence` (a path, "O1/O4") is itself an item of the
  // isolation, not only reached through a parent, a child or a body
  // (mitcad#3243: its Browser row's isolated marker). False for the root.
  static bool isolationTargets(const Selection& isolation, const QString& occurrence);
  // Whether the body `body` (its uid) in `occurrence` ("" the root's) is
  // itself an item of the isolation, by its exact uid and occurrence path
  // (mitcad#3604: its Browser row's isolated marker): not a body shown only
  // because its occurrence or one around it is isolated, nor the same body
  // in another placement.
  static bool isolationTargetsBody(const Selection& isolation, const QString& body, const QString& occurrence);
  // Saved in the document too (mitcad#3244, the `document` query's
  // display.unselectable): the bodies (kind Body, owner the body's uid) and
  // sketches (kind Sketch, owner the sketch's uid) whose Selectable is off,
  // each in the occurrence that places it (empty for the root's): the view
  // does not pick their geometry there. Whether `owner` (a body's or a
  // sketch's uid) is one of them at `occurrence`.
  // A component row's Selectable (mitcad#3292) adds a whole occurrence:
  // kind Component, no owner, its path as the occurrence; all it places is
  // left out, the occurrences inside it too.
  Selection unselectable;
  static bool unselectableHas(const Selection& unselectable, const QString& owner, const QString& occurrence);
  // Whether the occurrence (a path, not the root) is one left out whole.
  static bool unselectableOccurrence(const Selection& unselectable, const QString& occurrence);
  // Whether anything the occurrence (a path, not the root) places is left
  // out by an entry (mitcad#5140): its own entry, a body's or a sketch's in
  // it, or any entry of an occurrence inside it. A component's Selectable
  // is checked only while this is false.
  static bool unselectableInside(const Selection& unselectable, const QString& occurrence);
  // The Browser's marker slots before every Classic eye (mitcad#3243,
  // mitcad#3244, mitcad#3604): 0 while nothing is isolated or unselectable,
  // 1 while anything is, 2 while an item of the isolation (a body in its
  // occurrence, or an occurrence) is also unselectable, so that its row
  // shows both markers and the eyes stay in line.
  static int markerSlots(const Selection& isolation, const Selection& unselectable);
  // View › Show of the whole design (mitcad#1287): the kinds shown, from the
  // `document` query's display.show (everything while it has none). The
  // light bulbs (featureShown, originShown) stay as they are.
  bool showOrigins = true;
  bool showConstruction = true;
  bool showSketches = true;
  // View › Show's finer kinds (mitcad#5530): the kinds the whole design
  // hides, by their keys (origins, planes, axes, points, curves,
  // planar_sketches, sketches_3d, surface_bodies, mesh_bodies, joints,
  // annotations), and those hidden in an occurrence and everything below
  // it, by its path (display.scoped). showConstruction and showSketches
  // are true while every kind of their group is shown in the whole design.
  QSet<QString> hiddenKinds;
  QHash<QString, QSet<QString>> scopedKinds;
  // The keys of a group's kinds (construction, sketches), or the kind
  // itself.
  static QStringList viewKinds(const QString& kind);
  // Whether View › Show shows a kind (a key, a group while any of its kinds
  // is) at an occurrence path (empty: the root's items): neither the whole
  // design nor an occurrence on the path hides it.
  bool kindShownAt(const QString& kind, const QString& occurrence = QString()) const;
  // Whether an occurrence above `occurrence` or the whole design hides the
  // kind (a group: all its kinds): showing it in the occurrence itself
  // brings nothing back.
  bool kindHiddenAbove(const QString& kind, const QString& occurrence) const;
  // The key of View › Show's kind of a feature (planes, axes, points,
  // curves, planar_sketches, sketches_3d, origins for a joint origin);
  // empty for the others.
  static QString viewKindOf(const Feature& feature);
  // The design's Display States (mitcad#5530): the `display_states`
  // query's entries, in the order saved.
  QJsonArray displayStates;
  // The eyes of each component's Bodies, Sketches and Construction folders
  // (mitcad#1771) and of the root's Annotations folder (mitcad#2041):
  // display state the design keeps (the model's set_folder_visible, the
  // `document` query's display.folders). A hidden folder leaves out
  // everything in it, the items' own light bulbs as they are; the model
  // leaves a hidden Bodies folder's bodies out of the `instances` query
  // itself, the application leaves a hidden Annotations folder's
  // annotations out of the view (annotationsShown).
  // Origins (mitcad#3997): a component's origin and joint origins (a
  // library component's mount frames), hidden for it alone.
  // Joints (mitcad#4351): a component's Joints folder, the one hidden until
  // its eye shows it; shown, it draws every joint of the component.
  enum class Folder { Bodies, Sketches, Construction, Annotations, Origins, Joints };
  // The folders hidden, by component uid; a component with none hidden has
  // no entry. Not the Joints folders, which jointFolders holds.
  QHash<QString, QVector<Folder>> hiddenFolders;
  // The components whose Joints folder is shown by its eye (mitcad#4351).
  QSet<QString> jointFolders;
  // Whether a component's folder is shown by its eye.
  bool folderShown(const QString& component, Folder folder) const {
    if (folder == Folder::Joints) {
      return jointFolders.contains(component);
    }
    return !hiddenFolders.value(component).contains(folder);
  }
  // The model's name of a folder: bodies, sketches, construction,
  // annotations, origins, joints.
  static QString folderKey(Folder folder);
  // Whether the root's Annotations folder is shown by its eye (mitcad#2041):
  // hidden, the view draws none of the design's annotations and none can be
  // picked there, their own light bulbs as they are.
  // View › Show's Annotations hides them too (mitcad#5530).
  bool annotationsShown() const {
    return folderShown(QStringLiteral("C0"), Folder::Annotations) &&
           !hiddenKinds.contains(QStringLiteral("annotations"));
  }
  // Show Dimensions of a sketch's row (mitcad#1772): the planar sketches
  // whose dimensions the view draws while they are shown and not edited
  // (the `document` query's display.sketch_dimensions; display state the
  // design keeps, the model's set_sketch_dimensions_shown).
  QStringList sketchDimensions;
  bool sketchDimensionsShown(const QString& sketch) const { return sketchDimensions.contains(sketch); }
  // The joints and as-built joints whose own eyes draw their frames in the
  // view (mitcad#4351; the `document` query's display.joints, the model's
  // set_joint_shown).
  QSet<QString> shownJoints;
  // Whether a feature's row has the eye that draws its frames: a joint or
  // an as-built joint (the model's has_joint_eye).
  static bool hasJointEye(const Feature& feature) {
    return feature.type == QStringLiteral("joint") || feature.type == QStringLiteral("as_built_joint");
  }
  // Whether the view draws a joint's frames: its own eye on or its
  // component's Joints folder shown (the model's joint_drawn); never while
  // View › Show hides Joints in the whole design (mitcad#5530).
  bool jointDrawn(const Feature& feature) const {
    return hasJointEye(feature) && !hiddenKinds.contains(QStringLiteral("joints")) &&
           (shownJoints.contains(feature.uid) || folderShown(feature.component, Folder::Joints));
  }
  // The occurrences whose Origin folder's eye is on (mitcad#6001; the
  // `document` query's display.occurrence_origins, the model's
  // set_occurrence_origin_visible), by path ("O1/O4"): their component's
  // origin drawn pale where they place it while it is not active
  // (component_origin::drawnByEye decides with the other gates).
  QSet<QString> occurrenceOrigins;
  // Whether View › Show hides a feature's kind: a sketch, construction
  // geometry or a joint origin; or its component's Sketches or
  // Construction folder is hidden by its eye (mitcad#1771).
  bool kindHidden(const Feature& feature) const;
  // Whether View › Show hides the feature of this uid (false for none).
  bool kindHidden(const QString& feature) const;
  // As kindHidden, and View › Show's kinds hidden in an occurrence on the
  // path where the view draws or lists the feature (mitcad#5530).
  bool kindHidden(const Feature& feature, const QString& occurrence) const;
  // A sketch or a construction feature the view draws: its light bulb on,
  // its kind shown and its component placed.
  bool isDrawn(const QString& feature) const {
    return isShown(feature) && !kindHidden(feature) && isPlaced(feature);
  }
  // The Center of Mass marker (mitcad#1094): the `center_of_mass` query's
  // answer while the design has one (its `marker` with the light bulb;
  // `error` when the query failed), else empty. Read only while there is
  // a marker (view/CenterOfMass.hpp reads it).
  QJsonObject centerOfMass;
  // The values of the parameters that Show When conditions use
  // (mitcad#863), by name, as an expression writes them ('No', 12.5 mm):
  // the light bulbs' tooltips of conditioned rows. Read only while a body
  // or an occurrence has a condition.
  QHash<QString, QString> conditionValues;
  // The parameters a condition names, with their values ("Holes is 'No'"),
  // in the order it names them; those not in conditionValues left out.
  QStringList conditionParts(const QString& condition) const;
  // The answers the snapshot was made from: equal keys, equal snapshots.
  QByteArray key;
  // What of them the Timeline shows (mitcad#7018): the features without
  // their light bulbs, the entries, groups and marker, the components'
  // names and colors, which occurrences there are, what each joint joins
  // and the mounts. Equal keys, the same cells: a moved component or a
  // light bulb changes `key` alone. Empty in a snapshot not read.
  QByteArray timelineKey;

  // What some of those queries answered, by name (`components`, `bodies`,
  // `joints`, `sheet_bodies`), and `instances`, which the view asks next:
  // for the refresh that takes the snapshot (MainWindow::refreshScene,
  // mitcad#7018), which moves them out. The bodies with their last
  // features, one member more than the plain query's.
  QHash<QString, QJsonValue> answers;

  static DocumentSnapshot read(const CommandContext& model);

  const Feature* feature(const QString& uid) const;
  const Component* component(const QString& uid) const;
  // Component::folderOrder's folders of the list `kind`; empty when they
  // were never reordered.
  QStringList folderOrderOf(const QString& component, const QString& kind) const;
  // A component's features and the Infill Zones of a body (mitcad#6068),
  // in timeline order (mitcad#7018).
  QVector<const Feature*> featuresOf(const QString& component) const;
  QVector<const Feature*> infillsOf(const QString& body) const;
  // How often the tables of the lookups were made since the program
  // started, for the unit tests: once per snapshot read.
  static int lookupsMade();
  QString componentName(const QString& uid) const;
  // The first occurrence of a component ("" for the root), depth first:
  // the first one shown (with every occurrence above it), else the first.
  QString firstOccurrence(const QString& component) const;
  // Whether the design places the component of a feature or a body (its uid;
  // true for the root's and for an unknown one). One whose placements Remove
  // Component ended (mitcad#8216) is in no occurrence: firstOccurrence is
  // empty for it as for the root, and nothing of it is drawn, picked or
  // highlighted.
  bool isPlaced(const QString& owner) const;
  // The path from the root to an occurrence ("O1/O4" for O4), depth first;
  // empty when it is not placed.
  QString occurrencePath(const QString& occurrence) const;
  // The same in the branch of the occurrence path `place` (mitcad#7598): of
  // the places of an occurrence whose parent is placed several times, the
  // one whose parent is `place` or the closest above it, else the first.
  QString occurrencePathNear(const QString& occurrence, const QString& place) const;
  // Whether an occurrence path and every occurrence above it are shown.
  bool isOccurrenceShown(const QString& path) const;
  // The component an occurrence path leads to (the root's for ""), or
  // empty when the path leads nowhere.
  QString occurrenceComponent(const QString& path) const;
  bool isShown(const QString& feature) const { return featureShown.value(feature, false); }
  // Failed features before the marker.
  QVector<const Feature*> failures() const;
  // Features with warnings that did not fail (mitcad#170): those that built
  // with warnings and those an importer left a note on (a fallback's base
  // feature, an item that came in partly, a placeholder of a skipped item).
  // Not those whose warning the user acknowledged (mitcad#1935).
  QVector<const Feature*> warnings() const;
  // Features whose warning the user acknowledged (mitcad#1935): not
  // yellow, not counted in the warnings badge; its menu lists them dimmed.
  QVector<const Feature*> acknowledgedWarnings() const;
  // The analysis shown (one at a time), or an empty object.
  QJsonObject shownAnalysis() const;
  // An analysis by name, or an empty object.
  QJsonObject analysis(const QString& name) const;
  // A joint or as-built joint as the `joints` query has it, a constraint
  // set as one of the kind "constraint" (mitcad#148), or an empty object.
  QJsonObject joint(const QString& uid) const;
  // The degrees of freedom of a component with joints (the `joints`
  // query's `dof` entry), or an empty object.
  QJsonObject jointDof(const QString& component) const;
  // The degrees of freedom of an occurrence placed in a component with
  // joints (what it can do with the others held), or -1.
  int occurrenceDof(const QString& uid) const;
  // A sheet-metal body's entry of `sheets`, or an empty object.
  QJsonObject sheet(const QString& body) const;
  // The shape a board that a Bend Board bent has now, "flat" or "bent";
  // empty for every other body.
  QString boardShape(const QString& body) const;
  // A motion study or a contact set by name (mitcad#454), or an empty
  // object.
  QJsonObject motionStudy(const QString& name) const;
  QJsonObject contactSet(const QString& name) const;
  // The bodies at the marker each feature made or was the last to change
  // (mitcad#2427: the History list's eye of a feature row), by feature
  // uid: a body under the feature its uid names (`F4` of `F4.b0`, the one
  // that made it) and under its `lastFeature` when that is another one;
  // each list in the bodies' uid order.
  QHash<QString, QStringList> bodiesByFeature() const;

private:
  // The tables component(), featuresOf(), joint(), jointDof(),
  // occurrenceDof() and occurrencePath() look things up in, made once for
  // the lists they were made from (mitcad#7018): read() makes them, and a
  // snapshot whose lists were changed since (a test's) makes them again.
  // Never changed once made, so copies of a snapshot share them.
  struct Lookups;
  const Lookups& lookups() const;
  mutable std::shared_ptr<const Lookups> m_lookups;
};

// The icon (app/icons) of a feature type in the timeline and the browser.
QString featureIcon(const QString& type);

// The bodies at the marker with their volumes, by uid (the `bodies` query
// with volumes), and the log lines of what changed since (UI tests read
// "Body Body1 (F2.b0): volume a -> b mm3", "New body", "Removed body");
// only with MITCAD_LOG_VOLUMES (framework/Diagnostics.hpp), else empty.
QJsonObject bodyVolumes(const CommandContext& model);
void logVolumeChanges(const CommandContext& model, const QJsonObject& before);

// A component's name as the user sees it (mitcad#1475): the root
// component's default name, the model's "Root", in the interface's
// language; every other name as the model has it.
QString shownComponentName(const QString& uid, const QString& name);

} // namespace mitcad
