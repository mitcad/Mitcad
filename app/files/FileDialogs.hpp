// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>

#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

class QMessageBox;
class QObject;
class QPushButton;
class QWidget;

namespace mitcad {

// The dialogs of the File menu's import and export (U6).

// What Export writes.
struct ExportChoice {
  QString path;
  QString format;     // step, iges, stl, obj, brep, dxf, 3mf, usdz, html (a web page)
  QString schema;     // STEP: ap214, ap242
  QString unit;       // STEP, IGES: mm (the default), cm, m, in, ft
  QString refinement; // STL, OBJ, 3MF, USDZ, web page: low, medium, high
  bool ascii = false; // STL
  bool selectedOnly = false;
  // STL, 3MF without plates (mitcad#3191) and STEP (mitcad#7494): only the
  // bodies the design shows (the model's `visible`), not the hidden ones.
  bool visibleOnly = false;
  // With visibleOnly (mitcad#5547): the Display State whose bodies are
  // written, without applying it (the model's `display_state`); empty: the
  // design's display.
  QString displayState;
  // IGES (mitcad#3540): "sketch" writes the curves of `sketch` as wire
  // geometry, in `unit`; "bodies" (the default) the bodies.
  QString source;
  QString sketch;  // DXF, and IGES of a sketch: the sketch's uid
  QString dxfUnit; // DXF: the file's length unit, the design's unless chosen (mitcad#1408)
  // DXF: also the sketch's construction curves and center lines, on the
  // layer construction (mitcad#1445); off unless chosen, remembered.
  bool dxfConstruction = false;
  // DXF: also the sketch's free-standing points, as POINT entities on the
  // layer POINTS (mitcad#1963: hole marks); on unless unchecked, remembered.
  bool dxfPoints = true;
  // Bodies (mitcad#19): design (where the design shows them, the
  // default) or component (each in its component's coordinates); empty
  // when the design has no occurrences to choose by. "frame" (mitcad#1775):
  // in the frame of the coordinate system `frame` (its uid).
  QString coordinates;
  QString frame;
  // 3MF (mitcad#1679), as Send to Slicer writes the design's print plates
  // (mitcad#1050): `plates` empty writes the bodies; "one_file" every plate
  // in the one file, "file_per_plate" a file per plate beside the path,
  // "plate" the plate `plate` (its id) alone.
  QString plates;
  QString plate;
  // 3MF: the slicer whose print settings go with the bodies (the model's
  // `dialect`: bambu_studio, orcaslicer, qidi_studio, prusaslicer, cura);
  // empty: none.
  QString dialect;
  // 3MF: on the print bed (`on_bed`: each piece on its print bed face,
  // else the automatic orientation's; implied by plates), centred on the
  // plate and dropped onto the bed (`center`, `drop`).
  bool onBed = false;
  bool center = true;
  bool drop = true;
  // STEP AP242 (mitcad#7236): the design's annotations as data and
  // pictures, and the hidden ones too.
  bool annotations = false;
  bool hiddenAnnotations = false;
  // Another kind of file Export… hands over to its own command
  // (mitcad#2628: "view.export_snapshot", "file.export_script",
  // "drawing.export_pdf", …); the other fields are empty then.
  QString other;
};

// What Export offers a 3MF file of (mitcad#1679): the design's print plates
// (id, name; none: no plate row) and the slicer the dialog starts with (the
// design's when it has plates, as Send to Slicer's; empty: none).
struct ExportPlates {
  QVector<QPair<QString, QString>> plates;
  QString dialect;
};

// The dialects Export offers for a 3MF file, as the model's `dialect`
// takes them; the first, empty, is none.
QStringList exportDialects();
// The plates mode Export starts with (mitcad#1679): none without plates,
// else every plate in one file, or a file per plate for a slicer that keeps
// one plate (Cura).
QString exportStartPlates(bool hasPlates, const QString& dialect);

// Export: the file type, the bodies (all, the visible or the selected ones),
// the unit of a STEP or IGES file (millimetres unless chosen otherwise,
// P11), the mesh refinement or the sketch, and the file. `stem`: the file
// proposed, without its extension (the folder and the name); the type's
// extension is added. The type, the refinement, the STL format and the DXF
// file's "Include construction geometry" (mitcad#1445) start as the last
// export chose them (mitcad#1164, settings `export/*`); a sketch's
// DXF does not replace the type remembered for the bodies. `selectedBodies`:
// how many bodies the selection stands for; `sketches`: (uid, name);
// `sketch` the one to offer first, which starts the dialog as DXF (a sketch
// edited or selected); `occurrences`: the design places bodies by
// occurrences, so that the bodies' coordinates can be chosen;
// `designUnit`: the design's length unit, a DXF file's first (mitcad#1408).
// A 3MF file (mitcad#1679) offers the design's print plates of `plates`
// (all in one file, a file per plate, one plate, or the bodies without
// plates), the slicer, On the print bed, Center on plate and Drop to bed.
// `frames` (uid, name): the design's coordinate systems, which Coordinates
// offers beside the design's and the components' (mitcad#1775).
// `others` (command id, type's text): the other kinds of file Export…
// offers after the model's types (mitcad#2628: a snapshot of the view, the
// timeline as a script, the open drawing's formats); chosen, the dialog
// ends with ExportChoice::other and the command asks the rest. `startOther`:
// the one to start with (the open drawing's PDF), else the usual type.
// `visibleBodies` (mitcad#3191): how many bodies the design shows; an STL
// file, a 3MF file without plates and a STEP file (mitcad#7494) offer
// Visible bodies (n) beside All bodies. When nothing selected supplies
// bodies, STL and 3MF start with it, STEP with All bodies; with none shown
// the dialog says so instead of exporting the hidden ones.
// `displayStates` (mitcad#5547): the design's Display States, each with how
// many bodies it shows; with Visible bodies a Display State row offers
// them (ExportChoice::displayState, the model's `display_state`), and a
// state that shows none is said, not exported.
// `annotations` (mitcad#7236): how many annotations the design shows and
// hides; a STEP file then offers Include annotations, on for AP242 and
// not available for AP214.
struct ExportAnnotations {
  int shown = 0;
  int hidden = 0;
};
std::optional<ExportChoice> askExport(QWidget* parent, const QString& stem, int selectedBodies, int visibleBodies,
                                      const QVector<QPair<QString, QString>>& sketches,
                                      const QString& sketch, bool occurrences, const QString& designUnit,
                                      const ExportPlates& plates = {},
                                      const QVector<QPair<QString, QString>>& frames = {},
                                      const QVector<QPair<QString, QString>>& others = {},
                                      const QString& startOther = QString(),
                                      const QVector<QPair<QString, int>>& displayStates = {},
                                      const ExportAnnotations& annotations = {});

// What the model's `export` takes of a STEP, STL or 3MF file's choices
// beside the path, the format, the bodies and the colors.
QJsonObject exportOptions(const ExportChoice& choice);
// Export on Save (mitcad#7241): the options a format starts with there, as
// the export dialog remembers them; and Options…, the export dialog's rows
// of a STEP, STL or 3MF file alone (no file, no bodies, no file per plate),
// starting from `options` and answering them as exportOptions does, nothing
// remembered for the next export; none when cancelled.
QJsonObject exportStartOptions(const QString& format);
std::optional<QJsonObject> askExportOptions(QWidget* parent, const QString& format, const QJsonObject& options,
                                            bool occurrences, const ExportPlates& plates,
                                            const QVector<QPair<QString, QString>>& frames);

bool confirmExportOverwrite(QWidget* parent, const QStringList& files);

// The type Export starts with (mitcad#1164): an index into its list of
// types (STEP AP214, STEP AP242, IGES, STL, OBJ, BRep, DXF, 3MF, USDZ, web
// page). `remembered`: the type the bodies were last exported as ("step",
// "step-ap242", "3mf", …; empty or unknown: STEP AP214); with `sketch` (a
// sketch edited or selected) DXF, which only holds sketches; a remembered
// DXF only while the design has `sketches`.
int exportStartType(const QString& remembered, bool sketch, bool sketches);
// The settings key of a type index ("step", "step-ap242", "3mf", …).
QString exportTypeKey(int index);

// Insert DXF: the plane of the new sketch (`planes`: value, label; none:
// into the edited sketch), the unit of a drawing that names none, and
// (P9) where it goes, by its origin, lower left corner or centre, and
// which of its layers. `info`: the model's `dxf_info` of the file.
struct DxfChoice {
  QString plane;
  QString unit;
  double x = 0.0; // mm: the sketch point the drawing's origin goes to
  double y = 0.0;
  QStringList layers; // empty: all
  // Insert SVG (mitcad#473): x, y are where the drawing's lower left
  // corner goes; the scale, and stroked paths as bands of their width.
  double scale = 1.0;
  bool strokeOutline = false;
  // Insert DXF's One sketch per layer (mitcad#5748): a new sketch for each
  // of `layers`, which then names every checked layer, also when all are.
  bool perLayer = false;
};
std::optional<DxfChoice> askDxfInsert(QWidget* parent, const QString& file,
                                      const QVector<QPair<QString, QString>>& planes, const QJsonObject& info);
// Insert SVG (mitcad#473) is placed by its panel since mitcad#5709
// (files/MainWindowSvgPlace.cpp), not by a dialog.

// Insert Points (mitcad#2232): the plane of a new sketch (as Insert DXF;
// none: into the edited sketch), a spline or points, and for plain points
// the scale and where the origin goes, for an airfoil (`info`'s
// detection, switchable off) the chord length, the angle of attack, where
// the leading edge goes and whether a line closes a blunt trailing edge.
// Lengths are asked in the design's unit (`unit`, `unitMillimetres` mm)
// and returned in mm. `info`: the model's `points_info` of the file.
struct PointsChoice {
  QString plane;
  bool asPoints = false;
  bool airfoil = false;
  double scale = 1.0;     // the file's numbers in the design's unit, times this
  double x = 0.0;         // mm: where the origin (an airfoil's leading edge) goes
  double y = 0.0;
  double chord = 100.0;   // mm
  double angle = 0.0;     // degrees, positive raises the leading edge
  bool closeTrailingEdge = true;
};
std::optional<PointsChoice> askPointsInsert(QWidget* parent, const QString& file,
                                            const QVector<QPair<QString, QString>>& planes,
                                            const QJsonObject& info, const QString& unit,
                                            double unitMillimetres);

// Insert Mesh: millimetres per unit of the file, and whether the mesh
// bodies are converted to solids by Convert Mesh's Faceted Solid
// (mitcad#1082) with its weld tolerance (mm) and merge angle (degrees);
// the choice to convert is remembered. `toOrigin`: Move to origin
// (mitcad#5435), import_file's `to_origin`, remembered too.
struct MeshInsertChoice {
  double unitMillimetres = 1.0;
  bool convert = false;
  double tolerance = 0.01;
  double angleDegrees = 0.5;
  bool toOrigin = false;
};
std::optional<MeshInsertChoice> askMeshInsert(QWidget* parent, const QString& file);

// Insert Component: linked, the whole design or chosen parts of it
// (mitcad#2130), or a copy. A design with configuration rows (`rows`, the
// `link_parts` query's, in order) linked whole is linked in one of its rows
// (mitcad#2695; also one without components, as a derived part of the file,
// mitcad#4254): the Configuration row chooser under
// Whole design, `defaultRow` (else the first row) chosen first, is enabled
// for Linked > Whole design only. No rows: no chooser. Choose parts… offers
// its own under the parts' list (`chooseLinkParts`, mitcad#3958). Whole
// design and Choose parts… are asked for a copy too (mitcad#4094): a copy
// of chosen parts brings only them, with their features.
enum class InsertLink { Whole, ChooseParts, Copy, CopyChooseParts };
struct InsertLinkChoice {
  InsertLink how = InsertLink::Whole;
  // The row chosen (`insert_component`'s `config`); empty: none offered,
  // or not linked whole.
  QString row;
};
// `presets`: the rows are an open table's (mitcad#2691), the chooser
// labelled Preset instead of Configuration row. `rowOnly` (mitcad#4254):
// linked whole is decided already (Copy into the Project and Link,
// `askOutsideLink`), so the same dialog asks only the row, its chooser
// enabled; the answer is Whole with that row. Needs `rows`.
// `rowOfCopy` (with `rowOnly`): the design linked is the copy in the
// project (as above); false (Insert Component of several designs,
// mitcad#5090): a design of the project, linked as it is. `inProject`
// (with `rowOfCopy`): the design is in a project; else the text names the
// parts folder the copy goes to (mitcad#6513).
std::optional<InsertLinkChoice> askLinked(QWidget* parent, const QString& file,
                                          const QStringList& rows = QStringList(),
                                          const QString& defaultRow = QString(), bool presets = false,
                                          bool rowOnly = false, bool rowOfCopy = true,
                                          bool inProject = true);

// Insert Component of several designs at once (mitcad#5090): linked, so
// that they follow their files, or copies, asked once for all of them (the
// designs whole: Choose parts… is offered for one design only); true
// linked, none when cancelled. The same dialog as askLinked's
// (`insertLinkDialog`), Enter takes Linked.
std::optional<bool> askLinkedSeveral(QWidget* parent, const QStringList& files);

// Choose Parts… and Choose Linked Parts… (mitcad#2130): the occurrences of
// a design and the bodies of its root, as the `link_parts` query answers
// them (`tree`), each with a check box; an occurrence ticked ticks those in
// it, and one unticked inside a ticked one leaves that one partly ticked
// (it then brings only what is ticked in it). With `offerWhole`, a Whole
// Design button links the whole design again (`whole`).
//
// With `rowsFor` and a design with rows (Insert Component's Choose Parts…,
// mitcad#3958), a Preset chooser under the list (Configuration row for a
// design with Only these rows) offers the design's default row and the
// rows that change a ticked part: `rowsFor` asks the `link_part_rows`
// query for the ticked parts each time they change. A row that takes a
// ticked part out of the design says so under it and leaves OK off.
//
// The rows are read off the UI thread (mitcad#4336): when the dialog opens,
// one read of every row for all listed parts, which the model keeps; then
// one read at a time for the ticks as they are, a comparison of what was
// read. Meanwhile the list stays usable, the chooser shows the busy mark
// and OK waits until the answer for the ticks as they are has come; Cancel
// asks the read to stop.
struct LinkPartsChoice {
  bool whole = false;
  // `parts` of insert_component and set_link_parts: occurrence paths and
  // root body uids.
  QJsonObject parts;
  // The row chosen (`insert_component`'s `config`); empty: none offered.
  QString row;
};
// The rows' reads off the UI thread: `read` starts the `link_part_rows`
// query for `parts` on the model's worker and calls `done` on the UI thread
// with its answer (an empty object when it was not read: `cancelled` when a
// cancel stopped it), dropped when `context` is gone; false when it could
// not start (the model is busy). `cancel` asks the read running to stop.
struct LinkPartRowsQuery {
  using Done = std::function<void(const QJsonObject& answer, bool cancelled)>;
  std::function<bool(const QJsonObject& parts, QObject* context, Done done)> read;
  std::function<void()> cancel;
  explicit operator bool() const { return static_cast<bool>(read); }
};
std::optional<LinkPartsChoice> chooseLinkParts(QWidget* parent, const QString& title, const QJsonObject& tree,
                                               bool offerWhole, const LinkPartRowsQuery& rowsFor = {});

// Insert Component of a file outside the design's project (mitcad#1719): a
// link to it would not be followed when the design opens again. Copy into
// the project and link (the default) the whole design or, with Choose parts…
// ticked, chosen parts of the copy (mitcad#2137); insert as a copy, of
// the whole design or, with Choose parts… ticked, of chosen parts with
// their features (mitcad#4094); or nothing when cancelled. `inProject`: the
// design is in a project (else the rule is its folder).
enum class OutsideLinkChoice { CopyIntoProject, CopyIntoProjectChooseParts, Copy, CopyChooseParts };
std::optional<OutsideLinkChoice> askOutsideLink(QWidget* parent, const QString& file, bool inProject);
// The same once for several designs outside the project (Insert Component
// of several designs, mitcad#5090): each copied into the project and linked
// (CopyIntoProject), or inserted as a copy (Copy), the designs whole.
std::optional<OutsideLinkChoice> askOutsideLinks(QWidget* parent, const QStringList& files, bool inProject);
// The default button of those questions and of Duplicate Design's and Save
// Copy As's (MainWindow::askBringLinked), so that they stay alike
// (mitcad#6509): Copy into the Project and Link, or, where there is no
// project, Copy into the Parts Folder and Link. `one`: one design is copied.
QPushButton* addCopyAndLinkButton(QMessageBox& box, bool inProject, bool one);
// The icon of a message box for its log line: "question", "warning",
// "information", "critical" or "none".
QString messageIconName(const QMessageBox& box);

// Import or Open of a STEP file with an assembly (mitcad#1274): its parts
// as components with an occurrence per instance ("components", the
// default) or one base feature ("base"); nothing when cancelled. Its
// "Find repeated parts" box (mitcad#1277, off by default) goes to
// `repeatedParts`; without one (Replace Component, mitcad#4113) the box is
// not shown.
std::optional<QString> askStepStructure(QWidget* parent, const QString& file, bool* repeatedParts = nullptr);

// Import of a STEP, IGES or BRep file into a design with content
// (mitcad#1629): into a new component named after the file (true, the
// default) or straight into the active component (false), as import_file's
// `wrap`; nothing when cancelled.
std::optional<bool> askImportPlace(QWidget* parent, const QString& file);

// Import of design files of other formats (.ipt, .iam, .f3d, .FCStd;
// mitcad#1894) while a design with content is open, or of several at once:
// into this design as components (the default) or each as a new design.
// In a project with versions (`inProject`), its Linked box (on by default,
// remembered) saves each imported design in the project as a design of its
// own and links it; else, or unchecked, each is a copy. Nothing when
// cancelled. Logs "Where to Import dialog opened: <files>" and "Where to
// Import: this design (copy|linked)", "Where to Import: new design" or
// "Where to Import: cancelled".
struct DesignImportPlace {
  bool intoDesign = true;
  bool linked = false;
};
std::optional<DesignImportPlace> askDesignImportPlace(QWidget* parent, const QStringList& files, bool inProject);

// File > Open or Import of an .iam assembly (mitcad#507): Parts with
// their design history (true, the default) or the parts' stored bodies
// only (false); the choice is remembered (iamPartsHistory). With the
// history, Preserve geometry or Preserve parametric history in each part
// (ImportHistoryChoice.hpp, mitcad#7372), `preserveHistory` chosen first,
// not remembered. Nothing when cancelled.
struct IamImportChoice {
  bool history = true;
  bool preserveHistory = false;
};
std::optional<IamImportChoice> askIamImport(QWidget* parent, const QString& file, bool preserveHistory = false);

// The report of an .f3d import: what came in with its history, what as
// the file's bodies, and the bodies compared with the file's.
void showImportReport(QWidget* parent, const QString& file, const QJsonObject& result, int bodies);

// A line for the log: "a parametric, b partial, c fallback, d skipped".
QString importCounts(const QJsonObject& result);

// Where an .f3d import was stopped (T1e), for the log: "at Extrude5 (item
// 12)", "after the last item"; empty when it ran to its end.
QString importStop(const QJsonObject& result);

// The import ran with Preserve parametric history (mitcad#7372): no stored
// body took the place of a feature's result.
bool importPreservedHistory(const QJsonObject& result);

} // namespace mitcad
