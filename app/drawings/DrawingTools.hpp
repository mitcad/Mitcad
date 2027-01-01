// SPDX-License-Identifier: MIT
#pragma once

// The tools of a drawing's sheet (mitcad#707, app/COMMANDS.md "Drawings"):
// declarative definitions as the feature commands have them. Each tool says
// what the sheet waits for (a click, a line, a circle, a drag out of a
// view, picks of model edges on a view), the hint the sheet shows
// meanwhile, and its options (drop-downs, check boxes, texts) that the
// workspace's panel shows; `command` turns the picks and the options into
// the model's command (core/model-api/src/reference/drawing-views.md, "Drawings in the
// design" and "Annotations on drawing views"). Plain Qt Core: app.unit
// tests it.

#include <optional>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QList>
#include <QPair>
#include <QPointF>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::drawings {

// What the sheet waits for while a tool is active.
enum class SheetPick {
  None,      // the selection: views and annotations are picked and dragged
  Point,     // a click on the sheet (a base view's middle, a text note's place)
  OutOfView, // a drag out of a view, or a click beside the view picked before (a projected view)
  Line,      // two clicks on a view (a section line, a break's two sides)
  Circle,    // a click on a view and a second at the radius (a detail)
  Picks,     // clicks on a view's edges, circles and corners (the model finds what each picks)
  ViewThenPlace, // a click on a view, then where what it makes goes (a table)
  Segment,   // two clicks anywhere on the sheet (a line drawn outside the model, mitcad#729)
  ArcPoints, // three clicks anywhere: an arc's centre, start and end (mitcad#729)
  Polygon,   // the corners of a closed boundary, the first on a view, closed by a click on the first again
             // (a local section's, mitcad#3519)
  CirclePoints, // two clicks anywhere: a circle's centre, then a point on it (mitcad#4685)
  Corners,      // two clicks anywhere: a rectangle's opposite corners, its sides along the sheet (mitcad#4685)
  EdgeThenPlace, // a click on a straight edge of a view, then where what it makes goes along the line
                 // square to the edge (an auxiliary view, mitcad#5184)
  Annotation,     // a click on an annotation of the sheet, whose id is the pick (an inspection balloon, mitcad#6963)
  InspectionItem, // a click on an inspection balloon, a fiducial or a row of an inspection table, whose item's
                  // number is the pick (mitcad#6963)
};

// Whether a tool's clicks draw outside the model, anywhere on the sheet,
// each snapping on a view to a point (Line, Arc, Circle and Rectangle,
// mitcad#729, mitcad#4685).
bool drawsOutside(SheetPick pick);

// How near the first corner of a Polygon pick a click closes it, pixels.
constexpr double kPolygonClose = 8.0;

// An option of a tool's panel. `Icons` is a choice shown as a grid of
// icon buttons, one checked, each choice's icon `choiceIcon` (a weld
// symbol's basic symbol, mitcad#2350).
struct ToolOption {
  enum class Kind { Choice, Check, Text, Icons };
  QString id;
  QString label;
  Kind kind = Kind::Choice;
  QList<QPair<QString, QString>> choices; // (value, label)
  QString defaultValue;                   // a check box's "true" or "false"
};

// The icon (app/icons) of an `Icons` option's choice: "weld-fillet" for
// "fillet", "weld-flare-v" for "flare_v", "weld-none" for "none".
QString choiceIcon(const ToolOption& option, const QString& value);

// What the sheet gave a tool: the view it was used on (0: none), the
// points (sheet millimetres) and a circle's radius on the sheet. A tool
// that places its view after its line or circle (`DrawingToolDef::place`)
// has that click last: a section's third point, a detail's second. An
// annotation's tool gets the model's picks the workspace found for its
// clicks (`drawing_pick`), in order, and its placing click as its point.
// A base view along the 3D view's Current View gets the camera from the
// workspace (`{"toward_eye", "up"}`, the model's form). `subject` is
// unused by the tools since mitcad#725 (a base view's Shows option says
// what it shows) and kept for the order of the brace initialisers. Model
// Items (mitcad#1406), which picks nothing, gets the ids of the views
// selected on the sheet as `picks` (none: all the sheet's). `clicks`:
// where each of the picks was clicked on the sheet (mm), in their order
// (mitcad#4109: a leader's arrow goes to the outline of a round face seen
// from the side that was clicked, `picked_at`).
struct ToolPicks {
  int view = 0;
  QVector<QPointF> points;
  double radius = 0.0;
  QJsonObject subject;
  QJsonArray picks;
  QJsonObject camera;
  QVector<QPointF> clicks;
};

// A click on a view that snapped to a point of the model (mitcad#3323):
// the view, the snapped point on the sheet (mm) and the model's pick of it
// (an edge's end, a straight edge's middle, a circle's center).
struct SnappedPoint {
  int view = 0;
  QPointF at;
  QJsonObject pick;
};

// A Line's, an Arc's, a Circle's or a Rectangle's command drawn in a view
// with what its points refer to (mitcad#3323, mitcad#4685): each point of
// the command at a click that snapped to a point of the model on that view
// keeps its pick (`refs`, one per point of `points`, null for the others; a
// Circle's point on it twice, as its start and its end). The command as it
// was when none did, or when it is drawn on the sheet.
QJsonObject withPointRefs(QJsonObject command, const ToolPicks& picks, const QVector<SnappedPoint>& snapped);

// An annotation's tool that picks until a click finds nothing (a baseline
// or chain of dimensions): its pickCount.
constexpr int kOpenPicks = -1;
// An annotation's tool whose picks choose what it makes (the Dimension
// tool's Type Auto, mitcad#1272): its pickCount. One circle, arc or
// straight edge is placed at once (a click on another edge, circle or
// corner while it is placed picks that too); a corner waits for a second
// pick; two picks are placed.
constexpr int kAutoPicks = -2;

