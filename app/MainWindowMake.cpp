// SPDX-License-Identifier: MIT
// The Make tab (mitcad#1049, app/COMMANDS.md "The Make tabs"): what making a
// design needs, by manufacturing method. Its groups are Materials,
// Annotate, 3D Print, CNC, Laser and Inspect (app/resources/layout/
// default.json); the commands shown there (the Material tool, Printers…
// and Processes…, Print Analysis, Send to Slicer, Export Flat Pattern…,
// the Inspect group's) keep their ids and are registered where they were.
// `make.assign_material`, the Material tool's own entry here before
// mitcad#1975, is an alias of solid.material, shown in the Materials group
// as a second place. Here:
//
//   - the Annotate group's panels, which pick and add an annotation (one
//     undo step outside the panel's range, as Measure's Keep did before
//     its buttons moved here): Dimension, Note, Datum Label, Feature
//     Control Frame, Hole Callout, and the notes written from the body,
//     Material and Process Note; each previews, dimmed, the annotation its
//     Add makes (mitcad#1097);
//   - Export Face as DXF… (Laser): a body's outline seen along a planar
//     face or the face's own outline (its Outline, mitcad#5281), or a
//     cylindrical or conical face laid flat at its own size
//     (export_face_dxf, mitcad#4131), also in the face's context menu;
//   - the selected body's card on the Make tab (print/MakeBodyCard.hpp):
//     its material (Send to Slicer's Material Picker, mitcad#1411) and
//     print settings, edited there;
//   - the Browser's markers on the Make tab: the bodies whose material or
//     print settings differ from their component's (make_differences).
#include "MainWindow.hpp"
#include "framework/Diagnostics.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QAction>
#include <QCoreApplication>
#include <QDialog>
#include <QDir>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QKeySequence>
#include <QStringList>
#include <QTimer>
#include <QVector>
#include <QtLogging>

#include "browser/BrowserController.hpp"
#include "browser/BrowserPanel.hpp"
#include "commands/CommandSupport.hpp"
#include "drawings/NestFlatPatternsDialog.hpp"
#include "framework/Command.hpp"
#include "framework/CommandRegistry.hpp"
#include "framework/DialogFolders.hpp"
#include "framework/Dialogs.hpp"
#include "framework/Json.hpp"
#include "framework/KeyNames.hpp"
#include "framework/Ribbon.hpp"
#include "framework/TestSync.hpp"
#include "framework/UserText.hpp"
#include "mcp/LogNames.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/geometry/sheet_develop.hpp"
#include "print/MakeBodyCard.hpp"
#include "saw/SawTools.hpp"
#include "print/MaterialMenuChoices.hpp"
#include "print/MaterialsDialog.hpp"
#include "print/PrintKeys.hpp"
#include "print/PrintLibrary.hpp"
#include "print/PrintValueChoices.hpp"
#include "print/PrintValuePicker.hpp"
#include "print/ProfilePickerRows.hpp"
#include "print/SlicerMaterialRows.hpp"
#include "sketch/TextCommands.hpp"
#include "view/AnnotationDialogs.hpp"
#include "view/HitPoints.hpp"

// The labels of this file's fixed choices for the catalogues: the panel
// looks them up in the context Choice (mitcad#2737). Export Face as DXF's
// Outline (mitcad#5281).
[[maybe_unused]] static const char* const kMainWindowMakeChoiceNames[] = {
    QT_TRANSLATE_NOOP("Choice", "Body along the face"),
    QT_TRANSLATE_NOOP("Choice", "This face only"),
};

namespace mitcad {
namespace {

// The Make workspace (Ribbon::workspaceOfTab): its tabs, one per
// manufacturing method (3D Print, Laser, Saw, CNC; the owner, 18.11.2026).
const QString kMake = QStringLiteral("MAKE");
bool makeTabShown(const Ribbon* ribbon) { return Ribbon::workspaceOfTab(ribbon->currentTab()) == kMake; }

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

// The Make card's places, logged once its rows are laid out (UI tests),
// then `then`. Rows made again are shown by a call Qt queues and laid out
// by an event after it; under a full check's load the timer came first,
// every row was logged at the card's corner, and a test clicked there
// (mitcad#2189). Looked at again every 50 ms (up to 2 s more) until the
// rows are shown; the layouts waiting are applied before the places are
// read.
void logMakeCardPlaces(MakeBodyCard* card, int delay, const std::function<void()>& then, int tries = 40) {
  TestSync::singleShot(delay, card, [card, then, tries] {
    if (!card->rowsShown() && tries > 0) {
      logMakeCardPlaces(card, 50, then, tries - 1);
      return;
    }
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    if (uiPlacesLogged()) {
      for (const QString& line : card->places()) {
        qDebug().noquote() << line;
      }
    }
    then();
  });
}

// Gives a value's field the keyboard once the card's rows are shown and laid
// out and the window is active again after the dialog, so that a list it
// opens (mitcad#7719) stands at its field and is not closed as the window
// takes the focus; then `then`. The window is asked to be active as the
// dialog goes: where nothing else hands the keyboard back (no window
// manager), the field had it only once the 2 s of tries were over
// (mitcad#7870). The UI tests' sync waits for the rows, not for the
// activation: a test gives the window the focus after its sync.
void focusMakeCardValue(MakeBodyCard* card, const QString& key, const std::function<void()>& then, int tries = 40) {
  const bool first = tries == 40;
  auto* timer = new QTimer(card);
  timer->setSingleShot(true);
  QObject::connect(timer, &QTimer::timeout, card, [card, key, then, tries, first, timer] {
    timer->deleteLater();
    if (first && !card->isActiveWindow()) {
      card->window()->activateWindow();
      TestInputTime::activated(card->window());
    }
    if ((!card->rowsShown() || !card->isActiveWindow()) && tries > 0) {
      focusMakeCardValue(card, key, then, tries - 1);
      return;
    }
    QCoreApplication::sendPostedEvents(nullptr, QEvent::LayoutRequest);
    if (card->focusValue(key)) {
      qDebug().noquote() << QStringLiteral("Make card value %1 focused").arg(key);
    }
    then();
  });
  TestSync::watch(timer, [card, first] { return first || !card->rowsShown() || card->isActiveWindow(); });
  timer->start(first ? 0 : 50);
}

// The body a selection stands for on the Make tab: one body, or one face,
// edge or vertex of it; its occurrence path with it.
bool selectedBody(const Selection& selection, QString* body, QString* occurrence) {
  if (selection.size() != 1) {
    return false;
  }
  const SelectionItem& item = selection.first();
  if (item.kind != SelectKind::Body && item.kind != SelectKind::Face && item.kind != SelectKind::Edge &&
      item.kind != SelectKind::Vertex) {
    return false;
  }
  *body = item.owner;
  *occurrence = item.occurrence;
  return true;
}

} // namespace

void MainWindow::registerAnnotateCommands() {
  // What the panels pick, as Measure does: a face, edge or vertex of a
  // body, or a datum plane, axis or point; a leader on a body clicked where
  // it points.
  const SelectFilter picks = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Plane |
                             SelectKind::Axis | SelectKind::Point;
  const SelectFilter features = SelectKind::Face | SelectKind::Edge | SelectKind::Plane | SelectKind::Axis;
  const SelectFilter onBodies = SelectKind::Face | SelectKind::Edge | SelectKind::Vertex | SelectKind::Body;
  // Each panel previews the annotation its Add makes (mitcad#1097): its
  // `build` gives the add_annotation command (annotationCommand), which
  // the model places in the view's direction without storing it
  // (previewAnnotation); Add runs the same command.
  const auto annotate = [this](const char* id, const QString& name, const char* icon, const QString& tooltip,
                               const QStringList& keywords) {
    CommandDef def;
    def.id = QString::fromLatin1(id);
    def.name = name;
    def.icon = QString::fromLatin1(icon);
    def.tooltip = tooltip;
    def.keywords = keywords;
    def.keywords << QStringLiteral("annotation") << QStringLiteral("annotate");
    def.okLabel = tr("Add");
    def.acceptPreview = [this](const QJsonObject& asked) { return previewAnnotation(asked); };
    return def;
  };
  // A leader's pick (mitcad#3410): clicked again, the same face, edge,
  // vertex or body keeps its place in the input and takes the new click's
  // point (moveHitPoint), so that the arrow moves there, or gets the point
  // a pick made without one lacked, with the text typed kept; ✕ clears
  // the input.
  const auto leaderInput = [](InputDef input) {
    input.withOnPick([](const SelectionItem& picked, CommandState& state, const CommandContext&) {
      if (moveHitPoint(state.items(QStringLiteral("a")), picked)) {
        qDebug().noquote() << QStringLiteral("Leader pick %1: its point taken from the click")
                                  .arg(picked.logDescription());
      }
    });
    return input;
  };
  // The panel's picks complete: the annotation of `kind` with the
  // command's own fields `extra`; else why not (the panel's message).
  const auto leaderPick = [](const CommandState& state, bool feature, const QString& why, const QString& kind,
                             const QJsonObject& extra) {
    QHash<QString, Selection> inputs;
    inputs.insert(QStringLiteral("a"), state.items(QStringLiteral("a")));
    QJsonObject pick;
    QJsonValue at;
    // Only a note goes onto sketch geometry (mitcad#5780).
    if (!notePick(inputs, pick, at, kind == QLatin1String("note")) || (feature && !markablePick(inputs))) {
      return Built::failure(why, QStringLiteral("a"));
    }
    return Built::of(annotationCommand(state, kind, extra));
  };

  // Dimension: one or two picks kept as the dimension their kind gives (a
  // distance, an angle, an offset, a radius or a diameter), as Keep as
  // Dimension in the Measure panel did.
  CommandDef dimension =
      annotate("make.dimension", tr("Dimension"), "dimension",
               tr("Keeps the distance, angle, radius or diameter of one or two picks as a dimension"),
               {QStringLiteral("dimension"), QStringLiteral("distance"), QStringLiteral("measure"),
                QStringLiteral("keep"), QStringLiteral("diameter"), QStringLiteral("radius")});
  dimension.inputs = {
      selectionInput(QStringLiteral("a"), tr("Selection 1"), picks, 1, 1)
          .withTooltip(tr("A face, edge, vertex or construction item; alone, a round face gives its diameter")),
      selectionInput(QStringLiteral("b"), tr("Selection 2"), picks, 0, 1)
          .withTooltip(tr("The second pick: the distance, offset or angle between the two; empty: the first alone"))};
  dimension.build = [](const CommandState& state, const CommandContext&) {
    QString why;
    const QJsonObject command = annotationCommand(state, QStringLiteral("dimension"), QJsonObject(), &why);
    if (command.isEmpty()) {
      return Built::failure(why, QStringLiteral("a"));
    }
    return Built::of(command);
  };
  dimension.accept = [this](const CommandState& state, const CommandContext&) {
    return addAnnotationFrom(state, QStringLiteral("dimension"), QJsonObject());
  };
  m_registry->add(dimension);

  // Add Annotation… (mitcad#5780, was Note): a text on a leader to the
  // pick, which may also be a sketch's curve or point, construction
  // geometry too; the annotation it adds is a note, its Kind in the
  // Annotations window. Under its icon Add (mitcad#5919): a word of its
  // own name, the Annotate group's name completing it, as Filters in the
  // Select group; Annotation would read as the Annotations window's
  // Annotations beside it, and Annotate is the group's name, no word of
  // the command's.
  // Its Text is a box of several lines (mitcad#6044, GitHub
  // mitcad/Mitcad#1868), as Edit Text's: Enter starts a new line,
  // Ctrl+Enter (Cmd+Enter on macOS) or Add adds the note. The lines go to
  // the model with `\n` between them, as Edit Annotation's Text sends them
  // (sketch::textWithLineBreaks: `\r\n`, a lone `\r` and the Unicode line
  // and paragraph separators as `\n`); only the text's ends are trimmed.
  const auto noteText = [](const CommandState& state) {
    return QJsonObject{
        {QStringLiteral("text"), sketch::textWithLineBreaks(state.text(QStringLiteral("text"))).trimmed()}};
  };
  CommandDef note = annotate("make.note", tr("Add Annotation…"), "drawing-note",
                             tr("Adds a note with an arrow to the face, edge, vertex or sketch geometry picked"),
                             {QStringLiteral("note"), QStringLiteral("add note"), QStringLiteral("leader"),
                              QStringLiteral("text"), QStringLiteral("add annotation")});
  note.shortLabel = QCoreApplication::translate("RibbonLabel", "Add");
  note.inputs = {leaderInput(selectionInput(QStringLiteral("a"), tr("Pick"),
                                            picks | SelectKind::Body | SelectKind::SketchCurve | SelectKind::SketchPoint,
                                            1, 1)
                                 .withTooltip(tr("The face, edge, vertex or sketch curve or point the note's arrow "
                                                 "points at, or a body where clicked"))),
                 textInput(QStringLiteral("text"), tr("Text"))
                     .withMultiLine()
                     .withTooltip(tr("What the note says, at the end of its leader; Enter starts a new line, "
                                     "%1 adds the note")
                                      .arg(nativeKeyText(Qt::CTRL | Qt::Key_Return)))};
  // Also over an open sketch, 2D or 3D, which stays open (mitcad#5780):
  // the idle sketch's context menu starts it on the curve or point
  // selected; its Add is a step inside the sketch's range.
  note.inSketch = true;
  note.inSketch3d = true;
  // A blank or whitespace-only Text is input still to come, not a failure
  // (mitcad#2796): the panel asks for it as a hint, previews nothing and
  // keeps Add off; the pick stays. A pick that cannot carry a leader is
  // said first.
  note.build = [leaderPick, noteText](const CommandState& state, const CommandContext&) {
    Built built = leaderPick(state, false,
                             tr("Pick where the note points: a face, edge or vertex, a sketch's curve or point, "
                                "or a body where clicked."),
                             QStringLiteral("note"), noteText(state));
    if (built.error.isEmpty() && state.text(QStringLiteral("text")).trimmed().isEmpty()) {
      return Built::asking(tr("Type the note's text."), QStringLiteral("text"));
    }
    return built;
  };
  note.accept = [this, noteText](const CommandState& state, const CommandContext&) {
    // Never a note without text, whatever asked for Add.
    if (state.text(QStringLiteral("text")).trimmed().isEmpty()) {
      showHint(tr("Type the note's text."));
      return false;
    }
    return addAnnotationFrom(state, QStringLiteral("note"), noteText(state));
  };
  m_registry->add(note);

  // Datum Label: the next free letter unless one is typed.
  const auto datumLetter = [](const CommandState& state) {
    QJsonObject extra;
    const QString letter = state.text(QStringLiteral("letter")).trimmed().toUpper();
    if (!letter.isEmpty()) {
      extra.insert(QStringLiteral("letter"), letter);
    }
    return extra;
  };
  CommandDef datum = annotate("make.datum_label", tr("Datum Label"), "drawing-datum",
                              tr("Adds a datum label on the face, edge, axis or plane picked"),
                              {QStringLiteral("datum"), QStringLiteral("gd&t"), QStringLiteral("letter")});
  datum.inputs = {leaderInput(selectionInput(QStringLiteral("a"), tr("Pick"), features, 1, 1)
                                  .withTooltip(tr("The face, edge, axis or plane the datum label marks"))),
                  textInput(QStringLiteral("letter"), tr("Letter"))
                      .withTooltip(tr("Empty: the next free letter"))};
  datum.build = [leaderPick, datumLetter](const CommandState& state, const CommandContext&) {
    return leaderPick(state, true, tr("Pick the face, edge, axis or plane the datum label marks."),
                      QStringLiteral("datum"), datumLetter(state));
  };
  datum.accept = [this, datumLetter](const CommandState& state, const CommandContext&) {
    return addAnnotationFrom(state, QStringLiteral("datum"), datumLetter(state));
  };
  m_registry->add(datum);

  // Feature Control Frame: its tolerance from the frame's dialog
  // (Tolerance…), kept while the panel is open.
  const auto frameChosen = std::make_shared<QJsonObject>();
  CommandDef frame = annotate("make.frame", tr("Feature Control Frame"), "drawing-frame",
                              tr("Adds a geometric tolerance with an arrow to the face or edge picked"),
                              {QStringLiteral("frame"), QStringLiteral("gd&t"), QStringLiteral("tolerance"),
                               QStringLiteral("flatness"), QStringLiteral("position")});
  frame.inputs = {
      leaderInput(selectionInput(QStringLiteral("a"), tr("Pick"), features, 1, 1)
                      .withTooltip(tr("The face or edge the frame's arrow points at"))),
      noteInput(
          QStringLiteral("tolerance"),
          [frameChosen](const CommandState&) {
            const QString chosen = frameChosen->isEmpty()
                                       ? tr("No tolerance chosen")
                                       : tr("%1 %2").arg(frameChosen->value(QStringLiteral("characteristic")).toString())
                                             .arg(frameChosen->value(QStringLiteral("value")).toDouble());
            return InputNote{chosen, {tr("Tolerance…")}, {}};
          },
          [this, frameChosen](int, const CommandState& state, const CommandContext&) {
            const Selection& picked = state.items(QStringLiteral("a"));
            // In words (mitcad#1741): the dialog's On row shows it.
            const QString what = picked.isEmpty() ? QString() : pickListText(picked.first(), m_snapshot);
            const std::optional<QJsonObject> chosen =
                askFeatureControlFrame(this, geometricCharacteristics(), *frameChosen, datumLetters(), what);
            if (chosen) {
              *frameChosen = *chosen;
              qDebug().noquote() << QStringLiteral("Feature Control Frame tolerance chosen: %1")
                                        .arg(frameChosen->value(QStringLiteral("characteristic")).toString());
              // Its preview with the tolerance chosen (mitcad#1097).
              if (m_session) {
                m_session->previewAgain();
              }
            }
          },
          tr("Tolerance"))};
  frame.build = [leaderPick, frameChosen](const CommandState& state, const CommandContext&) {
    if (frameChosen->isEmpty()) {
      return Built::failure(tr("Choose the tolerance: Tolerance…"), QStringLiteral("tolerance"));
    }
    return leaderPick(state, true, tr("Pick the face or edge the frame's arrow points at."), QStringLiteral("frame"),
                      {{QStringLiteral("frame"), *frameChosen}});
  };
  frame.accept = [this, frameChosen](const CommandState& state, const CommandContext&) {
    return addAnnotationFrom(state, QStringLiteral("frame"), {{QStringLiteral("frame"), *frameChosen}});
  };
  frame.ended = [frameChosen](bool) { *frameChosen = QJsonObject(); };
  m_registry->add(frame);

  // Hole Callout: written from the hole's feature.
  CommandDef callout = annotate("make.hole_callout", tr("Hole Callout"), "hole",
                                tr("Adds a hole callout on the hole picked, written from the hole"),
                                {QStringLiteral("hole"), QStringLiteral("callout"), QStringLiteral("thread"),
                                 QStringLiteral("counterbore")});
  callout.inputs = {
      leaderInput(selectionInput(QStringLiteral("a"), tr("Hole"), SelectKind::Face | SelectKind::Edge, 1, 1)
                      .withTooltip(tr("The hole's round face or edge; the callout is written from the hole")))};
  callout.build = [leaderPick](const CommandState& state, const CommandContext&) {
    return leaderPick(state, true, tr("Pick the hole: its round face or edge."), QStringLiteral("hole_callout"),
                      QJsonObject());
  };
  callout.accept = [this](const CommandState& state, const CommandContext&) {
    return addAnnotationFrom(state, QStringLiteral("hole_callout"), QJsonObject());
  };
  m_registry->add(callout);

  // Material and Process Note (mitcad#1049): notes written from the body,
  // which follow its material and its print settings.
  CommandDef material = annotate("make.material_note", tr("Material Note"), "material",
                                 tr("Adds a note of the body's material, which follows it"),
                                 {QStringLiteral("material"), QStringLiteral("note"), QStringLiteral("material note")});
  material.inputs = {leaderInput(selectionInput(QStringLiteral("a"), tr("Body"), onBodies, 1, 1)
                                     .withTooltip(tr("The body whose material the note shows: the body, "
                                                     "or a face, edge or vertex of it")))};
  material.build = [leaderPick](const CommandState& state, const CommandContext&) {
    return leaderPick(state, false, tr("Pick the body: a face, edge or vertex of it, or the body where clicked."),
                      QStringLiteral("material"), QJsonObject());
  };
  material.accept = [this](const CommandState& state, const CommandContext&) {
    return addAnnotationFrom(state, QStringLiteral("material"), QJsonObject());
  };
  m_registry->add(material);

  CommandDef process = annotate("make.process_note", tr("Process Note"), "print-process",
                                tr("Adds a note of the body's printer, process and own print settings"),
                                {QStringLiteral("process"), QStringLiteral("print settings"), QStringLiteral("printer"),
                                 QStringLiteral("note"), QStringLiteral("3d print")});
  process.inputs = {leaderInput(selectionInput(QStringLiteral("a"), tr("Body"), onBodies, 1, 1)
                                    .withTooltip(tr("The body whose printer and print settings the note shows")))};
  process.build = [leaderPick](const CommandState& state, const CommandContext&) {
    return leaderPick(state, false, tr("Pick the body: a face, edge or vertex of it, or the body where clicked."),
                      QStringLiteral("process_note"), QJsonObject());
  };
  process.accept = [this](const CommandState& state, const CommandContext&) {
    return addAnnotationFrom(state, QStringLiteral("process_note"), QJsonObject());
  };
  m_registry->add(process);

  // A panel's preview follows the view's direction, which places it
  // (mitcad#1097).
  connect(m_viewer, &OcctViewer::cameraRested, this, [this] { followAnnotationPreviewView(); });
}

bool MainWindow::addAnnotationFrom(const CommandState& state, const QString& kind, const QJsonObject& extra) {
  // The command its preview showed (mitcad#1097), in the view as it is.
  QString why;
  QJsonObject command = annotationCommand(state, kind, extra, &why);
  if (command.isEmpty()) {
    showHint(why);
    return false;
  }
  command.insert(QStringLiteral("view"), annotationView());
  // A note is added by Add Annotation… (mitcad#5780).
  const QString label = kind == QLatin1String("dimension")      ? tr("Add Dimension")
                        : kind == QLatin1String("note")         ? tr("Add Annotation")
                        : kind == QLatin1String("datum")        ? tr("Add Datum Label")
                        : kind == QLatin1String("frame")        ? tr("Add Feature Control Frame")
                        : kind == QLatin1String("hole_callout") ? tr("Add Hole Callout")
                        : kind == QLatin1String("material")     ? tr("Add Material Note")
                                                                : tr("Add Process Note");
  // Listed once the model has it ("Annotation kept: <name>",
  // followMeasurements).
  m_measurementKept = true;
  if (!runAnnotationCommand(command, label)) {
    m_measurementKept = false;
    showHint(mitcad::modelMessage(lastError()));
    qDebug().noquote() << QStringLiteral("Annotation %1 not added: %2").arg(kind, logname::text(lastError()));
    return false;
  }
  return true;
}

void MainWindow::annotateSketchItem(const SelectionItem& item) {
  const CommandDef* def = m_registry->find(QStringLiteral("make.note"));
  if (def == nullptr || m_mode != Mode::Sketch ||
      (item.kind != SelectKind::SketchCurve && item.kind != SelectKind::SketchPoint)) {
    return;
  }
  if (!isAvailable(*def)) {
    showHint(unavailableReason(*def));
    return;
  }
  // The panel takes the item selected as its pick (its point where it was
  // right-clicked) and runs over the sketch, which stays open
  // (runsInOpenSketch).
  qDebug().noquote() << QStringLiteral("Add Annotation in sketch %1 on %2").arg(editingSketchUid(), item.logDescription());
  setSelection({item});
  trigger(def->id);
}

void MainWindow::registerMakeCommands() {
  // The Material tool in the Materials group (mitcad#1059: one command,
  // a place in each tab; mitcad#1975: the tool itself shown there): the
  // former id stays an alias, for shortcuts and saved layouts.
  m_registry->alias(QStringLiteral("make.assign_material"), QStringLiteral("solid.material"));

  // Export Face as DXF… (Laser): the selected planar face's body seen
  // along it, its outline written for a laser, waterjet or plasma cutter,
  // or the face's own outline with its holes (Outline: This face only,
  // mitcad#5281); a cylindrical or conical face laid flat at its own size
  // (mitcad#4131). With such a curved face selected it writes at once; a
  // selected planar face opens the panel with it in Face and Outline at
  // Body along the face, each run (mitcad#5281); with nothing taken the
  // panel opens with a Face input that takes one (mitcad#1963), and OK
  // writes it. An oblique cone's face is taken too (mitcad#4205: the model
  // lays it flat); a face curved two ways is refused on hover, in words.
  const QString faceInput = QStringLiteral("face");
  const QString outlineInput = QStringLiteral("outline");
  CommandDef face;
  face.id = QStringLiteral("make.export_face_dxf");
  face.name = tr("Export Face as DXF…");
  face.icon = QStringLiteral("export-dxf");
  face.tooltip = tr("Writes a flat face, the body's outline along it or a round face laid flat as DXF");
  face.keywords = {QStringLiteral("dxf"),     QStringLiteral("laser"),   QStringLiteral("waterjet"),
                   QStringLiteral("plasma"),  QStringLiteral("cut"),     QStringLiteral("outline"),
                   QStringLiteral("face"),    QStringLiteral("export"),  QStringLiteral("cylinder"),
                   QStringLiteral("cone"),    QStringLiteral("unroll"),  QStringLiteral("develop")};
  face.okLabel = tr("Export");
  // Whether the Face input holds a planar face, whose Outline is chosen.
  const auto flatFacePicked = [faceInput](const CommandState& state) {
    const Selection picked = state.items(faceInput);
    return !picked.isEmpty() && picked.first().geometry == QStringLiteral("plane");
  };
  face.inputs = {
      selectionInput(faceInput, tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(tr("A flat face: the body's outline along it or the face alone; a cylinder or cone: laid flat"))
          .withAccepts([this](const SelectionItem& item) { return exportsAsDxf(item); })
          .withoutMeshes()
          .withRefusedHint(
              [this](const SelectionItem& item, const CommandState&) { return faceDxfRefusal(item); }),
      // Shown for a planar face only; Body along the face at each start
      // (not remembered), as cut sheets and Drawing Pack write it.
      choiceInput(outlineInput, tr("Outline"),
                  {{QStringLiteral("body"), QStringLiteral("Body along the face")},
                   {QStringLiteral("face"), QStringLiteral("This face only")}},
                  QStringLiteral("body"))
          .withTooltip(tr("Body along the face: the whole body seen square on to the face; This face only: its own "
                          "edges"))
          .withVisible(flatFacePicked)};
  face.runsAtOnce = [this] {
    if (m_selection.size() == 1 && exportsAsDxf(m_selection.first())) {
      const SelectionItem picked = m_selection.first();
      // A planar face: the panel opens with it, for its Outline
      // (mitcad#5281); from the face's context menu too.
      if (picked.geometry == QStringLiteral("plane")) {
        qDebug().noquote() << QStringLiteral("Export Face as DXF: a planar face selected, the panel opens with it");
        return false;
      }
      exportFaceDxf(picked);
      return true;
    }
    // The panel instead of a hint in the status bar alone (mitcad#1963);
    // the line UI tests read since then, also when a face of another kind
    // is selected.
    qDebug().noquote() << QStringLiteral("Export Face as DXF: no planar face selected, the panel opens");
    return false;
  };
  face.build = [faceInput](const CommandState& state, const CommandContext&) {
    if (state.items(faceInput).isEmpty()) {
      return Built::asking(tr("Pick a face of a body: a flat face writes the body's outline seen along it or the "
                              "face alone, as Outline says; a cylindrical or conical face is laid flat at its own "
                              "size."),
                           faceInput);
    }
    return Built::of(QJsonObject());
  };
  face.accept = [this, faceInput, outlineInput, flatFacePicked](const CommandState& state, const CommandContext&) {
    const Selection picked = state.items(faceInput);
    if (picked.isEmpty()) {
      return false;
    }
    const bool alone = flatFacePicked(state) && state.choice(outlineInput) == QStringLiteral("face");
    return exportFaceDxf(picked.first(), alone);
  };
  m_registry->add(face);

  // Nest Flat Patterns… (Laser, mitcad#2553): the sheet-metal parts'
  // Flat Patterns with their copies onto a cut sheet, nested; the cut
  // sheet opens, where they are moved and turned and the plasma program
  // written.
  CommandDef nest;
  nest.id = QStringLiteral("make.nest_flat_patterns");
  nest.name = tr("Nest Flat Patterns…");
  nest.icon = QStringLiteral("cell-grid");
  nest.tooltip = tr("Lays the sheet-metal components' Flat Patterns out on a cut sheet for cutting");
  nest.keywords = {QStringLiteral("nest"),   QStringLiteral("nesting"), QStringLiteral("cut sheet"),
                   QStringLiteral("plasma"), QStringLiteral("laser"),   QStringLiteral("flat pattern"),
                   QStringLiteral("gcode"),  QStringLiteral("sheet metal")};
  nest.kind = CommandDef::Kind::Action;
  nest.mode = CommandDef::Mode::Model;
  nest.run = [this] { nestFlatPatterns(); };
  m_registry->add(nest);

  // Wing Parts… (mitcad#7785, files/MainWindowWingParts.cpp).
  m_registry->add(wingPartsCommand());

  // Convert Solids to Sheet Parts… (Saw and Laser) and Saw Plan… (Saw),
  // app/command-notes/saw-plan.md.
  CommandDef convert;
  convert.id = QStringLiteral("make.convert_sheet_parts");
  convert.name = tr("Convert Solids to Sheet Parts…");
  convert.icon = QStringLiteral("solids-to-sheet-parts");
  convert.tooltip = tr("Finds the design's solids that are plates and makes them sheet parts");
  convert.keywords = {QStringLiteral("plate"),       QStringLiteral("panel"),   QStringLiteral("plywood"),
                      QStringLiteral("board"),       QStringLiteral("detect"),  QStringLiteral("recognize"),
                      QStringLiteral("sheet metal"), QStringLiteral("convert"), QStringLiteral("cut list")};
  convert.kind = CommandDef::Kind::Action;
  convert.mode = CommandDef::Mode::Model;
  convert.run = [this] { convertSolidsToSheetParts(); };
  m_registry->add(convert);

  CommandDef sawPlan;
  sawPlan.id = QStringLiteral("make.saw_plan");
  sawPlan.name = tr("Saw Plan…");
  sawPlan.icon = QStringLiteral("saw-plan");
  sawPlan.tooltip = tr("Lays sheet parts out for straight cuts on the fewest sheets, with the steps");
  sawPlan.keywords = {QStringLiteral("circular saw"), QStringLiteral("table saw"),  QStringLiteral("panel saw"),
                      QStringLiteral("cutting plan"), QStringLiteral("cut list"),   QStringLiteral("nesting"),
                      QStringLiteral("plywood"),      QStringLiteral("guillotine"), QStringLiteral("sheet")};
  sawPlan.kind = CommandDef::Kind::Action;
  sawPlan.mode = CommandDef::Mode::Model;
  sawPlan.run = [this] { newSawPlan(); };
  m_registry->add(sawPlan);
}

void MainWindow::hoverSheetPartBodies(const QStringList& bodies) {
  QJsonArray places;
  for (const QString& body : bodies) {
    places.append(QJsonObject{{QStringLiteral("kind"), QStringLiteral("body")},
                              {QStringLiteral("body"), body},
                              {QStringLiteral("occurrence"), bodyOccurrence(body)}});
  }
  hoverNoticePlaces(QStringLiteral("sheet parts"), places, {});
}

void MainWindow::convertSolidsToSheetParts() {
  if (m_mode != Mode::Idle || !canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  QStringList selected;
  for (const QJsonValue& body : selectedModelBodies()) {
    selected << (body.isObject() ? body.toObject().value(QStringLiteral("body")).toString() : body.toString());
  }
  static_cast<void>(
      saw::convertSolids(this, *this, selected, [this](const QStringList& bodies) { hoverSheetPartBodies(bodies); }));
}

void MainWindow::newSawPlan() {
  if (m_mode != Mode::Idle || !canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  const QString uid = saw::editPlan(this, *this, QString(),
                                    [this](const QStringList& bodies) { hoverSheetPartBodies(bodies); });
  if (!uid.isEmpty()) {
    openDrawing(uid);
  }
}

void MainWindow::nestFlatPatterns() {
  if (m_mode != Mode::Idle || !canChangeModel()) {
    showError(changeBlockedReason());
    return;
  }
  QJsonArray rows;
  QList<drawings::NestCutSheet> cutSheets;
  QList<sheetstock::Offcut> offcuts;
  QStringList before; // the cut sheets there are
  try {
    rows = queryObject({{QStringLiteral("query"), QStringLiteral("sheet_metal_list")}})
               .value(QStringLiteral("rows"))
               .toArray();
    for (const QJsonValue& value : queryArray(QStringLiteral("drawings"))) {
      const QJsonObject drawing = value.toObject();
      if (drawing.value(QStringLiteral("kind")).toString() != QStringLiteral("cut_sheet") ||
          drawing.value(QStringLiteral("saw_plan")).toBool()) {
        continue;
      }
      const QString uid = drawing.value(QStringLiteral("drawing")).toVariant().toString();
      before << uid;
      cutSheets.append({uid, drawing.value(QStringLiteral("name")).toString(),
                        queryObject({{QStringLiteral("query"), QStringLiteral("cut_sheet")},
                                     {QStringLiteral("drawing"), uid},
                                     {QStringLiteral("geometry"), false}})});
    }
    offcuts = sheetstock::offcutsOf(queryArray(QStringLiteral("profiles")));
  } catch (const std::exception& e) {
    showError(mitcad::modelMessage(QString::fromUtf8(e.what())));
    return;
  }
  if (rows.isEmpty()) {
    showError(tr("The design has no sheet-metal component to nest."));
    return;
  }
  QStringList selected;
  for (const QJsonValue& body : selectedModelBodies()) {
    selected << (body.isObject() ? body.toObject().value(QStringLiteral("body")).toString() : body.toString());
  }
  const std::optional<drawings::NestChoice> choice =
      drawings::askNestFlatPatterns(this, rows, cutSheets, selected, offcuts, lengthUnit());
  if (!choice) {
    return;
  }
  // Both ways one undo step with the further sheets the parts go on to; a
  // nesting too large for a moment's work shows its progress and Cancel.
  const auto with = [](QJsonObject command, const QJsonObject& fields) {
    for (auto it = fields.begin(); it != fields.end(); ++it) {
      command.insert(it.key(), it.value());
    }
    return command;
  };
  QString uid = choice->cutSheet;
  bool nested = false;
  if (uid.isEmpty()) {
    QJsonObject sheet = choice->sheet;
    if (sheet.value(QStringLiteral("offcut")).isNull()) {
      sheet.remove(QStringLiteral("offcut"));
    }
    QJsonObject result;
    nested = runCommand(with(with({{QStringLiteral("cmd"), QStringLiteral("add_cut_sheet")},
                                   {QStringLiteral("flat"), true},
                                   {QStringLiteral("nest"), true},
                                   {QStringLiteral("bodies"), choice->bodies}},
                                  sheet),
                             choice->nesting),
                        &result);
    uid = result.value(QStringLiteral("drawing")).toVariant().toString();
  } else {
    // The sheet's fields, the parts added and every part nested again.
    nested = runCommands(QJsonArray{with({{QStringLiteral("cmd"), QStringLiteral("edit_cut_sheet")},
                                          {QStringLiteral("drawing"), uid}},
                                         choice->sheet),
                                    QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_cut_sheet_parts")},
                                                {QStringLiteral("drawing"), uid},
                                                {QStringLiteral("flat"), true},
                                                {QStringLiteral("bodies"), choice->bodies}},
                                    with({{QStringLiteral("cmd"), QStringLiteral("nest_cut_sheet")},
                                          {QStringLiteral("drawing"), uid}},
                                         choice->nesting)},
                         tr("Nest Flat Patterns"));
  }
  if (!nested) {
    if (!m_lastCancelled) {
      showError(mitcad::modelMessage(m_lastError));
    }
    return;
  }
  // The sheets the parts lie on: the one asked for and those made for the
  // rest.
  QJsonArray sheets;
  QStringList names;
  int warnings = 0;
  try {
    for (const QJsonValue& value : queryArray(QStringLiteral("drawings"))) {
      const QJsonObject drawing = value.toObject();
      const QString id = drawing.value(QStringLiteral("drawing")).toVariant().toString();
      if (drawing.value(QStringLiteral("kind")).toString() != QStringLiteral("cut_sheet") ||
          drawing.value(QStringLiteral("saw_plan")).toBool() || (id != uid && before.contains(id))) {
        continue;
      }
      const QJsonObject sheet = queryObject({{QStringLiteral("query"), QStringLiteral("cut_sheet")},
                                             {QStringLiteral("drawing"), id},
                                             {QStringLiteral("geometry"), false}});
      sheets.append(sheet);
      names << sheet.value(QStringLiteral("name")).toString(id);
      warnings += static_cast<int>(sheet.value(QStringLiteral("warnings")).toArray().size());
    }
  } catch (const std::exception&) {
  }
  qInfo().noquote() << QStringLiteral("Nest Flat Patterns: %1 part(s) on %2, %3 warning(s)")
                           .arg(choice->count)
                           .arg(names.join(QStringLiteral(", ")))
                           .arg(warnings);
  openDrawing(uid);
  if (warnings == 0) {
    showHint(tr("%1 nested on %2: %3.")
                 .arg(tr("%n Flat Pattern(s)", nullptr, choice->count),
                      tr("%n cut sheet(s)", nullptr, static_cast<int>(sheets.size())), sheetstock::sheetsUsed(sheets)));
  }
}

// A planar face, its body's outline seen along it, or a cylindrical or
// conical one, laid flat at its own size (mitcad#4131); and a face of
// another stored surface the model lays flat by its own test: an oblique
// (eccentric) cone (mitcad#2491), such as a loft's side between circles
// off one axis, which the pick names another kind (mitcad#4205).
bool MainWindow::exportsAsDxf(const SelectionItem& item) const {
  if (item.kind != SelectKind::Face) {
    return false;
  }
  if (item.geometry == QStringLiteral("plane") || item.geometry == QStringLiteral("cylinder") ||
      item.geometry == QStringLiteral("cone")) {
    return true;
  }
  if (item.geometry != QStringLiteral("other")) {
    return false; // a sphere, a torus, a mesh's triangles
  }
  const std::shared_ptr<geometry::Shape> shape = bodyShape(item.owner);
  if (!shape) {
    return false;
  }
  // Every piece of the name, as the model develops them.
  const std::vector<int> pieces = shape->find_faces(item.name.toStdString());
  return !pieces.empty() &&
         std::all_of(pieces.begin(), pieces.end(), [&](int i) { return geometry::develops_flat(shape->face(i)); });
}

QString MainWindow::faceDxfRefusal(const SelectionItem& item) const {
  bool twoWays = item.geometry == QStringLiteral("sphere") || item.geometry == QStringLiteral("torus");
  bool curved = false;
  if (item.geometry == QStringLiteral("other")) {
    // The model's measure (BENDS_TWO_WAYS in core/model-api's
    // cut_sheets.rs): the Gaussian curvature times the square of the
    // face's size above 1e-6, which a sphere's face has near 10. Below it
    // the face bends one way only, but not on a cylinder or a cone (a
    // spline's extrusion), which the model does not lay flat either.
    if (const std::shared_ptr<geometry::Shape> shape = bodyShape(item.owner)) {
      try {
        const geometry::FaceBending bending = geometry::face_bending(*shape, item.name.toStdString());
        twoWays = bending.gaussian * bending.size * bending.size > 1e-6;
        curved = !twoWays;
      } catch (const std::exception& e) {
        qDebug().noquote() << QStringLiteral("Export Face as DXF: the bending of face %1 of %2 not read: %3")
                                  .arg(item.name, item.owner, logname::text(QString::fromUtf8(e.what())));
      }
    }
  }
  if (twoWays) {
    return tr("This face is curved two ways and cannot be laid flat: pick a flat, cylindrical or conical face of "
              "a body.");
  }
  if (curved) {
    return tr("This face is curved, but not as a cylinder or a cone is, so it cannot be laid flat: pick a flat, "
              "cylindrical or conical face of a body.");
  }
  return tr("Pick a flat, cylindrical or conical face of a body.");
}

bool MainWindow::exportFaceDxf(const SelectionItem& face, bool faceOnly) {
  const QString body = face.owner;
  const QString faceName = face.name;
  const QString occurrence = face.occurrence;
  const QString name = bodyName(body);
  const QString suggested = QDir(dialogFolder(DialogGroup::Export)).filePath(name + QStringLiteral(".dxf"));
  // In the design's length unit unless another is chosen (mitcad#1408).
  QString unit = lengthUnit();
  const QString path = dialogSaveDxf(this, tr("Export Face as DXF"), suggested, unit);
  if (path.isEmpty()) {
    return false; // cancelled: a panel stays open
  }
  rememberDialogFolder(DialogGroup::Export, path);
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("export_face_dxf")},
                      {QStringLiteral("body"), body},
                      {QStringLiteral("face"), faceName},
                      {QStringLiteral("path"), path},
                      {QStringLiteral("units"), unit}};
  if (!occurrence.isEmpty()) {
    command.insert(QStringLiteral("occurrence"), occurrence);
  }
  // This face only (mitcad#5281); Body along the face is the model's
  // default and sent as before, as `mitcad-cli pack` sends it.
  if (faceOnly) {
    command.insert(QStringLiteral("outline"), QStringLiteral("face"));
  }
  // The command as sent (mitcad#4263): compared with what `mitcad-cli
  // pack` sends for the same face (pack.rs, item_command).
  qDebug().noquote() << QStringLiteral("Export Face as DXF command: %1").arg(QString::fromUtf8(compactJson(command)));
  QJsonObject result;
  if (!runCommand(command, &result)) {
    sheetWarning(this, tr("Export Face as DXF"), tr("Could not export:\n%1").arg(m_lastError));
    qInfo().noquote() << QStringLiteral("Export of the face of %1 refused: %2").arg(name, logname::text(m_lastError));
    // A face that cannot be laid flat (mitcad#4131): the message paints
    // the face while the pointer is over it (mitcad#3273).
    const QJsonArray places = userPlaces(m_lastModelError);
    if (!places.isEmpty()) {
      showPlacedStatus(m_lastError, NoticeLevel::Error, places);
    }
    return false;
  }
  const QString written = result.value(QStringLiteral("units")).toString(unit);
  // A cylindrical or conical face laid flat at its own size (mitcad#4131).
  const bool laidFlat = result.value(QStringLiteral("laid_flat")).toBool();
  // The face's own outline (mitcad#5281), as the model wrote it.
  const bool alone = !laidFlat && result.value(QStringLiteral("outline")).toString() == QStringLiteral("face");
  const QString what = laidFlat ? QStringLiteral("dxf face %1 of %2 laid flat").arg(faceName, name)
                       : alone  ? QStringLiteral("dxf face %1 of %2 alone").arg(faceName, name)
                                : QStringLiteral("dxf outline of %1 along %2").arg(name, faceName);
  qInfo().noquote() << QStringLiteral("Exported %1: %2, %3 outer and %4 inner loops, %5 x %6 mm, in %7")
                           .arg(path, what)
                           .arg(result.value(QStringLiteral("outer")).toInt())
                           .arg(result.value(QStringLiteral("inner")).toInt())
                           .arg(result.value(QStringLiteral("width")).toDouble())
                           .arg(result.value(QStringLiteral("height")).toDouble())
                           .arg(written);
  if (laidFlat) {
    showHint(tr("Exported the face of %1 laid flat to %2 (in %3).").arg(name, QDir::toNativeSeparators(path), written));
  } else if (alone) {
    showHint(tr("Exported only the selected face of %1 to %2 (in %3).")
                 .arg(name, QDir::toNativeSeparators(path), written));
  } else {
    showHint(tr("Exported the outline of %1 seen along the face to %2 (in %3).")
                 .arg(name, QDir::toNativeSeparators(path), written));
  }
  return true;
}

MakeBodyCard* MainWindow::createMakeCard() {
  auto* card = new MakeBodyCard;
  // The model commands rebuild the card: after its own signal.
  connect(card, &MakeBodyCard::materialChosen, this, [this](const QString& key) {
    afterEventWhenReadable(*this, this, [this, key] { setMakeCardMaterial(key); });
  });
  connect(card, &MakeBodyCard::materialsRequested, this,
          [this] { afterEventWhenReadable(*this, this, [this] { openMakeCardMaterials(); }); });
  connect(card, &MakeBodyCard::printerChosen, this, [this](const QString& key) {
    afterEventWhenReadable(*this, this, [this, key] { setMakeCardProfile(QStringLiteral("printer"), key); });
  });
  connect(card, &MakeBodyCard::processChosen, this, [this](const QString& key) {
    afterEventWhenReadable(*this, this, [this, key] { setMakeCardProfile(QStringLiteral("process"), key); });
  });
  connect(card, &MakeBodyCard::managerRequested, this, [this](const QString& kind, const QString& key) {
    afterEventWhenReadable(*this, this, [this, kind, key] {
      // The Printers or Processes manager on the one chosen (its key names
      // its place), as Send to Slicer's last rows; on none selected for
      // Slicer default. The choice stays.
      qDebug().noquote() << QStringLiteral("Make card %1 manager: %2")
                                .arg(kind, key.isEmpty() ? QStringLiteral("slicer default") : key);
      m_controller->openProfiles(kind, key.contains(QLatin1Char('/')) ? key : QString());
    });
  });
  connect(card, &MakeBodyCard::valueEdited, this, [this](const QString& set, const QString& key, const QJsonValue& value) {
    afterEventWhenReadable(*this, this, [this, set, key, value] { setMakeCardValue(set, key, value, false); });
  });
  connect(card, &MakeBodyCard::addValueRequested, this,
          [this] { afterEventWhenReadable(*this, this, [this] { addMakeCardValue(); }); });
  connect(card, &MakeBodyCard::valueRemoved, this, [this](const QString& set, const QString& key, const QString& name) {
    afterEventWhenReadable(*this, this, [this, set, key, name] { removeMakeCardValue(set, key, name); });
  });
  // Send to Slicer (mitcad#1377), greyed where the command is.
  connect(card, &MakeBodyCard::sendRequested, this,
          [this] { afterEventWhenReadable(*this, this, [this] { sendMakeCardToSlicer(); }); });
  // On the bed and Lay Flat (mitcad#2910).
  connect(card, &MakeBodyCard::orientationChosen, this, [this](const QString& side) {
    afterEventWhenReadable(*this, this, [this, side] { setMakeCardOrientation(side); });
  });
  connect(card, &MakeBodyCard::layFlatRequested, this,
          [this] { afterEventWhenReadable(*this, this, [this] { layMakeCardFlat(); }); });
  // The print appearance's row (mitcad#6169).
  connect(card, &MakeBodyCard::printAppearanceRequested, this,
          [this] { afterEventWhenReadable(*this, this, [this] { editMakeCardPrintAppearance(); }); });
  if (QAction* send = m_registry->action(QStringLiteral("make.print3d"))) {
    card->setSendEnabled(send->isEnabled());
    connect(send, &QAction::changed, card, [card, send] { card->setSendEnabled(send->isEnabled()); });
  }
  return card;
}

void MainWindow::sendMakeCardToSlicer() {
  QString body;
  QString occurrence;
  if (m_mode != Mode::Idle || !selectedBody(m_selection, &body, &occurrence)) {
    return;
  }
  if (modelBusy()) {
    whenIdle(this, [this] { sendMakeCardToSlicer(); });
    return;
  }
  const QString id = QStringLiteral("make.print3d");
  const CommandDef* def = m_registry->find(id);
  if (def == nullptr || !isAvailable(*def)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Make card send to slicer: %1").arg(bodyName(body));
  // The panel's Bodies start from the selection (printStartBodies): the
  // card's body alone, in its occurrence.
  setSelection({SelectionItem{SelectKind::Body, body, QString(), QString(), occurrence}});
  trigger(id);
}

void MainWindow::editMakeCardPrintAppearance() {
  QString body;
  QString occurrence;
  if (m_mode != Mode::Idle || !selectedBody(m_selection, &body, &occurrence)) {
    return;
  }
  if (modelBusy()) {
    whenIdle(this, [this] { editMakeCardPrintAppearance(); });
    return;
  }
  const QString id = QStringLiteral("make.print_appearance");
  const CommandDef* def = m_registry->find(id);
  if (def == nullptr || !isAvailable(*def)) {
    return;
  }
  qInfo().noquote() << QStringLiteral("Make card print appearance: %1").arg(bodyName(body));
  // The tool's faces start from the selection: the card's body.
  setSelection({SelectionItem{SelectKind::Body, body, QString(), QString(), occurrence}});
  trigger(id);
}

void MainWindow::setMakeCardOrientation(const QString& side) {
  QString body;
  QString occurrence;
  if (m_mode != Mode::Idle || !selectedBody(m_selection, &body, &occurrence)) {
    return;
  }
  if (modelBusy()) {
    whenIdle(this, [this, side] { setMakeCardOrientation(side); });
    return;
  }
  // A side down in the body's own coordinates, or none (Automatic): one
  // undo step.
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_print_orientation")},
                      {QStringLiteral("uid"), body}};
  const QVector<double> down = makeCardSideDown(side);
  if (down.size() == 3) {
    command.insert(QStringLiteral("down"), QJsonArray{down.at(0), down.at(1), down.at(2)});
  }
  const QString shown = down.size() == 3 ? side : QStringLiteral("automatic");
  if (runModelCommand(command)) {
    qInfo().noquote() << QStringLiteral("Make card on the bed: %1 (%2)").arg(shown, bodyName(body));
  } else {
    showError(tr("On the bed: %1").arg(mitcad::modelMessage(lastError())));
    qInfo().noquote() << QStringLiteral("Make card on the bed: %1 refused: %2").arg(shown, logname::text(lastError()));
  }
  updateMakeCard();
}

void MainWindow::layMakeCardFlat() {
  QString body;
  QString occurrence;
  if (m_mode != Mode::Idle || !selectedBody(m_selection, &body, &occurrence)) {
    return;
  }
  // A copy: the command below replaces the selection (its items rebuilt
  // from the new snapshot), and a reference into it would dangle.
  const SelectionItem face = m_selection.first();
  if (face.kind != SelectKind::Face || face.geometry != QLatin1String("plane")) {
    return; // the button is greyed then
  }
  if (modelBusy()) {
    whenIdle(this, [this] { layMakeCardFlat(); });
    return;
  }
  // The face as the body's print orientation (its print bed face): one
  // undo step; the export, the plates and Print Analysis lay it so.
  if (runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_print_orientation")},
                       {QStringLiteral("uid"), body},
                       {QStringLiteral("face"), face.name}})) {
    qInfo().noquote() << QStringLiteral("Make card lay flat: %1 (%2)").arg(face.name, bodyName(body));
  } else {
    showError(tr("Lay Flat: %1").arg(mitcad::modelMessage(lastError())));
    qInfo().noquote() << QStringLiteral("Make card lay flat: %1 refused: %2")
                             .arg(face.name, logname::text(lastError()));
  }
  updateMakeCard();
}