struct DrawingToolDef {
  QString id;      // "drawing.section_view"
  QString name;    // "Section View"
  QString icon;    // app/icons
  QString tooltip; // one short line
  SheetPick pick = SheetPick::None;
  QString hint; // what the sheet waits for, shown over it
  QVector<ToolOption> options;
  // The model's command for the picks and the options; empty when the
  // picks are not enough yet.
  QJsonObject (*command)(const QString& drawing, int sheet, const ToolPicks& picks,
                         const QHash<QString, QString>& options) = nullptr;
  // After its line, circle or picks, one more click where the view or
  // the annotation goes, with this hint meanwhile.
  bool place = false;
  QString placeHint;
  // An annotation's tool (SheetPick::Picks): how many picks it takes with
  // these options (kOpenPicks: until a click picks nothing, which places
  // them), and the model's annotation type its clicks pick for (the
  // `drawing_pick` query's `type`).
  int (*pickCount)(const QHash<QString, QString>& options) = nullptr;
  QString (*annotationType)(const QHash<QString, QString>& options) = nullptr;
  // On the bar as its icon alone (the annotations' tools), its name in its
  // tooltip.
  bool iconOnly = false;
  // Its button is kept apart from the buttons beside it, on the ribbon
  // (CommandDef::spacedApart) and on the drawing's own bar (mitcad#6154:
  // Cancel Sketch beside Finish Sketch).
  bool spacedApart = false;
};

// The tools: Base View, Flat Pattern View (mitcad#2446: a base view of a
// sheet-metal body's Flat Pattern), Projected View, Auxiliary View
// (mitcad#5184: square to a straight edge clicked on a view), Section View,
// Detail View, Break;
// then the annotations' tools: Dimension, Ordinate, Baseline, Model Items
// (mitcad#1406: no picks; the sketch dimensions and the model's
// annotations switched on for the selected views, or all the sheet's, by
// its panel's Apply), Center Mark, Centerline, Line, Arc, Center Pattern,
// Edge Extension (mitcad#729), Text, Note, Hole Callout (mitcad#2054),
// Datum Label, Feature Control Frame, Surface Finish; then the tables' (mitcad#707 phase 3): Hole Table, Parts List,
// Balloon; then Weld Symbol and Propose Welds (mitcad#2350: a weld symbol
// on an edge, its symbols chosen from icons first; weld symbols proposed
// for the BUILD joints of the members clicked on a view, placed by a
// click beside them); then Edge Break Symbol (mitcad#3793: ISO 13715's
// requirement on an edge or a corner, placed as a weld symbol's reference
// line). The bar shows them by their groups (`toolGroup`).
//
// Line and Arc (mitcad#729) draw outside the model, on the sheet or in the
// view under their first click (their Drawn option), which they then move,
// scale and turn with; Text does too (on the sheet unless chosen). Their
// clicks on a view snap to its edges' ends, straight edges' middles and
// circles' and arcs' centres (mitcad#1272), else onto a centre line near
// them (a round face's axis seen from the side, a centre mark's line;
// mitcad#1362); so do Section View's and Break's clicks, a section's
// second near none of them to 0°, 45°, 90° or a multiple from its first
// (snapLineAngle). Shift, or Alt where the desktop leaves it to MitCad:
// as clicked.
//
// Dimension's Type is Auto unless chosen (mitcad#1272): its picks choose
// the model's `"type": "dimension"` (a diameter, a radius, an edge's
// length, an angle, or a distance whose placing click chooses horizontal,
// vertical or aligned); Linear, Aligned, Angle, Radius and Diameter
// override it.
const QVector<DrawingToolDef>& drawingTools();
const DrawingToolDef* drawingTool(const QString& id);

// Whether an annotation of this type (the `drawing` query's) takes an
// inspection balloon (mitcad#6963): not a line, an arc or a hatch, nor an
// inspection item itself.
bool takesInspectionBalloon(const QString& type);
// The edit that types a cell of an inspection item (its balloon's id) in
// the tables' column of this key; an empty text clears it.
QJsonObject inspectionCellEdit(const QString& drawing, int balloon, const QString& column, const QString& text);
// An inspection table's edit: its `own_columns` or its `sign_off`.
QJsonObject inspectionTableEdit(const QString& drawing, int annotation, const QJsonObject& edit);
// A table's `columns` in this order, whatever their keys hold.
QJsonObject tableColumnsEdit(const QString& drawing, int annotation, const QStringList& columns);
// The names of the columns typed with commas between them, each once.
QJsonArray inspectionColumnNames(const QString& typed);

// The groups of the bar, in its order, each under its caption
// (`toolGroupName`, mitcad#725): Create (the views' tools), Geometry
// (Center Mark, Centerline, Line, Arc, Center Pattern, Edge Extension;
// mitcad#729), Dimensions (Dimension, Ordinate, Baseline, Model Items),
// Text (Text, Note), Symbols (Datum Label, Feature Control Frame, Surface
// Finish, Weld Symbol, Propose Welds, Edge Break Symbol), Tables (Hole Table, Parts List,
// Balloon); the bar's Export
// group comes after them.
constexpr int kToolGroups = 6;
int toolGroup(const DrawingToolDef& tool);
QString toolGroupName(int group);
// The group's name as the window's ribbon has it (mitcad#1008: the
// DRAWING tab's groups), "CREATE" … "TABLES"; empty past the last.
QString toolGroupId(int group);

// The command search's other words for a tool (mitcad#725): "leader" for
// Note, "chain" for Baseline, "datum identifier" for Datum Label,
// "surface texture" for Surface Finish, "break view" for Break, "bom" for
// Parts List, "sketch" for Line and Arc, "bolt circle" for Center Pattern,
// "virtual sharp" for Edge Extension (mitcad#729), flatPatternKeywords for
// Flat Pattern View (mitcad#2446); besides "drawing" and "sheet", which
// every tool has.
QStringList toolKeywords(const QString& id);

// What a sheet tool types on the command line while the Model tab is
// shown (mitcad#5346): the drafting command first, then the inputs after
// it (an empty one is Enter). Line, Arc, Circle, Rectangle, Hatch, Text
// and Note draw into the model space as line, arc, circle, rectangle,
// hatch, text and mleader do; Dimension is Linear (dim_linear) asking for
// the object to dimension, as the sheet's Dimension picks an edge;
// Ordinate and Baseline are dim_ordinate and dim_baseline. Empty for a
// tool that works on a sheet only (the views, the tables, the symbols,
// …), which the Model tab disables.
QStringList modelSpaceInputs(const QString& id);