void MainWindow::setMakeCardMaterial(const QString& key) {
  QString body;
  QString occurrence;
  if (!selectedBody(m_selection, &body, &occurrence)) {
    return;
  }
  const QString project = projectFolder();
  const QVector<LibraryItem> items = queryLibraryItems(model(), QStringLiteral("material"), project);
  const LibraryItem* found = findItem(items, key);
  if (found == nullptr) {
    updateMakeCard();
    return;
  }
  if (!canChangePrintSettings()) {
    showError(changeBlockedReason());
    return;
  }
  // Given as Send to Slicer's material rows and the Material tool give it
  // (mitcad#1411, bodyMaterialCommands): a library's or the project's
  // material copied into the design by the same command, an appearance set
  // by hand that the material does not offer asked about (Replace, Keep or
  // Cancel); one undo step, "Set Material of Body1".
  const LibraryItem item = *found;
  QJsonArray bodyRows;
  QJsonArray designMaterials;
  try {
    bodyRows = queryArray(QStringLiteral("bodies"));
    designMaterials = queryArray(QStringLiteral("materials"));
  } catch (const std::exception&) {
    // No appearance set by hand is known: none is asked about.
  }
  const QStringList offered = materialAppearances(designFields(item, designMaterials, QJsonObject()));
  const BodyMaterialCommands assignment = bodyMaterialCommands(this, &item, offered, bodyRows, {body}, project);
  if (assignment.cancelled || assignment.commands.isEmpty()) {
    updateMakeCard();
    return;
  }
  const QJsonArray& commands = assignment.commands;
  const bool done = commands.size() == 1 ? runModelCommand(commands.first().toObject())
                                         : runModelCommands(commands, tr("Material"));
  const QString id = item.designId().isEmpty() ? item.id : item.designId();
  if (done) {
    rememberRecentMaterial(item.place, item.key());
    qInfo().noquote() << QStringLiteral("Make card material of %1: %2").arg(bodyName(body), id);
    qInfo().noquote()
        << QStringLiteral("Material %1 set for 1 body(ies), appearance %2").arg(id, assignment.appearance);
  } else {
    showError(tr("Material: %1").arg(mitcad::modelMessage(lastError())));
    qInfo().noquote() << QStringLiteral("Make card material refused: %1").arg(logname::text(lastError()));
  }
  updateMakeCard();
}

void MainWindow::openMakeCardMaterials() {
  QString body;
  QString occurrence;
  if (m_controller == nullptr || !selectedBody(m_selection, &body, &occurrence)) {
    return;
  }
  // The Materials window on the body's material, as Send to Slicer's
  // material rows' Edit materials… opens it.
  qInfo().noquote() << QStringLiteral("Make card Edit materials… of %1 (%2)")
                           .arg(m_makeCard != nullptr ? m_makeCard->data().material : QString(), bodyName(body));
  m_controller->openMaterialsOf({body});
}

void MainWindow::setMakeCardProfile(const QString& kind, const QString& key) {
  QString body;
  QString occurrence;
  if (!selectedBody(m_selection, &body, &occurrence)) {
    return;
  }
  const QString project = projectFolder();
  const QVector<LibraryItem> items = queryLibraryItems(model(), kind, project);
  const LibraryItem* item = findItem(items, key);
  if (item == nullptr) {
    updateMakeCard();
    return;
  }
  // The printer for the whole design, on its root as the Printers manager
  // and Send to Slicer choose it; the process for the body. A library's
  // item is copied into the design in the same undo step (`set_property`
  // with its `library`, mitcad#655): one step either way.
  const bool printer = kind == QLatin1String("printer");
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                      {QStringLiteral("owner"), printer ? QStringLiteral("C0") : body},
                      {QStringLiteral("set"), printer ? QStringLiteral("Print Printer") : QStringLiteral("Print Process")},
                      {QStringLiteral("key"), QStringLiteral("profile")}};
  nameItem(command, *item, project, QStringLiteral("value"));
  const QString plain = printer ? tr("Printer") : tr("Process");
  const QString name = item->name;
  if (runModelCommand(command)) {
    qInfo().noquote() << QStringLiteral("Make card %1 set: %2").arg(plain, name);
  } else {
    showError(tr("%1: %2").arg(plain, mitcad::modelMessage(lastError())));
    qInfo().noquote() << QStringLiteral("Make card %1: %2 refused: %3").arg(plain, name, logname::text(lastError()));
  }
  updateMakeCard();
}