// What a base view shows (mitcad#725): its Shows list for a drawing of
// `component` ("C0" the root's), named `name` (the design's or the
// component's name), from the `components` query (its occurrence tree)
// and the `bodies` query: first the whole component ("design"), then each
// occurrence in it ("occurrence:O2/O5", a path from the component, named
// by its names "Arm:1/Pin:2"), then each body of its own ("body:F2.b0", by
// its name), then the Flat Patterns of its sheet-metal bodies and of those
// in its occurrences (`sheetBodies`, the `sheet_bodies` query;
// flatPatternChoices). (value, label) pairs.
QList<QPair<QString, QString>> subjectChoices(const QString& component, const QString& name,
                                              const QJsonObject& components, const QJsonArray& bodies,
                                              const QJsonArray& sheetBodies = {});
// A body's Flat Pattern as the Shows list and the view panel name it
// (mitcad#2280): "Plate Flat Pattern".
QString flatPatternLabel(const QString& body);
// The Flat Patterns alone of a drawing of `component` (mitcad#2446: Flat
// Pattern View's Shows list, and whether it is enabled): one per sheet-metal
// body of the component's own (`sheetBodies`, the `sheet_bodies` query), in
// the `bodies` query's order, as subjectChoices lists them last
// ("flat:F3.b0", "Plate Flat Pattern"); then one per sheet-metal body in the
// occurrences under it at any depth (mitcad#7661, `components`, the
// `components` query), at the first occurrence that shows it, by that
// occurrence's paths of uids and of names ("flat:F5.b0@O2/O5",
// "Frame:1/Bracket:1/Plate Flat Pattern"), in the occurrence tree's order.
QList<QPair<QString, QString>> flatPatternChoices(const QString& component, const QJsonObject& components,
                                                  const QJsonArray& bodies, const QJsonArray& sheetBodies);
// The names along an occurrence's path of uids from a drawing's component
// ("O2/O5": "Frame:1/Bracket:1"), empty for a path that is not there.
QString occurrenceNames(const QString& component, const QJsonObject& components, const QString& path);
// The index of the first Flat Pattern in a Shows list (mitcad#2446: Base
// View's list has a separator before them), -1 when it has none.
int firstFlatPattern(const QList<QPair<QString, QString>>& choices);
// The model's command placing a Flat Pattern's view (mitcad#2446: Flat
// Pattern View's click, and Create Drawing of Flat Pattern): a base view of
// the Flat Pattern `choice` ("flat:F3.b0", "flat:F5.b0@O2/O5") with its bend
// notes on or off, at `scale` ("fit" or empty: the model fits it to the
// sheet), its middle at `at` (sheet mm; null: the model's place, the sheet's
// middle), flipped (seen from the other side of the body's Seen From,
// mitcad#4781) when `flipped`. Empty when `choice` is no Flat Pattern.
QJsonObject flatPatternView(const QString& drawing, int sheet, const QString& choice, const QString& scale,
                            bool bendNotes, const QPointF* at, bool flipped = false);
// The command search's other words of the Flat Pattern's drawing commands
// (mitcad#2446: Flat Pattern View, Create Drawing of Flat Pattern): "flat",
// "unfold", "blank", "development", "sheet metal".
QStringList flatPatternKeywords();
// A Shows choice as the model's `subject`; empty for the whole component
// (the model's default). A "selection:" choice (selectionSubject) is its
// subject as JSON.
QJsonObject subjectOf(const QString& choice);
// A view's `subject` as its Shows choice; empty when no choice is it
// (several bodies, or a body where an occurrence places it).
QString subjectChoice(const QJsonObject& subject);
// Orient In's choices (mitcad#3661): a base view of a single component or
// subassembly in its own origin and axes ("component"), or in the
// assembly's ("assembly").
QList<QPair<QString, QString>> frameChoices();
// A base view's Orientation along one of the design's named views
// (mitcad#4361): the choice "named:<name>" (no fixed direction's id has a
// colon), listed by name after Current View. `namedViewOf` gives the
// name of such a choice, empty for any other.
QString namedViewChoice(const QString& name);
QString namedViewOf(const QString& choice);
// The named views of the `named_views` query as Orientation's choices, in
// its order.
QList<QPair<QString, QString>> namedViewChoices(const QJsonArray& namedViews);
// The camera a base view takes from a named view (mitcad#4361), in the
// form of Current View's (`{"toward_eye", "up"}`, unit vectors): toward
// the eye is eye − target, up its `up` square to it. Its target, height
// and perspective are not used: a drawing view is orthographic. Empty
// when the named view is not in the list or gives no direction (eye at
// the target, up along the direction).
QJsonObject namedViewCamera(const QJsonObject& namedView);
QJsonObject namedViewCamera(const QJsonArray& namedViews, const QString& name);

// A row of a base view's Shows list in its panel (mitcad#1293): an
// occurrence of the drawing's component (`body` empty) or a body where an
// occurrence places it. `occurrence` is the path of uids from the
// component ("O2/O5"; empty for the component's own bodies), `depth` the
// row's level in the list (0 at the top).
struct SubjectRow {
  QString label;
  QString body;
  QString occurrence;
  int depth = 0;
};
// The rows of a drawing of `component` ("C0" the root's), from the
// `components` and `bodies` queries, depth first: the component's own
// bodies, then each occurrence with its bodies and its occurrences.
QVector<SubjectRow> subjectRows(const QString& component, const QJsonObject& components, const QJsonArray& bodies);
// Whether a view's `subject` shows `body` where the occurrence path
// `occurrence` places it.
bool subjectShows(const QJsonObject& subject, const QString& body, const QString& occurrence);
// Chosen bodies, each a (body, occurrence path) pair, as the model's
// `subject` (`bodies`; no `occurrence` for the component's own bodies).
QJsonObject chosenSubject(const QVector<QPair<QString, QString>>& chosen);
// The rows of a drawing of `component` ("C0" or empty: the root) that a
// Display State shows (mitcad#5547), each "body@occurrence" with the
// occurrence path as subjectRows gives it (from the component; empty for
// its own bodies): `state` the `instances` query's answer with
// `display_state`, `all` its answer with `hidden` (which says where the
// component is placed: its first placement, as the model's drawing takes
// it). The paths in either answer as "O1/O4" or as a list of uids.
QSet<QString> displayStateRows(const QString& component, const QJsonArray& state, const QJsonArray& all);

// What a drawing made from the selection shows (mitcad#2399: File › Create
// Drawing with bodies or occurrences selected): its first Base View's
// Shows choice, the choice's label in the Shows list, the model's
// `subject` and what it shows in words, for the drawing's name. Empty
// (`choice` empty) when nothing of the selection is in the design.
struct SelectionSubject {
  // One occurrence: "occurrence:O1/O4"; one body of the root's own:
  // "body:F2.b0"; anything else: "selection:" and the subject as compact
  // JSON (subjectOf reads it back).
  QString choice;
  // As the Shows list names it: "Arm:1/Pin:2", "Base", "The Selection
  // (3 bodies)".
  QString label;
  QJsonObject subject;
  // "Pin:2", "Base", "Base and Pin:2", "Base and 2 More".
  QString shows;
  // How many bodies a "selection:" choice records (0 for the others).
  int bodies = 0;
  bool isEmpty() const { return choice.isEmpty(); }
};
// The root's drawing of selected items, each a (body, occurrence path)
// pair in the order they were selected: a body with the path that places
// it (empty for the root's own), an occurrence with an empty body and its
// path from the root. `components` and `allBodies` are the `components`
// and `bodies` queries. One occurrence or one body of the root's own is
// its Shows choice as listed; several items, or a body an occurrence
// places, are the bodies they hold (an occurrence's bodies and its
// occurrences' ones) as one `bodies` subject, each once, in the Shows
// list's order. Items not in the design are left out.
SelectionSubject selectionSubject(const QVector<QPair<QString, QString>>& items, const QJsonObject& components,
                                  const QJsonArray& allBodies);
// A drawing's default name for what it shows (SelectionSubject::shows):
// "Pin:2 Drawing", or "Pin:2 Drawing 2" (3, …) when a drawing in `taken`
// has that name already.
QString drawingNameFor(const QString& shows, const QStringList& taken);

// An option's value: the chosen one (`options`: the tool's own, by option
// id), else its default.
QString optionValue(const DrawingToolDef& tool, const QHash<QString, QString>& options, const QString& id);

// The Dimension tool's Type Tangent Near or Tangent Far (mitcad#5674),
// also Re-attach's: the tangent side its round pick takes against the
// other pick ("near", "far"); empty for every other Type.
QString dimensionTangentSide(const QString& type);

// The side a pick of a circle, an arc or a round face keeps (mitcad#7829:
// `tangent`, "near" or "far"), whose contact point follows the
// dimension's direction; empty for any other pick.
QString pickSide(const QJsonValue& pick);

// Whether `picks` has `pick`, a round picked with a side or without one
// being the same one (mitcad#7829): a dimension of it to itself measures
// nothing.
bool hasPick(const QJsonArray& picks, const QJsonValue& pick);

// The option that carries Horizontal or Vertical ("horizontal",
// "vertical") from the Dimension tool's right-click menu to its command
// (mitcad#7829), for the dimension under way.
inline constexpr char kPlacingAxisOption[] = "placing_axis";

// The standard scales the panels offer (ISO 5455), largest first, with
// "auto" (Its Parent's: the parent's, twice it for a detail) first; with
// `fit`, "fit" (Fit the Sheet, a base view's) in its place; with
// `imperial` (a sheet in inches or feet, mitcad#5022) the architectural
// scales after the ratios (architecturalScaleChoices). `sheet`, the sheet's
// scale as it writes it ("1:2"), adds "sheet" (The Sheet's (1:2),
// mitcad#6965) second; empty where the view cannot take it.
QList<QPair<QString, QString>> scaleChoices(bool fit = false, bool imperial = false, const QString& sheet = QString());

// A Scale list's words for a view that follows the sheet's scale
// (mitcad#6965): "The Sheet's (1:2)"; empty for an empty scale.
QString sheetScaleLabel(const QString& sheet);

// A ratio a:b of two positive numbers typed into a scale field
// (mitcad#1169): "2:3", "1:1.5", "1 : 2,5" (a decimal point or comma, as
// the app's number fields take them). Its value (a / b), with `normalized`
// the ratio as the model takes it ("1:2.5"); an architectural scale
// (mitcad#5022, architecturalScale) as its ratio, `normalized` as the model
// writes it; nothing for anything else.
std::optional<double> scaleRatio(const QString& text, QString* normalized = nullptr);
// What a scale field's text chooses: one of its choices ((value, label)
// pairs) by its label or value, case aside, as the choice's value; else a
// ratio (scaleRatio), normalized; nothing for anything else.
std::optional<QString> scaleEntry(const QString& text, const QList<QPair<QString, QString>>& choices);

// The sides a projected view can be on, as the model names them, with
// their labels.
QList<QPair<QString, QString>> sideChoices();

// A view's properties as the selection's panel edits them: the
// edit_drawing_view command for one changed field ("scale", "hidden_lines",
// "tangent_edges", "shaded", "label", "direction", "aligned", "side",
// "letter", "hatch", "flip", "radius" (sheet mm), "center" ("x y", sheet
// mm), "subject" (the model's JSON as text), "center_marks",
// "retrieved_dimensions", "model_annotations" (mitcad#1406), "rotation"
// (degrees counter-clockwise, mitcad#729)) of view `view`, whose style is `style` now (a style is
// changed as a whole); empty for a value the field cannot take.
QJsonObject viewEdit(const QString& drawing, int view, const QString& field, const QString& value,
                     const QJsonObject& style);