bool MainWindow::setMakeCardValue(const QString& set, const QString& key, const QJsonValue& value, bool added) {
  QString body;
  QString occurrence;
  if (!selectedBody(m_selection, &body, &occurrence) || m_makeCard == nullptr) {
    return false;
  }
  const PrintKeyTable& keys = m_makeCard->keys();
  const PrintKey* printKey = keys.find(key);
  const QString plain = printKey != nullptr ? printKey->name : key;
  const QString shown = printKey != nullptr ? printValueText(*printKey, value) : value.toVariant().toString();
  // On the body itself, whichever level gave the value shown: one undo
  // step.
  const auto command = [&body, &set](const QString& name, const QJsonValue& to) {
    return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                       {QStringLiteral("owner"), body},
                       {QStringLiteral("set"), set == QLatin1String("printer") ? QStringLiteral("Print Printer")
                                                                              : QStringLiteral("Print Process")},
                       {QStringLiteral("key"), name},
                       {QStringLiteral("value"), to}};
  };
  // 100 % infill in a pattern that does not work at it brings the stand-in
  // in the same step (mitcad#7719), set first: the pair is never set.
  const PrintKey* pattern = keys.fullInfillPattern();
  const QJsonValue before = m_makeCard->data().pattern;
  const QJsonValue standIn =
      pattern != nullptr ? fullInfillStandIn(*pattern, key, value, before, m_makeCard->data().dialect)
                         : QJsonValue(QJsonValue::Undefined);
  const bool done = standIn.isUndefined()
                        ? runModelCommand(command(key, value))
                        : runModelCommands({command(pattern->key, standIn), command(key, value)}, tr("Set %1").arg(plain));
  if (done) {
    qInfo().noquote() << QStringLiteral("Make card %1 %2: %3")
                             .arg(plain, added ? QStringLiteral("added") : QStringLiteral("set"), shown);
  } else {
    showError(tr("%1: %2").arg(plain, mitcad::modelMessage(lastError())));
    qInfo().noquote() << QStringLiteral("Make card %1: %2 refused: %3").arg(plain, shown, logname::text(lastError()));
    m_makeCard->reset(); // the value the body still has
  }
  updateMakeCard();
  if (done && !standIn.isUndefined()) {
    qInfo().noquote() << QStringLiteral("Make card %1 set with it: %2")
                             .arg(pattern->name, printValueText(*pattern, standIn));
    showStatus(fullInfillNote(*pattern, before), NoticeLevel::Information);
  }
  return done;
}