// An annotation's properties as its panel edits them: the
// edit_drawing_annotation command for one changed field ("along",
// "prefix", "before", "after" (texts of the value's format; an empty
// prefix is none, "auto" the kind's own), "letter", "text", "process" and
// "finish_text" (a surface finish's, with the finish as it is now:
// `finish`), "height" (a text note's, mm); a table's "columns" (the keys,
// separated by commas), "sort" (empty: its own), "descending", "origin",
// "tags", "levels" and "title" (empty: its own)); empty for a value the
// field cannot take. Since mitcad#729 "height" is every annotation's own
// letters' height (empty: the drawing's again), "pen" a line's or an
// arc's ("width" and "pattern" since mitcad#1447), and "length" an edge extension's reach beyond its edge (mm,
// its `line_offset`; empty: 10). "replace" (mitcad#1292) is a dimension's
// text in place of its value and tolerance (empty: `null`, the measured
// value again). "angle" (45 or 135) and "spacing" (mm) are a hatch's
// (mitcad#3323). "finish_rotation" (mitcad#4170) is a surface finish's turn
// in degrees, sent within its `finish` (empty: Auto, square to its edge).
// "text_width" (paper mm; empty: as wide as its text) and "text_align"
// ("left", "center", "right"; empty: Auto) are a note's (mitcad#8119).
QJsonObject annotationEdit(const QString& drawing, int annotation, const QString& field, const QString& value,
                           const QJsonObject& finish = QJsonObject());
// The least and the most a note's width is made, paper mm (the model's
// MIN_NOTE_WIDTH and MAX_NOTE_WIDTH, mitcad#8119).
inline constexpr double kNoteWidthLeast = 5.0;
inline constexpr double kNoteWidthMost = 1500.0;

// A text's Bold, Italic and Underline (mitcad#5430) as the model takes it:
// `{"bold": true, …}`, null when Normal (all off).
QJsonValue textStyleValue(bool bold, bool italic, bool underline);
// A style's words for the log: "bold italic underline", "normal".
QString textStyleWords(const QJsonObject& style);
// The style a Text or a Note tool's Bold, Italic and Underline options
// give (mitcad#5430), as textStyleValue.
QJsonValue toolTextStyle(const QString& tool, const QHash<QString, QString>& options);
// `edit_drawing_annotation` of a custom table (mitcad#5430) with its
// `custom_table_edit`.
QJsonObject customTableEdit(const QString& drawing, int annotation, const QJsonObject& edit);
// `edit_drawing_annotation` of a page of the Notebook on a sheet
// (mitcad#8137) with its `notebook_page`: another page, section or size.
QJsonObject notebookPageEdit(const QString& drawing, int annotation, const QJsonObject& edit);
// `edit_drawing_annotation` of a Parameter Table (mitcad#8220) with its
// `parameter_table`: other rows or other chosen parameters.
QJsonObject parameterTableEdit(const QString& drawing, int annotation, const QJsonObject& edit);
// What a Parameter Table's Rows offers: the model's keys and their labels.
QList<QPair<QString, QString>> parameterRowChoices();
// The least and the most a side of its frame is made, paper mm (the model's
// PAGE_FRAME_LEAST and PAGE_FRAME_MOST).
inline constexpr double kPageFrameLeast = 10.0;
inline constexpr double kPageFrameMost = 10000.0;

// The angles a Hatch takes, as the model names them (degrees), with their
// labels (mitcad#3323).
QList<QPair<QString, QString>> hatchAngleChoices();

// The drawing's own decimals and letters' height (mitcad#729) and its
// dimensioning standard (mitcad#2047) as the sheet's panel edits them: the
// edit_drawing command for "decimals" ("auto": none, else 0 to 6),
// "text_height" (mm; empty: none) or "standard" ("iso", "asme"), and its
// Drawing Settings (mitcad#3466): "center_pattern" ("auto" or empty: none,
// else a pattern of patternChoices), "center_reach" (-100 to 100 mm) and
// "letter_gap" (0 to 100 mm; empty: none), "sections_along_line" and
// "drag_box" ("true", "false"); its grid (mitcad#4137): "grid" (0.1 to 100
// mm; empty: none) and "snap_grid" ("true", "false"); its Center Dimension
// Text (mitcad#7441): "center_dimension_text" ("true", "false"); its Paper
// Units (mitcad#4580): "paper_units" (mm, cm, m, in, ft, um, mil; empty: the
// sheet's Units); its Length Display and Fraction Precision (mitcad#5022):
// "length_display" (decimal, fractional_inches, feet_inches) and
// "fraction_precision" (2, 4, 8, 16, 32, 64; empty: none, 64); its New
// Dimension Color (mitcad#6704): "dimension_color" (a color's key; empty or
// "auto": none); its Alternate Units (mitcad#8119): "alternate_units" (one of
// dimensionDisplayChoices(false); empty: off); empty for a value the field
// cannot take. Lengths are paper mm: a field in another
// unit converts first (PaperUnits.hpp).
QJsonObject drawingDefaultsEdit(const QString& drawing, const QString& field, const QString& value);

// The fraction precisions a drawing and its dimensions offer (mitcad#5022):
// the denominators of 1/2 to 1/64 inch, coarsest first.
QList<int> fractionPrecisions();
// Their choices as the panels offer them, ("2", "1/2") to ("64", "1/64").
QList<QPair<QString, QString>> fractionPrecisionChoices();
// A drawing's Length Display choices (mitcad#5022), as the model names them,
// with their labels: Decimals, Fractional Inches, Feet and Fractional
// Inches.
QList<QPair<QString, QString>> lengthDisplayChoices();
// A dimension's own Length Display choices (mitcad#5022): "" (Drawing's)
// first when `drawings` is set, then the three displays and the units mm,
// cm, m, in and ft. Its alternate units (`drawings` unset) leave out
// Decimals, which has no unit of its own.
QList<QPair<QString, QString>> dimensionDisplayChoices(bool drawings);

// The architectural scales a view on an inch or foot sheet is offered after
// ISO 5455's ratios (mitcad#5022), as (value, label) pairs: the value as
// the model writes it ("3/4\" = 1'-0\""), the label as typed ("3/4\" = 1'").
QList<QPair<QString, QString>> architecturalScaleChoices();
// An architectural scale typed into a scale field (mitcad#5022): `a" = b'`,
// `a` a whole number, decimal, fraction or mixed number ("5/8", "1 1/2",
// "1-1/2"), `b` a positive number, an inch mark of nothing after it allowed
// ("1'-0\""). Its value (a / 12 b), with `normalized` the scale as the model
// writes it ("5/8\" = 1'-0\""); nothing for anything else.
std::optional<double> architecturalScale(const QString& text, QString* normalized = nullptr);

// The widths and the patterns a line or an arc drawn outside the model
// takes, as the model names them, with their labels (mitcad#1447: two
// choices that combine, one Line pen menu before).
QList<QPair<QString, QString>> widthChoices();
QList<QPair<QString, QString>> patternChoices();

// The annotation's name in the panel and the undo history: "Dimension",
// "Center Mark", "Note", … for the model's type.
QString annotationName(const QString& type);
// As above for the `drawing` query's entry of an annotation of that type: a
// whole arc (`"circle": true`, the Circle tool's, mitcad#4685) is "Circle".
QString annotationName(const QString& type, const QJsonObject& entry);

// The log's lines of the views' projections a drawing command or the
// `drawing` query answered with (its `projections`, mitcad#1033), one per
// view: "Drawing projection of view 1: 1 bodies, 2252.7 ms, projected
// exactly" when the kernel projected them with the exact edges, "…,
// projected from a triangulation" when from a triangulation (the quick
// path, the polygonal style), "…, from the cache" when it did not project
// them.
QStringList projectionLines(const QJsonArray& projections);

// A section's line (mitcad#1362): its second point `to` turned about its
// first `from` onto 0°, 45°, 90° or one of their multiples, its length
// kept, when the line runs within `within` degrees of one (the leaders'
// 4°, mitcad#1294), and that angle (degrees counter-clockwise from the
// sheet's x axis, 0 to 315); nothing when it runs further from all of
// them or the points are one.
struct LineAngleSnap {
  QPointF to;
  double angle = 0.0;
};
constexpr double kLineAngleSnap = 4.0;
std::optional<LineAngleSnap> snapLineAngle(const QPointF& from, const QPointF& to, double within = kLineAngleSnap);
// A Line's second end, or an end of a drawn line dragged (mitcad#5003): as
// snapLineAngle, or turned onto the direction `along` (degrees on the
// sheet: a straight edge the pointer passed over) or square to it,
// whichever lies nearest within `within` degrees; 0°, 45°, 90° and their
// multiples first where they are as near. The angle 0 to 360.
std::optional<LineAngleSnap> snapLineAngleAlong(const QPointF& from, const QPointF& to, std::optional<double> along,
                                                double within = kLineAngleSnap);

// Edit Line in a projected edge's menu (mitcad#1546): a view's own width
// and pattern for the lines of the edge a `drawing_pick` (`"want":
// "edge"`) found (`pick`), of its body, or of its component (`of`:
// "edge", "body", "component").
// The edit_drawing_line command that sets them, or with `reset` takes the
// choice away (the view's own lines again; no width or pattern); empty for
// "component" when the pick lies in no component, or for a pick without
// an edge.
QJsonObject lineStyleEdit(const QString& drawing, int view, const QJsonObject& pick, const QString& of,
                          const QString& width, const QString& pattern, bool reset = false);
// The view's choice for that, from its `lines` in the `drawing` query: its
// width and pattern; none when the view has none.
std::optional<QPair<QString, QString>> lineStyleOf(const QJsonArray& lines, const QJsonObject& pick,
                                                  const QString& of);
// A view's choices in one line of the log: "edge E{…} of F2.b0 thick
// phantom; body F4.b0 in O1 thin chain; occurrence O2 thin dashed", or
// "none"; a choice's color and its lines left out after them ("… thick
// continuous red hidden", mitcad#5933).
QString lineStylesText(const QJsonArray& lines);

// What Edit Line sets with its Color and Show line (mitcad#5933): the
// width and the pattern as above, the color ("auto", the sheet's ink, or a
// drafting color's name) and whether the lines are drawn.
struct LineLook {
  QString width = QStringLiteral("thick");
  QString pattern = QStringLiteral("continuous");
  QString color = QStringLiteral("auto");
  bool shown = true;
};
// The edit_drawing_line command of Edit Line… (mitcad#5933): as
// lineStyleEdit, with `color` and `shown`. With `more` (other edges of the
// view picked with Ctrl+click, each a `drawing_pick` answer's `pick`) and
// `of` "edge": the pick and those in `edges`, one undo step. Empty as
// lineStyleEdit.
QJsonObject lineLookEdit(const QString& drawing, int view, const QJsonObject& pick, const QString& of,
                         const LineLook& look, bool reset = false, const QList<QJsonObject>& more = {});
// The view's choice for that, from its `lines` in the `drawing` query,
// with its color and whether it draws its lines; none when the view has
// none.
std::optional<LineLook> lineLookOf(const QJsonArray& lines, const QJsonObject& pick, const QString& of);
// Whether two `drawing_pick` picks name the same edge: its body, its
// occurrence and its name (mitcad#5933: an edge Ctrl+clicked again leaves
// the picked edges).
bool sameEdgePick(const QJsonObject& a, const QJsonObject& b);
// Hide Edge in a view's menu and Show Edge… in its panel (mitcad#6952): the
// edit_drawing_line command that leaves the edges of `picks` (each a
// `drawing_pick` answer's `pick`, or a hiddenEdges entry's) out of the view,
// or draws them again (`shown`), nothing else of their lines given; several
// at once in one undo step, an edge given twice once. Empty for no edge.
QJsonObject edgesShown(const QString& drawing, int view, const QList<QJsonObject>& picks, bool shown);
// The edges a view (of the `drawing` query, its `hidden_edges`) leaves out
// one by one, each named as Show Edge… lists it: what it is, its size when it
// has one and its body with its component ("Line 40, Body1 (Bracket:1)"),
// with its body, occurrence and edge as a pick names them.
QList<QPair<QString, QJsonObject>> hiddenEdges(const QJsonObject& view);
// The hide_drawing_center_mark command of Hide on an automatic centre mark's
// menu (mitcad#5933): the mark a `drawing_center_mark` query found
// (`mark`: its `body`, `occurrence`, `edge` or `face`); empty for none.
QJsonObject centerMarkHide(const QString& drawing, int view, const QJsonObject& mark);