void MainWindow::addMakeCardValue() {
  QString body;
  QString occurrence;
  if (!selectedBody(m_selection, &body, &occurrence) || m_makeCard == nullptr) {
    return;
  }
  if (modelBusy()) {
    whenIdle(this, [this] { addMakeCardValue(); });
    return;
  }
  // The settings the body can take as its own, grouped and named as the
  // Properties window shows them, with what it prints with now.
  QVector<PrintValueChoice> choices;
  try {
    const PrintKeyTable keys(query({{QStringLiteral("query"), QStringLiteral("print_keys")}}).toObject());
    QJsonObject settingsQuery{{QStringLiteral("query"), QStringLiteral("print_settings")},
                              {QStringLiteral("body"), body}};
    if (!occurrence.isEmpty()) {
      settingsQuery.insert(QStringLiteral("occurrence"), occurrence);
    }
    choices = printValueChoices(keys, query(settingsQuery).toObject());
  } catch (const std::exception& e) {
    showError(mitcad::modelMessage(e.what()));
    return;
  }
  // Without the pending one: it is on the card already.
  const QString pendingKey = m_makeCard->pending().key;
  choices.erase(std::remove_if(choices.begin(), choices.end(),
                               [&pendingKey](const PrintValueChoice& choice) { return choice.key == pendingKey; }),
                choices.end());
  const QString name = bodyName(body);
  auto* picker = new PrintValuePicker(name, choices, this);
  picker->setAttribute(Qt::WA_DeleteOnClose);
  connect(picker, &QDialog::accepted, this, [this, picker, body] {
    const PrintValueChoice* chosen = picker->chosen();
    if (chosen == nullptr) {
      return;
    }
    const PrintValueChoice choice = *chosen;
    qDebug().noquote() << QStringLiteral("Add print value chose %1").arg(choice.key);
    QTimer::singleShot(0, this, [this, choice, body] {
      QString selected;
      QString selectedOccurrence;
      if (!selectedBody(m_selection, &selected, &selectedOccurrence) || selected != body || m_makeCard == nullptr) {
        return; // the selection moved on meanwhile
      }
      if (choice.value.isUndefined()) {
        // Nothing to start from (the slicer's default): a row to type or
        // choose it in, set then. The pattern of 100 % infill has its row
        // already (mitcad#7719).
        if (!m_makeCard->shows(choice.key)) {
          MakeCardValue pending;
          pending.set = choice.set;
          pending.key = choice.key;
          pending.name = choice.name;
          m_makeCard->addPending(pending);
        }
        qInfo().noquote() << QStringLiteral("Make card %1 added: no value yet").arg(choice.name);
      } else if (!setMakeCardValue(choice.set, choice.key, choice.value, true)) {
        return; // at the value it prints with now: one undo step
      }
      focusMakeCardValue(m_makeCard, choice.key, [this] {
        // Where its fields are now (UI tests): the pending row changes no
        // summary, which logs them otherwise.
        logMakeCardPlaces(m_makeCard, 300, [this] { logSelectionCardSections(); });
      });
    });
  });
  // A sheet on the window, the AppKit frontend's too (mitcad#1353).
  openDialog(picker);
}