// Hide Body, Hide Component and Show Hidden in a view's menu (mitcad#6258):
// the edit_drawing_view command that hides (`hide`) or shows again the
// bodies and components `placements` name (each `body` and `occurrence`, as
// the `drawing_body_at` query gives them) in the views `inViews` says
// (`this`, `all`, `others`); empty for no placements.
QJsonObject placementsEdit(const QString& drawing, int view, bool hide, const QJsonArray& placements,
                           const QString& inViews);
// Show All: the view's own hidden bodies and components all shown again.
QJsonObject placementsShowAll(const QString& drawing, int view);
// What a view (of the `drawing` query) hides on its own, each named as Show
// Hidden lists it: a component by its name (`Bracket:1`), a body by its
// name with its component's (`Body1 (Bracket:1)`); those the design has no
// more left out.
QList<QPair<QString, QJsonObject>> hiddenPlacements(const QJsonObject& view);

// Edit Hatching in a section's or a detail's menu (mitcad#3135): the
// edit_drawing_hatch command for the body a `drawing_hatch` query found
// (`found`: its `body` and `occurrence`), or for its component (`of`:
// "body", "component"). `angle`: "auto", "45" or "135"; `spacing`: paper
// mm, 0 for automatic; `sectioned`: "auto", "yes" or "no". What is
// automatic is sent as null (the sheet's own again). With `reset` the
// choice is taken away. Empty for "component" when the body lies in no
// component, or when nothing was found.
QJsonObject hatchEdit(const QString& drawing, int view, const QJsonObject& found, const QString& of,
                      const QString& angle, double spacing, const QString& sectioned, bool reset = false);
// The sheet's choice the dialog starts from: the query's `body_choice`
// or `component_choice` (`of`), as "auto"/"45"/"135", the spacing (0:
// automatic) and "auto"/"yes"/"no".
struct HatchChoiceText {
  QString angle = QStringLiteral("auto");
  double spacing = 0.0;
  QString sectioned = QStringLiteral("auto");
  bool chosen = false;
};
HatchChoiceText hatchChoiceOf(const QJsonObject& found, const QString& of);

// Weld symbols (mitcad#2350). The Weld Symbol tool's options and a
// selected weld symbol's panel name its fields alike: "arrow_symbol" and
// "other_symbol" (a basic symbol as the model names it, "fillet", "v", …,
// or "none"), the arrow side's "size", "measure" ("throat", "leg"), "leg2"
// (a fillet's second leg; its size then measures the first),
// "penetration", "count", "length", "pitch", "contour" and "finish"
// ("none" or the model's names) and "toes_blended", the other side's
// "other_size", the symbol's "all_around", "field", "staggered" ("true",
// "false") and "tail" (text). Numbers are plain numbers (a decimal comma
// taken); empty is none.
//
// The basic symbols as the model names them, with their labels (their
// icons app/icons/weld-*.svg, `choiceIcon`); with `none` first, "none"
// (No Weld).
QList<QPair<QString, QString>> weldSymbolChoices(bool none);
// A weld symbol (the model's `weld`) with one field changed; empty when
// the value is no number where one is wanted, or the field changes a side
// that has no weld. A side's symbol "none" takes its weld away; a count,
// length or pitch given to the arrow side is the other side's too when it
// has none of its own (an intermittent weld on both sides).
QJsonObject weldEdit(const QJsonObject& weld, const QString& field, const QString& value);
// The weld symbol of the Weld Symbol tool's options (each as weldEdit
// takes it, from none); empty when one is no number where one is wanted.
QJsonObject weldOf(const QHash<QString, QString>& options);
// A weld symbol's fields as the panel shows them.
QHash<QString, QString> weldFields(const QJsonObject& weld);

// Edge break symbols (ISO 13715, mitcad#3793). The Edge Break Symbol
// tool's options and a selected symbol's panel name its fields alike:
// "deviation" ("undercut", "passing" or "either", Edge's choices
// `edgeDeviationChoices`), "size" and "second_size" (plain sizes more than
// 0 in the drawing's length unit, a decimal comma taken; empty is none).
// The model keeps signed limits (`edge_break`: `deviation`, `upper`,
// `lower`): a passing's Size is its upper limit, an undercut's its lower
// (negative); with a Second Size the two are a range, the upper limit the
// larger number either way (a passing's larger size over its smaller, an
// undercut's smaller over its larger); Passing or Undercut's Size is the
// passing's and Second Size the undercut's, the same as Size when empty.
QList<QPair<QString, QString>> edgeDeviationChoices();
// The model's `edge_break` of the tool's options; empty when a size is no
// plain number more than 0.
QJsonObject edgeBreakOf(const QHash<QString, QString>& options);
// An edge break symbol's fields as the panel shows them.
QHash<QString, QString> edgeBreakFields(const QJsonObject& edge);
// The symbol with one field changed; empty when the field is unknown or
// the value no size.
QJsonObject edgeBreakEdit(const QJsonObject& edge, const QString& field, const QString& value);

// The same warning more than once (a view's bodies gone from the design,
// one warning each; GitHub mitcad/Mitcad#694: 141 of them) as one, in the
// order the texts first came, with how many times it came.
struct RepeatedText {
  QString text;
  int count = 0;
};
QVector<RepeatedText> repeatedTexts(const QStringList& texts);