void MainWindow::removeMakeCardValue(const QString& set, const QString& key, const QString& name) {
  QString body;
  QString occurrence;
  if (!selectedBody(m_selection, &body, &occurrence)) {
    return;
  }
  // Off the body: the value it inherits (an occurrence's, a component's or
  // the profile's) applies again; one undo step.
  if (runModelCommand({{QStringLiteral("cmd"), QStringLiteral("remove_property")},
                       {QStringLiteral("owner"), body},
                       {QStringLiteral("set"), set == QLatin1String("printer") ? QStringLiteral("Print Printer")
                                                                              : QStringLiteral("Print Process")},
                       {QStringLiteral("key"), key}})) {
    qInfo().noquote() << QStringLiteral("Make card %1 removed").arg(name);
  } else {
    showError(tr("%1: %2").arg(name, mitcad::modelMessage(lastError())));
    qInfo().noquote() << QStringLiteral("Make card %1: removing refused: %2").arg(name, logname::text(lastError()));
  }
  updateMakeCard();
}

void MainWindow::updateMakeCard() {
  if (m_makeCard == nullptr || m_ribbon == nullptr) {
    return; // before the idle page is made
  }
  QString body;
  QString occurrence;
  const bool shown = m_mode == Mode::Idle && makeTabShown(m_ribbon) &&
                     selectedBody(m_selection, &body, &occurrence) && m_snapshot.bodies.contains(body);
  if (!shown) {
    if (m_makeCard->isVisible()) {
      m_makeCard->setVisible(false);
    }
    if (m_loggedMakeCard != QStringLiteral("none")) {
      m_loggedMakeCard = QStringLiteral("none");
      qDebug().noquote() << QStringLiteral("Make card: none");
    }
    return;
  }
  if (modelBusy()) {
    return; // as it is until the model is idle
  }
  MakeCardData card;
  card.body = bodyName(body);
  card.dialect = designDialect();
  // How it lies on the bed (mitcad#2910): its print orientation, and the
  // planar face of it selected, which Lay Flat lays it on.
  {
    const DocumentSnapshot::Body shownBody = m_snapshot.bodies.value(body);
    if (!shownBody.printBedFace.isEmpty()) {
      card.orientation = QStringLiteral("face");
    } else if (shownBody.printDown.size() == 3) {
      card.orientation = QStringLiteral("down");
      card.down = shownBody.printDown;
    }
    card.orientationError = card.orientation.isEmpty() ? QString() : shownBody.printBedError;
    if (shownBody.printDepth > 0.0) {
      card.printDepth = cmd::lengthText(shownBody.printDepth, *this); // mitcad#6169
    }
    const SelectionItem& item = m_selection.first();
    if (item.kind == SelectKind::Face && item.geometry == QLatin1String("plane")) {
      card.selectedFace = item.name;
    }
  }
  try {
    QJsonObject target{{QStringLiteral("body"), body}};
    if (!occurrence.isEmpty()) {
      target.insert(QStringLiteral("occurrence"), occurrence);
    }
    QJsonObject materialQuery = target;
    materialQuery.insert(QStringLiteral("query"), QStringLiteral("body_material"));
    const QJsonObject material = query(materialQuery).toObject();
    // Shown: a built-in one translated (mitcad#1689).
    card.material = shownMaterialName(text(material, "id"), text(material, "name"));
    card.materialId = text(material, "id");
    card.materialLevel = text(material, "source");
    // The materials as Send to Slicer's material rows list them
    // (mitcad#1411, materialPickerRows): the design's and the libraries',
    // under where they live; the body's by its key.
    const QString project = projectFolder();
    const QVector<LibraryItem> materialItems = queryLibraryItems(model(), QStringLiteral("material"), project);
    card.materials = materialPickerRows(materialItems);
    if (const LibraryItem* item = findDesignCopy(materialItems, card.materialId)) {
      card.materialKey = item->key();
    } else if (!card.materialId.isEmpty()) {
      card.materialKey = QStringLiteral("design/") + card.materialId;
    }
    QJsonObject settingsQuery = target;
    settingsQuery.insert(QStringLiteral("query"), QStringLiteral("print_settings"));
    const QJsonObject settings = query(settingsQuery).toObject();
    const auto profile = [&settings](const char* layer, QString* name, QString* id, QString* level, QString* owner) {
      const QJsonObject chosen = settings.value(QLatin1String(layer)).toObject().value(QStringLiteral("profile")).toObject();
      *name = chosen.isEmpty() ? tr("Slicer default") : text(chosen, "name");
      *id = text(chosen, "id");
      *level = text(chosen, "level");
      *owner = text(chosen, "owner_name");
    };
    QString printerId;
    QString processId;
    profile("printer", &card.printer, &printerId, &card.printerLevel, &card.printerOwner);
    profile("process", &card.process, &processId, &card.processLevel, &card.processOwner);
    // The printers and processes as Send to Slicer's pickers list them
    // (mitcad#1239, profilePickerRows): the design's and the libraries',
    // the printers under their vendors, the processes under their
    // printers, the body's printer's first (mitcad#1216). The ones it
    // prints with by their keys ("<place>/<id>"), a library's by its row.
    const QVector<LibraryItem> printerItems = queryLibraryItems(model(), QStringLiteral("printer"), project);
    const QVector<LibraryItem> processItems = queryLibraryItems(model(), QStringLiteral("process"), project);
    const auto keyOf = [](const QVector<LibraryItem>& items, const QString& designId) -> QString {
      if (const LibraryItem* item = findDesignCopy(items, designId)) {
        return item->key();
      }
      return designId.isEmpty() ? QString() : QStringLiteral("design/") + designId;
    };
    card.printerId = keyOf(printerItems, printerId);
    card.processId = keyOf(processItems, processId);
    QStringList bodyPrinter;
    if (const LibraryItem* printerItem = findDesignCopy(printerItems, printerId)) {
      bodyPrinter = printerNames(*printerItem);
    }
    card.printers = profilePickerRows(printerItems, QStringLiteral("printer"));
    card.processes = profilePickerRows(processItems, QStringLiteral("process"), bodyPrinter);
    if (m_makeCard->keys().isEmpty()) {
      m_makeCard->setKeys(
          PrintKeyTable(query({{QStringLiteral("query"), QStringLiteral("print_keys")}}).toObject()));
    }
    // The values that differ from the profiles: those set on a level; and
    // what the body prints its sparse infill with, whatever gives it
    // (mitcad#7719).
    const PrintKey* pattern = m_makeCard->keys().fullInfillPattern();
    QJsonObject patternEntry;
    for (const char* layer : {"printer", "process"}) {
      const QJsonArray values =
          settings.value(QLatin1String(layer)).toObject().value(QStringLiteral("values")).toArray();
      for (const QJsonValue& value : values) {
        const QJsonObject entry = value.toObject();
        if (pattern != nullptr && text(entry, "key") == pattern->key) {
          patternEntry = entry;
          card.pattern = entry.value(QStringLiteral("value"));
        } else if (pattern != nullptr && text(entry, "key") == pattern->fullInfill.density) {
          card.density = entry.value(QStringLiteral("value"));
        }
        if (text(entry, "from") != QLatin1String("property")) {
          continue;
        }
        MakeCardValue row;
        row.set = QString::fromLatin1(layer);
        row.key = text(entry, "key");
        row.name = text(entry, "name");
        row.text = text(entry, "text");
        row.level = text(entry, "level");
        row.owner = text(entry, "owner_name");
        row.value = entry.value(QStringLiteral("value"));
        card.values.append(row);
      }
    }
    card.fullZone = hasFullInfillZone(settings);
    // At 100 % the pattern has its row wherever it comes from, after the
    // density's (else last).
    if (pattern != nullptr && pattern->fullInfillLimits(card.dialect) &&
        (isFullInfill(card.density) || card.fullZone) &&
        std::none_of(card.values.cbegin(), card.values.cend(),
                     [pattern](const MakeCardValue& value) { return value.key == pattern->key; })) {
      MakeCardValue row;
      row.set = pattern->set;
      row.key = pattern->key;
      row.name = pattern->name;
      row.value = card.pattern;
      row.text = patternEntry.isEmpty() ? tr("Slicer default") : text(patternEntry, "text");
      row.fullInfill = true;
      if (text(patternEntry, "from") == QLatin1String("plate")) {
        row.level = QStringLiteral("plate");
        row.owner = text(patternEntry, "owner_name");
      } else {
        row.profile = text(patternEntry, "profile_name");
      }
      const auto density = std::find_if(card.values.cbegin(), card.values.cend(), [pattern](const MakeCardValue& value) {
        return value.key == pattern->fullInfill.density;
      });
      card.values.insert(density == card.values.cend() ? density : density + 1, row);
    }
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("Make card: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return;
  }
  m_makeCard->setData(card);
  if (!m_makeCard->isVisible()) {
    m_makeCard->setVisible(true);
  }
  const QString logged = makeCardSummary(card);
  // The face selected too (mitcad#2910): Lay Flat is greyed without one,
  // so its place is logged again when the selection goes from the body to
  // a face of it.
  const QString loggedKey = logged + QLatin1Char('\n') + card.selectedFace;
  if (loggedKey != m_loggedMakeCard) {
    m_loggedMakeCard = loggedKey;
    qDebug().noquote() << QStringLiteral("Make card: %1").arg(logged);
    // Its pickers' rows under their headings (mitcad#1216, mitcad#1239).
    qDebug().noquote() << QStringLiteral("Make card printers: %1").arg(makeCardChoiceList(card.printers));
    qDebug().noquote() << QStringLiteral("Make card processes: %1").arg(makeCardChoiceList(card.processes));
    // Where its fields are, once laid out (UI tests).
    logMakeCardPlaces(m_makeCard, 300, [this] { logSelectionCardSections(); });
  }
}

void MainWindow::updateMakeMarkers() {
  if (m_ribbon == nullptr || m_controller == nullptr) {
    return;
  }
  QHash<QString, QString> markers;
  if (makeTabShown(m_ribbon)) {
    if (modelBusy()) {
      return; // as they are until the model is idle
    }
    try {
      for (const QJsonValue& value :
           query({{QStringLiteral("query"), QStringLiteral("make_differences")}}).toArray()) {
        const QJsonObject body = value.toObject();
        QStringList what;
        if (!body.value(QStringLiteral("material")).isNull()) {
          what << tr("Own material: %1").arg(text(body, "material"));
        }
        QStringList print;
        for (const QJsonValue& name : body.value(QStringLiteral("print")).toArray()) {
          print << name.toString();
        }
        if (!print.isEmpty()) {
          what << tr("Own print settings: %1").arg(print.join(QStringLiteral(", ")));
        }
        markers.insert(text(body, "body"), what.join(QLatin1Char('\n')));
      }
    } catch (const std::exception& e) {
      qDebug().noquote() << QStringLiteral("Browser Make markers: %1").arg(logname::text(QString::fromUtf8(e.what())));
      return;
    }
  }
  m_controller->browser()->setMakeMarkers(markers);
}

} // namespace mitcad