// A drawing dimension's Prefix row (mitcad#4356, GitHub
// mitcad/Mitcad#1427): its choices as annotationEdit's "prefix" takes them,
// with their labels: "auto" Auto (the kind's own: Ø for a diameter, R
// for a radius, none for a length), "Ø" and "" None. The row is editable:
// another prefix is typed.
QList<QPair<QString, QString>> annotationPrefixChoices();
// The value of the row's text: a choice's when it is that choice's label,
// else the text typed, trimmed (empty: None, "").
QString annotationPrefixValue(const QString& text, const QList<QPair<QString, QString>>& choices);
// What the row shows of a dimension's `format`: "auto" without a prefix
// of its own (none or null), else its prefix ("" for None).
QString annotationPrefixShown(const QJsonObject& format);

// Hidden and tangent edges per body (mitcad#5158): what a base view's
// Shows row's Hidden and Tangent boxes show for the body `body` placed at
// `occurrence` (a path "O1/O2", empty for the component's own bodies):
// of the view's `body_edges` the closest choice of each (the body's own,
// then its occurrences' from the deepest), else the view's Hidden Edges
// (`viewHidden`) and Tangent Edges (`viewTangent`); `ownHidden` and
// `ownTangent` say a choice decided it.
struct BodyEdgesShown {
  bool hidden = false;
  bool tangent = false;
  bool ownHidden = false;
  bool ownTangent = false;
};
BodyEdgesShown bodyEdgesOf(const QJsonArray& choices, bool viewHidden, bool viewTangent, const QString& body,
                           const QString& occurrence);
// The edit_drawing_body_edges command of a click on a Shows row's Hidden
// (`field` "hidden") or Tangent ("tangent") box: of the body row's body
// and occurrence, or of the occurrence row's occurrence (`body` empty);
// `on` the box checked. With `reset` (Use View Style) the row's choice is
// taken away, `field` and `on` left out. Empty for a row of nothing.
QJsonObject bodyEdgesEdit(const QString& drawing, int view, const QString& body, const QString& occurrence,
                          const QString& field, bool on, bool reset = false);
// Whether Use View Style has anything to clear for a row: a choice of the
// body (where `occurrence` places it), or for an occurrence row (`body`
// empty) one of the occurrence or of anything within it.
bool bodyEdgesChosen(const QJsonArray& choices, const QString& body, const QString& occurrence);

// --- Several selected items' shared rows (mitcad#5471) ---------------------
// The Drawing panel of several selected items (besides Color and Delete)
// shows the rows of the single panels that every selected item takes, by
// the selected views' types (the `drawing` query's view `type`) and the
// selected annotations' types, in the single panels' order. A view's rows
// only when only views are selected: "scale", "rotation" (not a detail's:
// it turns with its parent), "hidden_lines", "tangent_edges", "shaded",
// "center_marks"; a view of a linked drawing takes none. An annotation's
// rows only when only annotations are selected: "prefix" (a linear, radius
// or diameter dimension), "tolerance" (every dimension, all of them angles
// or none), "decimals" (a dimension), "before" and "after" (a dimension or
// a hole callout), "terminator" (a datum), "process", "finish_text" and
// "finish_rotation" (a surface finish), "weld" (a weld symbol's fields),
// "arrows" (a linear, diameter or angle dimension), "height" (whatever
// writes letters) and "center_text" (a linear dimension). None for a selection of views and annotations.
QStringList selectionRows(const QStringList& viewTypes, const QStringList& annotationTypes);
// Whether an item of `type` (a view's when `view`) takes the row `row`.
bool selectionRowTakes(const QString& row, const QString& type, bool view);

// --- Drawing sketches (mitcad#5811) ----------------------------------------
// The parametric sketch of a view being edited on the sheet: its drawing,
// view and id (view 0: none), its name, and the undo depth when it was
// opened (what Finish Sketch merges its steps down to and Cancel takes
// back). Drawing Sketch (drawing.sketch, Geometry) clicks a view: a new
// sketch with the view's lines, circles and arcs projected, opened. While
// one is open, the Sketch tab's tools draw, constrain and dimension it
// (mitcad#5845), and the sketch tools here send `edit_drawing_sketch` with
// their clicks (sheet mm) for what that tab has nothing for (mitcad#6816):
// Line Type (Width and Pattern), Hide, Hatch Fill and Delete Sketch Item;
// Finish Sketch and Cancel Sketch close it. Without one they make nothing
// and say to open a sketch (their commands are disabled).
struct SketchSession {
  QString drawing;
  int view = 0;
  int sketch = 0;
  QString name;
  int enterDepth = 0;
  // The drawing's name, which a command may give instead of its id, and the
  // undo depth after the sketch's last step (mitcad#6820).
  QString drawingName;
  int topDepth = 0;
  // A command (not Undo or Redo) took the undo depth from `before` to
  // `after` while the sketch is open; a Redo did. Undone past the depth the
  // sketch was opened at, or an older edit redone in it: `enterDepth` moves
  // along, so that it stays the depth below the sketch's own steps.
  void stepMade(int before, int after);
  void stepRedone(int before, int after);
  // Whether a model command edits this sketch: `edit_drawing_sketch` of it,
  // or a `sketch.*` command that names it in `drawing_sketch`.
  bool owns(const QJsonObject& command) const;
  // Whether a model command finishes the sketch first (mitcad#6820): one
  // that is not its own and leaves an undo step of its own. Never without
  // an open sketch.
  bool endedBy(const QJsonObject& command) const;
};
// The open sketch the tools' commands are made for: each window has its own
// open sketch (mitcad#6820, DrawingWorkspace::toolCommand), which its
// workspace gives here right before it asks a tool for its command.
const SketchSession& activeSketch();
void setActiveSketch(const SketchSession& session);
// Whether a tool is one of the sketch tools that need an open sketch.
bool isSketchTool(const QString& id);

// What a view of this type can be converted to (mitcad#6966): "base" (a
// projected view), "projected" (a base view of the model, `ofModel`: not of
// a Flat Pattern or the model space) or nothing; and the menu entry's text.
QString viewConversion(const QString& type, bool ofModel);
QString viewConversionName(const QString& to);

} // namespace mitcad::drawings
