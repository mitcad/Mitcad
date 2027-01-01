// SPDX-License-Identifier: MIT
#include "CommandSession.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <iterator>
#include <limits>
#include <optional>
#include <set>
#include <string>
#include <memory>
#include <utility>

#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <Bnd_Box.hxx>
#include <TopLoc_Location.hxx>

#include <QApplication>
#include <QEvent>
#include <QFocusEvent>
#include <QJsonArray>
#include <QKeyEvent>
#include <QKeySequence>
#include <QLineEdit>
#include <QMouseEvent>
#include <QPointF>
#include <QPointer>
#include <QRegularExpression>
#include <QScopeGuard>
#include <QScopedValueRollback>
#include <QSet>
#include <QWheelEvent>
#include <QWidget>
#include <QtLogging>

#include "../library/PlacedLooks.hpp"
#include "../mcp/LogNames.hpp"
#include "../mcp/LogRing.hpp"
#include "../sketch/SketchConflict.hpp"
#include "../sketch/SketchModel.hpp"
#include "../view/SelectionLook.hpp"
#include "Appearances.hpp"
#include "Diagnostics.hpp"
#include "DisplayMeshes.hpp"
#include "HybridAssembly.hpp"
#include "InputPicks.hpp"
#include "DefaultDistance.hpp"
#include "EditedRows.hpp"
#include "EndingStep.hpp"
#include "GlassCard.hpp"
#include "Json.hpp"
#include "LengthUnits.hpp"
#include "ManipulatorOverlay.hpp"
#include "MissingInputs.hpp"
#include "ModelBusy.hpp"
#include "ModelMessages.hpp"
#include "ModelShapes.hpp"
#include "ModelWorker.hpp"
#include "Numbers.hpp"
#include "Dialogs.hpp"
#include "ParameterField.hpp"
#include "ParameterNameDialog.hpp"
#include "ParameterSuggest.hpp"
#include "PreviewBodies.hpp"
#include "PanelDefaults.hpp"
#include "PointingMarker.hpp"
#include "RememberedValues.hpp"
#include "NoticeLevel.hpp"
#include "KeyPosition.hpp"
#include "ModelMessages.hpp"
#include "NoticePlaces.hpp"
#include "TestSync.hpp"
#include "ShownTargets.hpp"
#include "Theme.hpp"

namespace mitcad {
namespace {

// Whether the command has note rows (InputDef::Type::Note): a sketch
// command's rows may tell what its preview found (mitcad#5917: Check
// Sketch's places), so they follow the preview's answer.
bool hasNoteRows(const CommandDef& def) {
  return std::any_of(def.inputs.begin(), def.inputs.end(),
                     [](const InputDef& input) { return input.type == InputDef::Type::Note; });
}

// Logs the text an input has now. One kept from agents (Add Comment's
// Comment, InputDef::privateFromAgents) is whole in the log, but an agent's
// ui_log gets the line without it (mitcad#6274).
void logInputText(const CommandDef& def, const InputDef& input, const QString& text) {
  const QString which = QStringLiteral("%1 %2: ").arg(def.name, input.label);
  if (input.privateFromAgents) {
    mcp::logWithheld(which, text, QtDebugMsg);
  } else {
    qDebug().noquote() << which + text;
  }
}

// The command that takes an edit's roll-back away: undo while it is the last
// step, else the marker moved back to `marker`.
QJsonObject rollForwardCommand(CommandHost& host, int marker) {
  QString last;
  try {
    last = host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
               .value(QStringLiteral("undo"))
               .toString();
  } catch (const std::exception&) {
    // Moves the marker back.
  }
  return last == QStringLiteral("Move Timeline Marker")
             ? UndoSteps::dropCommand()
             : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_marker")}, {QStringLiteral("position"), marker}};
}

// At most this long from the first pending input, even during a held drag.
constexpr int kPreviewDelayMs = 150;
// This long without another pick, the picks of an input previewed on their
// pause are previewed (InputDef::previewOnPause, mitcad#7526): longer than
// the time between two quick clicks at places apart.
constexpr int kPicksPauseMs = 500;
// While a drag of Section Analysis' handle moves its plane (mitcad#3662):
// about a frame. The window coalesces the planes to the newest one while it
// cuts an older one (CommandHost::showDraggedSection), so the preview timer's
// 150 ms only held the cut back behind the handle.
constexpr int kSectionDragDelayMs = 30;
// For tools/ui-section-drag-release-test.sh (mitcad#7137), 0 otherwise.
// MITCAD_TEST_SECTION_ANSWER_DELAY_MS: how long at least the panel's answers
// come after a section's drag moved or ended, as from a slow model, so that
// a round lands between the release and its answer.
int testSectionAnswerDelayMs() {
  static const int delay = qEnvironmentVariableIntValue("MITCAD_TEST_SECTION_ANSWER_DELAY_MS");
  return delay;
}
// MITCAD_TEST_SECTION_ANSWER_FAILS=n: whether the answer now asked for, the
// n-th after a release, fails.
bool testSectionAnswerFails() {
  static int left = qEnvironmentVariableIntValue("MITCAD_TEST_SECTION_ANSWER_FAILS");
  return left > 0 && --left == 0;
}
// Previews kept per command.
constexpr int kCachedPreviews = 24;
// A preview shown in the interactive tier is meshed in the final one once
// no input changed for this long and no drag goes on (mitcad#635).
constexpr int kRefineDelayMs = 250;
// A held drag of a motion's handle (CommandDef::dragMotion, mitcad#838)
// that rests this long asks for the exact preview of where it is.
constexpr int kMotionPauseMs = 250;
// (mitcad#1788) A preview that has computed this long when a value is
// typed is dropped for the new one: a quicker one is kept, so that values
// stepped faster than it computes still show their intermediate result
// (mitcad#1407), and a slow one would only hold the new value back. A value
// typed earlier drops it once it has computed this long (mitcad#5452).
constexpr qint64 kDropPreviewAfterMs = 2000;
// kDropPreviewAfterMs, or for a UI test whose held preview stands for a
// quick one that steps outrun (mitcad#1407),
// not for a slow one, the milliseconds in MITCAD_TEST_DROP_PREVIEW_MS.
qint64 dropPreviewAfterMs() {
  static const qint64 ms = [] {
    bool ok = false;
    const int test = qEnvironmentVariableIntValue("MITCAD_TEST_DROP_PREVIEW_MS", &ok);
    return ok && test > 0 ? static_cast<qint64>(test) : kDropPreviewAfterMs;
  }();
  return ms;
}
// How long after an agent changed the panel its third button takes no press
// (noteAgentChange, mitcad#7113), or for a UI test, whose click comes later
// than that on a loaded machine, the milliseconds in
// MITCAD_TEST_AGENT_HOLD_MS.
int agentHoldMs() {
  constexpr int kAgentHoldMs = 500;
  bool ok = false;
  const int test = qEnvironmentVariableIntValue("MITCAD_TEST_AGENT_HOLD_MS", &ok);
  return ok && test > 0 ? test : kAgentHoldMs;
}
constexpr double kDegreesPerRadian = 57.29577951308232;
// A degree as the model reads "°" (pi / 180, mitcad#3098).
constexpr double kRadiansPerDegree = 3.14159265358979323846 / 180.0;

// A failed command's inputs: the error's ring colour (mitcad#1041).
const QColor kFailedColor = viewColor(ColorRole::PreviewFailed, false);
// What an inspection points at, apart from the inputs' colours.
const QColor kTargetColor = viewColor(ColorRole::PreviewTarget, false);

// The level of a preview that built (mitcad#1040): a warning when it built
// with warnings (or the model's warning notices), else information.
NoticeLevel okLevel(const QJsonObject& report) {
  if (!report.value(QStringLiteral("warnings")).toArray().isEmpty()) {
    return NoticeLevel::Warning;
  }
  return worstNoticeLevel(report.value(QStringLiteral("notices")).toArray(), NoticeLevel::Information) ==
                 NoticeLevel::Warning
             ? NoticeLevel::Warning
             : NoticeLevel::Information;
}

// "faces, planes" for the log.
QString selectFilterText(SelectFilter filter) {
  QStringList names;
  for (unsigned bit = 1; bit != 0 && bit <= static_cast<unsigned>(SelectKind::Feature); bit <<= 1) {
    const auto kind = static_cast<SelectKind>(bit);
    if (filter.testFlag(kind)) {
      names << SelectionItem::kindName(kind, 2);
    }
  }
  return names.isEmpty() ? QStringLiteral("nothing") : names.join(QStringLiteral(", "));
}

struct InspectionShape {
  SelectionItem item;
  TopoDS_Shape shape;
  mutable TopoDS_Shape copy;
  mutable bool copied = false;
};

// This context lives only inside the document's inspection worker job.
// Placements and picked shapes were resolved while the UI owned the
// document; calculations use private geometry copies, never the window.
class WorkerInspectionContext final : public CommandContext {
public:
  WorkerInspectionContext(const Document& document, std::vector<InspectionShape> shapes, QJsonObject explode)
      : m_document(document), m_shapes(std::move(shapes)), m_explode(std::move(explode)) {}

  // As the window showed it when the job started (mitcad#2328).
  QJsonObject shownExplode() const override { return m_explode; }

  QJsonValue query(const QJsonObject& request) const override {
    const QJsonDocument answer = parseJson(m_document.query(rustStr(compactJson(request))));
    return answer.isArray() ? QJsonValue(answer.array()) : QJsonValue(answer.object());
  }

  std::shared_ptr<geometry::Shape> bodyShape(const QString& uid) const override {
    return m_document.body_shape(uid.toStdString());
  }

  TopoDS_Shape itemShape(const SelectionItem& item) const override {
    for (const InspectionShape& snapshot : m_shapes) {
      if (snapshot.item != item) { continue; }
      if (!snapshot.copied) {
        if (!snapshot.shape.IsNull()) {
          BRepBuilderAPI_Copy copier(snapshot.shape, true, false);
          snapshot.copy = copier.Shape();
        }
        snapshot.copied = true;
      }
      return snapshot.copy;
    }
    return TopoDS_Shape();
  }

  TopoDS_Shape analysisShape(const QJsonObject& request) const override {
    const auto shape = m_document.analysis_shape(rustStr(compactJson(request)));
    return shape ? shape->occt() : TopoDS_Shape();
  }

private:
  const Document& m_document;
  std::vector<InspectionShape> m_shapes;
  QJsonObject m_explode;
};

// A number without trailing zeros.
QString plain(double value, int decimals) {
  QString text = QString::number(value, 'f', decimals);
  if (text.contains(QLatin1Char('.'))) {
    while (text.endsWith(QLatin1Char('0'))) {
      text.chop(1);
    }
    if (text.endsWith(QLatin1Char('.'))) {
      text.chop(1);
    }
  }
  return text == QStringLiteral("-0") ? QStringLiteral("0") : text;
}

// A dragged value's number (`number`, in the unit shown, one of which is
// `size` mm or radians as the model reads it) with `decimals` decimals, or
// more where so few would read past the handle's minimum or maximum
// (mitcad#3098: a ring parked at a joint's limit of 179.996 degrees writes
// 179.996°, not 180°, which the joint would refuse).
QString boundedNumber(double number, int decimals, double size, double minimum, double maximum) {
  QString text = plain(number, decimals);
  for (int more = decimals + 1; more <= 15; ++more) {
    const double read = text.toDouble() * size;
    if (read >= minimum && read <= maximum) {
      break;
    }
    text = plain(number, more);
  }
  return text;
}

// A sketch command's `warnings` (mitcad#232).
QStringList answerWarnings(const QJsonObject& answer) {
  // In plain words (mitcad#1612); `warnings` keeps the agents' texts.
  return shownTexts(answer, QStringLiteral("warnings"), QStringLiteral("warning_messages"));
}

// Warnings for a preview's log line: ", warning: a; b", or nothing.
QString warningsLog(const QStringList& warnings) {
  return warnings.isEmpty() ? QString() : QStringLiteral(", warning: ") + warnings.join(QStringLiteral("; "));
}

// A sketch command's `notes` (mitcad#1234: the curves of an offset that
// vanish at its distance), information beside the warnings.
QStringList answerNotes(const QJsonObject& answer) {
  // In plain words (mitcad#1612); `notes` keeps the agents' texts.
  return shownTexts(answer, QStringLiteral("notes"), QStringLiteral("note_messages"));
}

// Notes for a preview's log line: ", note: a; b", or nothing.
QString notesLog(const QStringList& notes) {
  return notes.isEmpty() ? QString() : QStringLiteral(", note: ") + notes.join(QStringLiteral("; "));
}

// How a handle's value box steps (mitcad#2327): as the input's panel field
// does (CommandPanel::createRow), its kind, its name in the log and its
// minimum, above it or at it as in the input's state `scope` (mitcad#3850).
ParameterFieldOptions valueBoxSteps(const QString& command, const InputDef& input, const CommandState& scope) {
  ParameterFieldOptions options;
  options.kind = input.valueKind == ValueKind::Angle      ? ParameterKind::Angle
                 : input.valueKind == ValueKind::Unitless ? ParameterKind::Unitless
                 : input.valueKind == ValueKind::Ratio    ? ParameterKind::Ratio
                                                          : ParameterKind::Length;
  options.label = QStringLiteral("%1 %2").arg(command, input.label);
  options.steps = true;
  options.stepLimit = input.stepLimitIn(scope);
  return options;
}

// The tones of a preview's made bodies (CommandDef::previewTone,
// mitcad#2691): a part that joins pieces in a tone of its own, the pieces
// in two tones as on a chessboard, by where their boxes start along each
// axis (the pieces of a body cut in a grid), so that two pieces side by
// side differ. Gives the tones as the log reads them, "<uid> piece 1",
// "<uid> piece 2", "<uid> part".
QStringList assignPreviewTones(std::vector<BodyDisplay>& bodies,
                               const std::function<CommandDef::PreviewTone(const QString&)>& toneOf) {
  struct Piece {
    std::size_t index;
    gp_XYZ low;
  };
  std::vector<Piece> pieces;
  for (std::size_t i = 0; i < bodies.size(); ++i) {
    BodyDisplay& body = bodies[i];
    if (body.style != BodyDisplay::Style::New || !body.shape) {
      continue;
    }
    const CommandDef::PreviewTone tone = toneOf(QString::fromStdString(body.uid));
    if (tone == CommandDef::PreviewTone::Part) {
      body.tone = 2;
    } else if (tone == CommandDef::PreviewTone::Piece) {
      Bnd_Box box;
      BRepBndLib::Add(body.shape->occt().Moved(body.placement), box);
      if (!box.IsVoid()) {
        pieces.push_back({i, box.CornerMin().XYZ()});
      }
    }
  }
  // A piece's place in the grid along an axis: how many distinct starts
  // come before its own.
  constexpr double kSame = 1e-3; // mm
  std::vector<int> places(pieces.size(), 0);
  for (int axis = 1; axis <= 3; ++axis) {
    std::vector<double> starts;
    for (const Piece& piece : pieces) {
      starts.push_back(piece.low.Coord(axis));
    }
    std::sort(starts.begin(), starts.end());
    std::vector<double> distinct;
    for (const double start : starts) {
      if (distinct.empty() || start - distinct.back() > kSame) {
        distinct.push_back(start);
      }
    }
    for (std::size_t k = 0; k < pieces.size(); ++k) {
      const double start = pieces[k].low.Coord(axis);
      places[k] += static_cast<int>(std::count_if(distinct.begin(), distinct.end(),
                                                  [start](double other) { return other < start - kSame; }));
    }
  }
  for (std::size_t k = 0; k < pieces.size(); ++k) {
    bodies[pieces[k].index].tone = places[k] % 2;
  }
  QStringList shown;
  for (const BodyDisplay& body : bodies) {
    if (body.style != BodyDisplay::Style::New) {
      continue;
    }
    const QString uid = QString::fromStdString(body.uid);
    if (body.tone == 2) {
      shown << QStringLiteral("%1 part").arg(uid);
    } else if (toneOf(uid) == CommandDef::PreviewTone::Piece) {
      shown << QStringLiteral("%1 piece %2").arg(uid).arg(body.tone + 1);
    }
  }
  return shown;
}

// A failure of definition `index` of a batch (Built::names, mitcad#3829:
// "Body2: …" when the fillet on the second body fails), the message as it
// was when the batch names nothing there.
QString namedFailure(const Built& built, int index, const QString& message) {
  if (message.isEmpty() || index < 0 || index >= built.names.size() || built.names.at(index).isEmpty()) {
    return message;
  }
  return CommandSession::tr("%1: %2").arg(built.names.at(index), message);
}

// A batch's preview report (Built::previewMore) with its failure named:
// `error` and the error notices start with the name of the definition the
// model gives as `failed_definition`.
QJsonObject namedBatchReport(QJsonObject report, const Built& built) {
  const int index = report.value(QStringLiteral("failed_definition")).toInt(-1);
  if (index < 0 || built.names.isEmpty()) {
    return report;
  }
  report.insert(QStringLiteral("error"),
                namedFailure(built, index, report.value(QStringLiteral("error")).toString()));
  QJsonArray notices = report.value(QStringLiteral("notices")).toArray();
  for (qsizetype k = 0; k < notices.size(); ++k) {
    QJsonObject notice = notices.at(k).toObject();
    if (notice.value(QStringLiteral("level")).toString() == QStringLiteral("error")) {
      notice.insert(QStringLiteral("message"),
                    namedFailure(built, index, notice.value(QStringLiteral("message")).toString()));
      notices.replace(k, notice);
    }
  }
  if (!notices.isEmpty()) {
    report.insert(QStringLiteral("notices"), notices);
  }
  return report;
}

// The `face_appearances` a preview report gives a body it changes
// (mitcad#5759: the faces that keep the look of the body they came from,
// with the body's own face appearances), empty for others.
QJsonArray previewFaceAppearances(const QJsonObject& report, const QString& uid) {
  for (const QJsonValue& value : report.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject row = value.toObject();
    if (row.value(QStringLiteral("uid")).toString() == uid) {
      return row.value(QStringLiteral("face_appearances")).toArray();
    }
  }
  return {};
}

// A previewed body's face looks from those `face_appearances`, found on its
// new shape by their names (a face named twice takes the later entry). The
// appearances come from the bodies the view shows, those it lacks from the
// model with their textures' images found as the view's bodies get theirs
// (mitcad#5876: the look of a body not shown drew only its colour); an
// unknown one leaves its faces in the body's look.
std::vector<BodyDisplay::FaceLook> previewFaceLooks(const QJsonArray& looks, const geometry::Shape& shape,
                                                    const std::vector<BodyDisplay>& displays,
                                                    const CommandHost& context) {
  QHash<QString, Appearance> known;
  for (const BodyDisplay& display : displays) {
    if (!display.appearance.id.isEmpty()) {
      known.insert(display.appearance.id, display.appearance);
    }
    for (const BodyDisplay::FaceLook& look : display.faceLooks) {
      if (!look.appearance.id.isEmpty()) {
        known.insert(look.appearance.id, look.appearance);
      }
    }
  }
  QStringList missing;
  for (const QJsonValue& value : looks) {
    const QString id = value.toObject().value(QStringLiteral("appearance")).toString();
    if (!id.isEmpty() && !known.contains(id) && !missing.contains(id)) {
      missing << id;
    }
  }
  if (!missing.isEmpty()) {
    try {
      const QJsonValue listed = context.query({{QStringLiteral("query"), QStringLiteral("appearances")},
                                               {QStringLiteral("ids"), QJsonArray::fromStringList(missing)}});
      const QHash<QString, Appearance> asked = appearancesById(appearancesOf(listed.toArray()));
      for (auto it = asked.cbegin(); it != asked.cend(); ++it) {
        Appearance appearance = it.value();
        context.resolveTextures(appearance);
        known.insert(it.key(), appearance);
      }
    } catch (const std::exception&) {
      // Not known: those faces show the body's look.
    }
  }
  std::map<int, QString> byFace;
  for (const QJsonValue& value : looks) {
    const QJsonObject look = value.toObject();
    const QString id = look.value(QStringLiteral("appearance")).toString();
    for (const QJsonValue& name : look.value(QStringLiteral("faces")).toArray()) {
      for (const int face : shape.find_faces(name.toString().toStdString())) {
        byFace[face] = id;
      }
    }
  }
  std::map<QString, std::vector<int>> byAppearance;
  for (const auto& [face, id] : byFace) {
    byAppearance[id].push_back(face);
  }
  std::vector<BodyDisplay::FaceLook> faceLooks;
  for (const auto& [id, faces] : byAppearance) {
    const auto appearance = known.constFind(id);
    if (appearance == known.cend()) {
      continue;
    }
    BodyDisplay::FaceLook faceLook;
    faceLook.faces = faces;
    faceLook.appearance = appearance.value();
    faceLook.color = appearance->displayColor;
    faceLooks.push_back(std::move(faceLook));
  }
  return faceLooks;
}

} // namespace

CommandSession::CommandSession(const CommandDef& def, CommandHost& host, const QString& editUid,
                               QObject* parent)
    : QObject(parent), m_def(def), m_host(host), m_editUid(editUid) {
  m_previewTimer.setSingleShot(true);
  m_previewTimer.setInterval(kPreviewDelayMs);
  connect(&m_previewTimer, &QTimer::timeout, this, [this] { runPreview(true); });
  TestSync::watch(&m_previewTimer);
  m_refineTimer.setSingleShot(true);
  m_refineTimer.setInterval(kRefineDelayMs);
  connect(&m_refineTimer, &QTimer::timeout, this, &CommandSession::refinePreview);
  TestSync::watch(&m_refineTimer);
  // Not watched: nothing is logged that a test waits for before its input.
  m_agentHold.setSingleShot(true);
  m_agentHold.setInterval(agentHoldMs());
  connect(&m_agentHold, &QTimer::timeout, this, [this] {
    if (m_previewTimer.isActive() || m_previewWaiting || inputsWaiting()) {
      m_agentHold.start(); // what the change does to the panel is still to come
      return;
    }
    qDebug().noquote() << QStringLiteral("%1: %2 takes a press again").arg(m_def.name, m_def.okThen.label);
  });
  m_lightRestTimer.setSingleShot(true);
  connect(&m_lightRestTimer, &QTimer::timeout, this, [this] {
    if (m_done || m_cancelRequested || m_committing || m_commitRequested || m_suspended) {
      return;
    }
    if (m_host.modelBusy() || m_asyncPending || m_host.idleCallsWaiting()) {
      m_lightRestTimer.start(50); // once the model is free (one request at most)
      return;
    }
    runLightPreview();
    // After it: the view picks nothing in a frame drawn while the model
    // works out the route.
    askHoverAtRest();
  });
  TestSync::watch(&m_lightRestTimer);
  // A held drag of a motion's handle that rests asks for the exact preview
  // (mitcad#838).
  m_motionPause.setSingleShot(true);
  m_motionPause.setInterval(kMotionPauseMs);
  connect(&m_motionPause, &QTimer::timeout, this, [this] {
    m_motionPaused = true;
    if (m_proxyStats.active && m_proxyStats.releasedAt < 0 && m_proxyStats.inputAt >= 0 && !m_proxyKey.isEmpty()) {
      // How long since the last value came, by the drag's own clock: what
      // an exact preview while the button is held answers (mitcad#1459).
      // (A coarse timer: it may fire up to 5 % early.)
      qDebug().noquote() << QStringLiteral("Drag proxy %1 %2: the pointer rested %3 ms at %4 (a rest: %5 ms)")
                                .arg(m_def.name, m_proxyKey)
                                .arg(m_proxyStats.clock.elapsed() - m_proxyStats.inputAt)
                                .arg(proxyValueText(m_proxyKey, m_proxyValue))
                                .arg(kMotionPauseMs);
    }
    schedulePreview(0);
  });
  TestSync::watch(&m_motionPause);
  connect(&m_host.viewer(), &OcctViewer::backgroundToneChanged, this, [this] {
    if (m_done || m_presenter == nullptr) {
      return;
    }
    m_presenter->setInputBackgroundDark(m_host.viewer().backgroundDark());
    m_presenter->refresh(m_state);
    if (!m_suspended && m_presenter->inputColorRevision() != m_drawnInputColorRevision) {
      updateHighlights();
    }
  }, Qt::QueuedConnection);
  // The hover of a tangent chain (mitcad#290); emitted while the view paints.
  connect(&m_host.viewer(), &OcctViewer::hovered, this, &CommandSession::hovered, Qt::QueuedConnection);
  // The point under the mouse, for a command that previews a click there
  // (CommandDef::hoverPreview, mitcad#417).
  connect(&m_host.viewer(), &OcctViewer::hoverMoved, this, &CommandSession::hoverMoved, Qt::QueuedConnection);
  // The mouse and the clicks anywhere in the view, for a command's point on
  // a plane (CommandDef::cursorPlane, mitcad#1196).
  if (m_def.cursorPlane) {
    connect(&m_host.viewer(), &OcctViewer::pointerMoved, this,
            [this](const QPointF& position) { pointerMoved(position); });
    connect(&m_host.viewer(), &OcctViewer::pointerLeft, this, [this] { pointerMoved(std::nullopt); });
    connect(&m_host.viewer(), &OcctViewer::clickedAt, this, &CommandSession::clickedAt, Qt::QueuedConnection);
  }
  // A left drag on a plane of the command's own (CommandDef::dragPlane,
  // mitcad#3997).
  hookPlaneDrag();
}

CommandSession::~CommandSession() {
  if (m_planeDragViewer) {
    m_planeDragViewer->clearPlaneDrag(this); // a drag held is dropped untold
  }
  if (m_proxyShown && m_proxyViewer) {
    // Gone without finishing (the window closes): no proxy stays drawn.
    m_proxyViewer->setProvisional(nullptr, {});
  }
  if (m_presenter != nullptr) {
    m_presenter->setActions({});
  }
  delete m_panel;
  delete m_manipulators;
}

// ---------------------------------------------------------------------------
// Inputs

QVector<CommandSession::Slot> CommandSession::slotsOf(bool shownOnly) const { return slotsOf(m_state, shownOnly); }

QVector<CommandSession::Slot> CommandSession::slotsOf(const CommandState& state, bool shownOnly) const {
  QVector<Slot> result;
  for (const InputDef& input : m_def.inputs) {
    if (shownOnly && input.visible && !input.visible(state)) {
      continue;
    }
    if (input.type != InputDef::Type::List) {
      result.append({input.id, &input, QString(), -1});
      continue;
    }
    for (int i = 0; i < state.rows(input.id); ++i) {
      const CommandState row = state.row(input.id, i);
      for (const InputDef& child : input.children) {
        if (shownOnly && child.visible && !child.visible(row)) {
          continue;
        }
        result.append({CommandState::rowKey(input.id, i, child.id), &child, input.id, i});
      }
    }
  }
  return result;
}

std::optional<CommandSession::Slot> CommandSession::slotOf(const QString& key) const {
  for (const Slot& slot : slotsOf(false)) {
    if (slot.key == key) {
      return slot;
    }
  }
  return std::nullopt;
}

CommandState CommandSession::scopeOf(const Slot& slot) const {
  return slot.list.isEmpty() ? m_state : m_state.row(slot.list, slot.row);
}

bool CommandSession::isShown(const Slot& slot) const {
  if (!slot.list.isEmpty()) {
    const int list = m_def.inputIndex(slot.list);
    const InputDef& owner = m_def.inputs[list];
    if (owner.visible && !owner.visible(m_state)) {
      return false;
    }
  }
  return !slot.def->visible || slot.def->visible(scopeOf(slot));
}

void CommandSession::setDefaults(const InputDef& input, const QString& key) {
  switch (input.type) {
  case InputDef::Type::Value:
  case InputDef::Type::Text:
    if (!m_state.hasText(key)) {
      QString initial = input.defaultText;
      if (input.type == InputDef::Type::Value && input.valueKind == ValueKind::Length && !input.exactDefault) {
        // A length default in the design's unit (mitcad#1165): "10 mm" is
        // 0.5 in in a design in inches; a default marked so at the same
        // length (mitcad#3032: a plain Hole's 6 mm Diameter).
        initial = input.sameLengthDefault ? sameLengthText(initial, m_host.lengthUnit())
                                          : defaultLengthText(initial, m_host.lengthUnit());
      } else if (input.type == InputDef::Type::Value && input.defaultInUnit) {
        // A number whose unit the design gives (mitcad#7321).
        initial = input.defaultInUnit(initial, m_host.lengthUnit());
      }
      // Make Default (D16): a new feature starts at the made default, when
      // it evaluates in this design, in place of the built-in one.
      const bool madeDefaults = input.makeDefault && key == input.id && !isEditing() && m_analysis.isEmpty() &&
                                panelDefaultsUsed();
      if (madeDefaults && input.type == InputDef::Type::Value) {
        QString made = madeDefault(m_def.id, input.id);
        if (input.fromKept && !made.isEmpty()) {
          made = input.fromKept(made, m_state);
        }
        bool evaluates = false;
        if (!made.isEmpty()) {
          try {
            const QJsonObject answer =
                m_host.queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                    {QStringLiteral("expression"), made},
                                    {QStringLiteral("kind"), valueKindKey(input.valueKind)}});
            evaluates = std::isfinite(
                answer.value(QStringLiteral("value")).toDouble(std::numeric_limits<double>::quiet_NaN()));
          } catch (const std::exception&) {
            evaluates = false;
          }
        }
        if (evaluates) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: made default %3").arg(m_def.name, input.id, made);
          initial = made;
        } else if (!made.isEmpty()) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: made default %3 does not evaluate here, %4 instead")
                                    .arg(m_def.name, input.id, made, initial);
        }
      }
      // Preferences › General › Default distance (mitcad#3245): a new
      // feature's independent distance starts at it, ahead of a remembered
      // value; Off, or below what the field takes, keeps the field's start.
      bool fromDefaultDistance = false;
      if (input.defaultDistance && input.type == InputDef::Type::Value && input.valueKind == ValueKind::Length &&
          !isEditing() && m_analysis.isEmpty()) {
        const std::optional<double> distance = savedDefaultDistance();
        const QString start =
            defaultDistanceStart(distance, m_host.lengthUnit(), input.stepMinimum, input.stepAboveMinimum);
        if (!start.isEmpty()) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: default distance %3").arg(m_def.name, input.id, start);
          initial = start;
          fromDefaultDistance = true;
        } else if (distance) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: default distance %3 mm is below the field's smallest "
                                               "value, %4 instead")
                                    .arg(m_def.name, input.id)
                                    .arg(*distance)
                                    .arg(initial);
        }
      }
      if (input.remembered && input.type == InputDef::Type::Value && !isEditing() && m_analysis.isEmpty() &&
          !fromDefaultDistance && panelValuesRemembered()) {
        // A new feature's panel starts with the value given on the last OK
        // (mitcad#1028), when it evaluates in this design.
        const ValueKind kind = input.valueKind;
        bool references = false;
        const PanelStart opening =
            panelStartText(m_def.id, input.id, initial, [this, kind, &references](const QString& text) {
              try {
                const QJsonObject answer =
                    m_host.queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                        {QStringLiteral("expression"), text},
                                        {QStringLiteral("kind"), valueKindKey(kind)}});
                references = !answer.value(QStringLiteral("references")).toArray().isEmpty();
                return std::isfinite(answer.value(QStringLiteral("value")).toDouble(
                    std::numeric_limits<double>::quiet_NaN()));
              } catch (const std::exception&) {
                return false;
              }
            });
        QString shownText = opening.text;
        if (opening.fromMemory && kind == ValueKind::Length) {
          // A length given in a design of another unit starts at the same
          // length in this design's unit (mitcad#3032).
          shownText = rememberedLengthText(opening.text, rememberedLength(m_def.id, input.id),
                                           m_host.lengthUnit(), references);
        }
        if (opening.fromMemory && shownText != opening.text) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: remembered %3 (%4 given)")
                                    .arg(m_def.name, input.id, shownText, opening.text);
        } else if (opening.fromMemory) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: remembered %3").arg(m_def.name, input.id, opening.text);
        } else if (!opening.remembered.isEmpty()) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: remembered %3 does not evaluate here, %4 instead")
                                    .arg(m_def.name, input.id, opening.remembered, initial);
        }
        initial = shownText;
      }
      if (!isEditing() && !input.printedFitFeature.isEmpty()) {
        for (const QJsonValue& value : m_host.queryArray(QStringLiteral("printed_fit_parameters"))) {
          const QJsonObject fit = value.toObject();
          if (fit.value(QStringLiteral("field")).toString() == input.id &&
              fit.value(QStringLiteral("features")).toArray().contains(input.printedFitFeature)) {
            initial = fit.value(QStringLiteral("name")).toString();
            break;
          }
        }
      }
      m_state.setText(key, initial);
    }
    break;
  case InputDef::Type::Choice:
    if (!m_state.hasChoice(key)) {
      QString initial = input.defaultChoice;
      if (input.makeDefault && key == input.id && m_seedingChoices && !isEditing() && m_analysis.isEmpty() &&
          panelDefaultsUsed()) {
        // Make Default (D16): the made option, when the choice offers it.
        const QString made = madeDefault(m_def.id, input.id);
        bool offered = false;
        for (const QPair<QString, QString>& option : input.choicesIn(m_state)) {
          offered = offered || option.first == made;
        }
        if (offered) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: made default %3").arg(m_def.name, input.id, made);
          initial = made;
        }
      }
      if (input.remembered && m_seedingChoices && !isEditing() && m_analysis.isEmpty() && panelValuesRemembered()) {
        // A new feature's panel starts with the option chosen on the last
        // OK (mitcad#1868: Flange's Measured and Position), when the choice
        // offers it here; only at its start (m_seedingChoices).
        QStringList offered;
        const QVector<QPair<QString, QString>> options =
            key == input.id ? input.choicesIn(m_state) : input.choices;
        for (const QPair<QString, QString>& option : options) {
          offered << option.first;
        }
        const PanelStart opening = panelStartChoice(m_def.id, input.id, initial, offered);
        if (opening.fromMemory) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: remembered %3").arg(m_def.name, input.id, opening.text);
        } else if (!opening.remembered.isEmpty()) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: remembered %3 is not offered here, %4 instead")
                                    .arg(m_def.name, input.id, opening.remembered, initial);
        }
        initial = opening.text;
      }
      m_state.setChoice(key, initial);
    }
    break;
  case InputDef::Type::Check:
  case InputDef::Type::Flip:
    if (!m_state.hasCheck(key)) {
      // A default read now (mitcad#3836: a preference's).
      bool initial =
          input.type == InputDef::Type::Check && input.defaultCheckedNow ? input.defaultCheckedNow() : input.defaultChecked;
      if (input.type == InputDef::Type::Check && input.makeDefault && key == input.id && m_seedingChoices &&
          !isEditing() && m_analysis.isEmpty() && panelDefaultsUsed()) {
        // Make Default (D16): "on" or "off" as made.
        const QString made = madeDefault(m_def.id, input.id);
        if (made == rememberedCheckText(true) || made == rememberedCheckText(false)) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: made default %3").arg(m_def.name, input.id, made);
          initial = made == rememberedCheckText(true);
        }
      }
      if (input.type == InputDef::Type::Check && input.remembered && m_seedingChoices && !isEditing() &&
          m_analysis.isEmpty() && panelValuesRemembered()) {
        // A new feature's panel starts with the check as it was on the
        // last OK (mitcad#3642: Extrude's Manual Profile Selection).
        const PanelStart opening = panelStartCheck(m_def.id, input.id, initial);
        if (opening.fromMemory) {
          qDebug().noquote() << QStringLiteral("Panel %1 %2: remembered %3").arg(m_def.name, input.id, opening.text);
        }
        initial = opening.text == rememberedCheckText(true);
      }
      m_state.setChecked(key, initial);
    }
    break;
  case InputDef::Type::List:
    if (m_state.rows(key) < input.minRows) {
      m_state.setRows(key, input.minRows);
    }
    break;
  case InputDef::Type::Selection:
  case InputDef::Type::CutTargets:
  case InputDef::Type::Note:
    break;
  }
}

void CommandSession::setRowDefaults() {
  for (const InputDef& input : m_def.inputs) {
    if (input.type != InputDef::Type::List) {
      continue;
    }
    for (int i = 0; i < m_state.rows(input.id); ++i) {
      for (const InputDef& child : input.children) {
        setDefaults(child, CommandState::rowKey(input.id, i, child.id));
      }
    }
  }
}

PanelSettings CommandSession::panelSettings(bool kept) const {
  PanelSettings settings;
  for (const InputDef& input : m_def.inputs) {
    // A saved setting shown itself (InputDef::notRepeated, mitcad#4700)
    // is neither repeated nor kept.
    if (input.notRepeated) {
      continue;
    }
    switch (input.type) {
    case InputDef::Type::Value: {
      const QString text =
          kept ? rememberedText(m_state.text(input.id), m_state.expression(input.id)) : m_state.text(input.id);
      settings.values.insert(input.id, input.toKept ? input.toKept(text, m_state) : text);
      // A kept length with the design's unit and its size (mitcad#3065):
      // a design of another unit starts at the same length.
      if (kept && input.valueKind == ValueKind::Length && !text.trimmed().isEmpty()) {
        RememberedLength length;
        length.unit = m_host.lengthUnit();
        length.millimetres = m_state.value(input.id);
        settings.lengths.insert(input.id, length);
      }
      break;
    }
    case InputDef::Type::Choice:
      settings.choices.insert(input.id, m_state.choice(input.id));
      break;
    case InputDef::Type::Check:
    case InputDef::Type::Flip:
      settings.checks.insert(input.id, m_state.checked(input.id));
      break;
    default:
      break;
    }
  }
  return settings;
}

QSet<QString> CommandSession::changedSinceStart() const {
  QSet<QString> changed;
  for (const QString& id : changedSettings(m_startSettings, panelSettings(false))) {
    changed.insert(id);
  }
  return changed;
}

std::optional<double> CommandSession::evaluateHere(const QString& text, const InputDef& input, bool* references) {
  try {
    const QJsonObject answer = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                                   {QStringLiteral("expression"), text},
                                                   {QStringLiteral("printed_fits"), !input.printedFitFeature.isEmpty()},
                                                   {QStringLiteral("kind"), valueKindKey(input.valueKind)}});
    if (references != nullptr) {
      *references = !answer.value(QStringLiteral("references")).toArray().isEmpty();
    }
    const double value = answer.value(QStringLiteral("value")).toDouble(std::numeric_limits<double>::quiet_NaN());
    return std::isfinite(value) ? std::optional<double>(value) : std::nullopt;
  } catch (const std::exception&) {
    return std::nullopt;
  }
}

void CommandSession::considerKeptSettings(const QSet<QString>& changed) {
  if (!m_def.settingsKey || isEditing() || !m_analysis.isEmpty() || !panelValuesRemembered()) {
    return;
  }
  m_settingsKey = m_def.settingsKey(m_state, m_host);
  const QString now = m_settingsKey ? m_settingsKey->text() : QString();
  // Once per size: another pick of the same size changes nothing.
  if (now == m_consideredKey) {
    return;
  }
  m_consideredKey = now;
  if (!m_settingsKey) {
    return;
  }
  const std::optional<PanelSettings> kept = keptPanelSettings(m_def.id);
  if (!kept) {
    return;
  }
  const QString kind = m_def.featureType.isEmpty() ? m_def.name.toLower() : m_def.featureType;
  if (!kept->key.matches(*m_settingsKey)) {
    qDebug().noquote() << QStringLiteral("Panel %1: settings of the last %2 %3 not used: %4 differs")
                              .arg(m_def.name, kept->key.text(), kind, now);
    return;
  }
  QStringList restored;
  QStringList left;
  restoreSettings(*kept, changed, false, QStringLiteral("kept"), restored, left);
  qDebug().noquote() << QStringLiteral("Panel %1: settings of the last %2 %3 restored").arg(m_def.name, now, kind);
  if (!restored.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 restored: %2").arg(m_def.name, restored.join(QStringLiteral(", ")));
  }
  if (!left.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 left as changed: %2").arg(m_def.name, left.join(QStringLiteral(", ")));
  }
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
}

void CommandSession::restoreSettings(const PanelSettings& settings, const QSet<QString>& changed, bool react,
                                     const QString& source, QStringList& restored, QStringList& left) {
  // In the inputs' order, so that a choice's options follow the ones
  // before it (Thread's sizes follow its Thread Type), and what an input's
  // own reaction sets in those after it is set again from `settings`.
  for (const InputDef& input : m_def.inputs) {
    const QString& id = input.id;
    bool set = false;
    switch (input.type) {
    case InputDef::Type::Value: {
      QString text = settings.values.value(id).trimmed();
      if (input.fromKept && !text.isEmpty()) {
        text = input.fromKept(text, m_state);
      }
      QString given;
      if (!text.isEmpty() && input.valueKind == ValueKind::Length) {
        // A length given in a design of another unit, at the same length
        // in this design's unit (mitcad#3065; Thread's 12 mm Length is
        // 0.4724409449 in); an expression naming parameters stays.
        bool references = false;
        if (evaluateHere(text, input, &references)) {
          const QString shown = keptLengthText(settings, id, m_host.lengthUnit(), references).trimmed();
          if (!shown.isEmpty() && shown != text) {
            given = text;
            text = shown;
          }
        }
      }
      if (text.isEmpty() || text == m_state.text(id).trimmed()) {
        break;
      }
      if (changed.contains(id)) {
        left << id;
      } else if (const std::optional<double> value = evaluateHere(text, input); !value) {
        qDebug().noquote()
            << QStringLiteral("Panel %1 %2: %3 %4 does not evaluate here").arg(m_def.name, id, source, text);
      } else {
        m_state.setText(id, text);
        // Before the panel is there the value is stored as evaluated, so
        // that the input's onChange below reads it (Repeat, mitcad#1844:
        // Hole's thread sizes follow the repeated diameter); setPresenter
        // evaluates every value again, with its hint and error.
        if (m_presenter) {
          evaluate(id);
        } else {
          m_state.setValue(id, *value);
        }
        restored << (given.isEmpty() ? QStringLiteral("%1=%2").arg(id, text)
                                     : QStringLiteral("%1=%2 (%3 given)").arg(id, text, given));
        set = true;
      }
      break;
    }
    case InputDef::Type::Choice: {
      if (!settings.choices.contains(id) || settings.choices.value(id) == m_state.choice(id)) {
        break;
      }
      const QString value = settings.choices.value(id);
      const QVector<QPair<QString, QString>> options = input.choicesIn(m_state);
      if (changed.contains(id)) {
        left << id;
      } else if (options.isEmpty() || std::any_of(options.cbegin(), options.cend(), [&value](const auto& option) {
                   return option.first == value;
                 })) {
        m_state.setChoice(id, value);
        restored << QStringLiteral("%1=%2").arg(id, value);
        set = true;
      }
      break;
    }
    case InputDef::Type::Check:
    case InputDef::Type::Flip: {
      if (!settings.checks.contains(id) || settings.checks.value(id) == m_state.checked(id)) {
        break;
      }
      if (changed.contains(id)) {
        left << id;
      } else {
        const bool on = settings.checks.value(id);
        m_state.setChecked(id, on);
        restored << QStringLiteral("%1=%2").arg(id, on ? QStringLiteral("on") : QStringLiteral("off"));
        set = true;
      }
      break;
    }
    default:
      break;
    }
    // As when the user sets it in the panel: its own reaction (a choice's
    // table, an fx's rows) follows.
    if (set && react && input.onChange) {
      input.onChange(m_state, m_host);
    }
  }
}

void CommandSession::applyRepeatSettings() {
  // Repeat (mitcad#1686): a new feature's panel starts from the settings
  // of the command's last OK; its selections stay empty.
  if (!m_repeatSettings || isEditing() || !m_analysis.isEmpty()) {
    return;
  }
  const PanelSettings settings = *std::exchange(m_repeatSettings, std::nullopt);
  // An operation kept was chosen by hand (finish): the model's own choice
  // does not replace it (startAutoOperation).
  m_operationRepeated = settings.choices.contains(QStringLiteral("operation"));
  QStringList restored;
  QStringList left;
  restoreSettings(settings, {}, true, QStringLiteral("repeated"), restored, left);
  qDebug().noquote() << QStringLiteral("Panel %1 repeated: %2")
                            .arg(m_def.name, restored.isEmpty() ? QStringLiteral("as it starts")
                                                                : restored.join(QStringLiteral(", ")));
  // What was set by hand, as the OK left it (mitcad#1845): the reactions
  // above took every restored value as set by hand (Hole's sizes as typed),
  // so that a field that followed its driver would no longer follow it.
  QStringList byHand;
  for (const QString& key : m_def.repeatState) {
    const QJsonObject object = settings.stateObjects.value(key);
    if (!object.isEmpty() || !m_state.object(key).isEmpty()) {
      m_state.setObject(key, object);
      byHand << QStringLiteral("%1 [%2]").arg(key, object.keys().join(QStringLiteral(", ")));
    }
    const bool on = settings.stateChecks.value(key);
    if (on || m_state.hasCheck(key)) {
      m_state.setChecked(key, on);
      byHand << QStringLiteral("%1 %2").arg(key, on ? QStringLiteral("on") : QStringLiteral("off"));
    }
    // A hidden text (mitcad#3027: Constraint's holder, the component
    // chosen to hold the picks).
    const QString text = settings.stateTexts.value(key);
    if (!text.isEmpty() || !m_state.text(key).isEmpty()) {
      m_state.setText(key, text);
      byHand << QStringLiteral("%1 \"%2\"").arg(key, text);
    }
  }
  if (!byHand.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 repeated as set by hand: %2")
                              .arg(m_def.name, byHand.join(QStringLiteral(", ")));
  }
  // Where the panel starts now: what the user changes later is told from
  // it (mitcad#1298, changedSinceStart).
  m_startSettings = panelSettings(false);
}

bool CommandSession::start(const Selection& preselection, QString& error) {
  try {
    if (startInputs(preselection, error)) {
      return true;
    }
  } catch (const std::exception& e) {
    // A read refused half way (a ModelBusy while a job in the background gives
    // way, mitcad#8175) went past the caller before, which stayed in command
    // mode with no panel, the timeline rolled back.
    qWarning().noquote() << QStringLiteral("Command %1 did not start: %2").arg(m_def.name, logname::text(modelText(e)));
    error = tr("%1 could not be opened: %2").arg(m_def.name, errorText(e));
  }
  takeBackStart();
  return false;
}

// The timeline forward again after a start that failed once an edit had rolled
// it back. While a job holds the model, once it is idle: this session is gone
// by then, the document's stays.
void CommandSession::takeBackStart() {
  if (!m_markerMoved) {
    return;
  }
  if (!m_host.modelBusy() && endingStep(QStringLiteral("the timeline forward after a start that failed"),
                                        [this] { rollForward(); }) &&
      !m_markerMoved) {
    return;
  }
  m_markerMoved = false;
  m_host.whenIdle(parent(), [host = &m_host, marker = m_originalMarker] {
    if (host->runCommand(rollForwardCommand(*host, marker))) {
      host->refreshScene();
    }
  });
}

bool CommandSession::startInputs(const Selection& preselection, QString& error) {
  m_state.setStartsNewFeature(!isEditing() && m_analysis.isEmpty() && !m_repeatSettings);
  m_seedingChoices = !isEditing() && m_analysis.isEmpty() && !m_suspended;
  for (const InputDef& input : m_def.inputs) {
    setDefaults(input, input.id);
  }
  m_seedingChoices = false;
  setRowDefaults();
  for (const auto& rows : m_def.editedRows) {
    rows->start(m_state);
  }
  // Where the panel starts: an input that differs from it later was changed
  // (mitcad#1298, considerKeptSettings).
  m_startSettings = panelSettings(false);

  if (!isEditing() && m_analysis.isEmpty()) {
    // What the view hides now: a Join or Intersect without picked bodies
    // leaves it out (mitcad#8054). An edit keeps the bodies it was saved with.
    try {
      takeShownTargets(m_state, m_def, m_host);
    } catch (const std::exception& e) {
      error = errorText(e);
      return false;
    }
  }

  if (isEditing()) {
    QJsonObject feature;
    QJsonArray timeline;
    int marker = 0;
    try {
      feature = m_host.queryObject(
          {{QStringLiteral("query"), QStringLiteral("feature")}, {QStringLiteral("uid"), m_editUid}});
      const QJsonObject answer =
          m_host.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
      timeline = answer.value(QStringLiteral("features")).toArray();
      marker = answer.value(QStringLiteral("marker")).toInt();
    } catch (const std::exception& e) {
      error = errorText(e);
      return false;
    }
    QJsonObject def = feature.value(QStringLiteral("def")).toObject();
    // With the feature's uid, so that its own parameters can be told apart.
    def.insert(QStringLiteral("uid"), m_editUid);
    // Profiles and curves that Replace Component marked are left out
    // (mitcad#7075).
    int replaced = 0;
    def = withoutMissingInputs(def, replaced);
    if (replaced > 0) {
      qDebug().noquote() << QStringLiteral("Panel %1 left out %2 input(s) a replaced component had")
                                .arg(m_def.name)
                                .arg(replaced);
    }
    // Profiles deleted from their sketch are left out: beside them the
    // model refuses every new pick (mitcad#1264).
    const QJsonArray missing = feature.value(QStringLiteral("missing_profiles")).toArray();
    if (!missing.isEmpty() && def.value(QStringLiteral("profiles")).isArray()) {
      QJsonArray kept;
      for (const QJsonValue& profile : def.value(QStringLiteral("profiles")).toArray()) {
        if (missing.contains(profile)) {
          ++m_missingProfiles;
        } else {
          kept.append(profile);
        }
      }
      def.insert(QStringLiteral("profiles"), kept);
      QStringList sketches;
      for (const QJsonValue& profile : missing) {
        const QString uid = profile.toObject().value(QStringLiteral("sketch")).toString();
        QString name = uid;
        for (const QJsonValue& entry : timeline) {
          if (entry.toObject().value(QStringLiteral("uid")).toString() == uid) {
            name = entry.toObject().value(QStringLiteral("name")).toString();
          }
        }
        if (!sketches.contains(name)) {
          sketches.append(name);
        }
      }
      m_missingSketches = sketches.join(QStringLiteral(", "));
      qDebug().noquote() << QStringLiteral("Panel %1 left out %2 profile(s) deleted from %3")
                                .arg(m_def.name)
                                .arg(m_missingProfiles)
                                .arg(m_missingSketches);
    }
    const QString type = def.value(QStringLiteral("type")).toString();
    m_editedType = type;
    for (const QJsonValue& entry : timeline) {
      if (entry.toObject().value(QStringLiteral("uid")).toString() == m_editUid) {
        m_name.name = entry.toObject().value(QStringLiteral("name")).toString(); // shown from the start (mitcad#6699)
      }
    }
    // A feature the command made (CommandDef::editsMade, mitcad#4533) is
    // its own whatever its type.
    const bool made = m_def.editsMade && m_def.editsMade(def);
    if ((!made && type != m_def.featureType && !m_def.editsAlso.contains(type)) || !m_def.load ||
        (!made && m_def.canEdit && !m_def.canEdit(def))) {
      error = tr("%1 cannot edit %2.").arg(m_def.name, feature.value(QStringLiteral("name")).toString());
      // What the panel does not hold, in words (mitcad#1885).
      const QString why = m_def.editRefusal ? m_def.editRefusal(def) : QString();
      if (!why.isEmpty()) {
        error += QLatin1Char(' ') + why;
      }
      return false;
    }
    {
      // The edit's own steps on the window's thread, apart from its
      // roll-back's job and refresh (mitcad#5714).
      ScopedTiming loading("command load");
      loading.setDetail(m_def.name);
      m_host.testStep(QStringLiteral("start"));
      m_def.load(def, m_state, m_host);
    }
    if (!m_def.suppressInput.isEmpty()) {
      // Its Suppress as the feature is now (mitcad#2293).
      m_state.setChecked(m_def.suppressInput, feature.value(QStringLiteral("suppressed")).toBool());
    }
    setRowDefaults();
    int position = -1;
    for (int i = 0; i < timeline.size(); ++i) {
      if (timeline[i].toObject().value(QStringLiteral("uid")).toString() == m_editUid) {
        position = i;
      }
    }
    // An edit in place (mitcad#1812) keeps the design as it is.
    if (position >= 0 && marker > position && !m_def.editInPlace) {
      // Show the model as the feature finds it.
      const QJsonObject rollback{{QStringLiteral("cmd"), QStringLiteral("set_marker")},
                                 {QStringLiteral("position"), position}};
      m_markerPosition = position;
      m_originalMarker = marker;
      if (m_deferStartRollback) {
        m_startRollback = rollback;
        m_startRollback.insert(QStringLiteral("temporary"), true);
      } else {
        m_startDepth = undoDepth(); // visibility changes are run again from here (mitcad#295)
        if (!m_host.runCommand(rollback)) {
          error = tr("Could not roll the timeline back to %1.")
                      .arg(feature.value(QStringLiteral("name")).toString());
          return false;
        }
        m_markerMoved = true;
        m_host.refreshScene();
        m_host.testStep(QStringLiteral("rolled-back"));
        if (m_def.rolledBack) {
          ScopedTiming rolledBack("command rolled back");
          rolledBack.setDetail(m_def.name);
          m_def.rolledBack(m_state, m_host);
        }
      }
    }
  } else if (!m_analysis.isEmpty()) {
    if (!m_def.load) {
      error = tr("%1 cannot edit %2.").arg(m_def.name, m_analysis.value(QStringLiteral("name")).toString());
      return false;
    }
    m_def.load(m_analysis, m_state, m_host);
    setRowDefaults();
  } else if (m_def.preselect) {
    m_def.preselect(preselection, m_state, m_host);
    considerKeptSettings({});
    if (m_def.init) {
      m_def.init(m_state, m_host);
    }
    setRowDefaults();
  } else {
    // What was selected before the command goes to the first input that
    // takes it.
    const QVector<Slot> all = slotsOf(false);
    const ItemResolver resolve = resolver();
    for (const SelectionItem& picked : preselection) {
      // A sketch axis or the origin selected in sketch mode (mitcad#899)
      // goes only to an input that takes the sketch's axes (Mirror's
      // Mirror Line): it is no entity of the sketch until a step makes it.
      const bool sketchAxis = sketch::isAxisSelection(picked);
      for (const Slot& slot : all) {
        const InputDef& input = *slot.def;
        // Nor to one the command fills itself (InputDef::chosenByClick,
        // mitcad#3642: Extrude's Sketch).
        if (input.type != InputDef::Type::Selection || input.chosenByClick || input.standingReference ||
            !input.takesIn(picked, scopeOf(slot)) || !isReferable(picked) || (sketchAxis && !input.sketchAxes)) {
          continue;
        }
        const SelectionItem item = input.takenIn(picked, m_state, m_host);
        Selection& items = m_state.items(slot.key);
        if (!containsEntry(items, item, resolve) && (input.max == 0 || items.size() < input.max)) {
          items.append(item);
          m_preselectedInputs.insert(slot.key);
          // As a click's pick reacts (mitcad#3168: Length's mode).
          if (input.onPickPreselected && input.onPick) {
            input.onPick(picked, m_state, m_host);
          }
          break;
        }
      }
    }
    // A frame around a text before the command took the openings in its
    // letters too (mitcad#7368): left open. A click has the point it hit
    // and a frame's items none, so that an opening clicked stays.
    for (const Slot& slot : all) {
      if (!takesWholeTexts(slot)) {
        continue;
      }
      Selection& items = m_state.items(slot.key);
      Selection framed;
      std::copy_if(items.cbegin(), items.cend(), std::back_inserter(framed),
                   [](const SelectionItem& item) { return !item.at; });
      const Selection open = withoutFramedOpenings(framed, resolve, textsOf());
      if (open.size() != framed.size()) {
        items.erase(std::remove_if(items.begin(), items.end(),
                                   [&open](const SelectionItem& item) { return !item.at && !open.contains(item); }),
                    items.end());
      }
    }
    if (m_def.preselected) {
      m_def.preselected(preselection, m_state, m_host);
    }
    // The faces selected before Thread give its size (mitcad#1298): a match
    // starts the panel from the last thread's settings.
    considerKeptSettings({});
    if (m_def.init) {
      m_def.init(m_state, m_host);
    }
    setRowDefaults();
  }
  if (!isEditing() && m_analysis.isEmpty() && !preselection.isEmpty()) {
    // What a hook put in an input from the selection made before the
    // command counts as that selection (mitcad#3168: Point Cloud
    // Deviation's body of a selected face); what it chose itself (the
    // first shown body) does not.
    for (const Slot& slot : slotsOf(false)) {
      if (slot.def->type != InputDef::Type::Selection) {
        continue;
      }
      for (const SelectionItem& item : m_state.items(slot.key)) {
        const auto isItsSelection = [&item](const SelectionItem& before) {
          return !item.owner.isEmpty() && item.owner == before.owner &&
                 ((item.kind == before.kind && item.name == before.name) || item.kind == SelectKind::Body);
        };
        const bool selected = std::any_of(preselection.cbegin(), preselection.cend(), isItsSelection);
        if (selected) {
          m_preselectedInputs.insert(slot.key);
          break;
        }
      }
    }
  }
  if (!m_startDefinition.isEmpty() && !isEditing() && m_analysis.isEmpty() && m_def.load) {
    m_def.load(m_startDefinition, m_state, m_host); // opened by another command's OK (mitcad#8108)
    setRowDefaults();
  }
  applyRepeatSettings(); // started by Repeat (mitcad#1686)
  {
    ScopedTiming settled("command picks settled"); // as "command load" (mitcad#5714)
    settled.setDetail(m_def.name);
    canonicalizeSelections();
    // The letters selected before the command, all of a text's: the text
    // (mitcad#7368). An edited feature keeps the profiles it was saved with.
    if (!isEditing() && m_analysis.isEmpty()) {
      for (const Slot& slot : slotsOf(false)) {
        if (takesWholeTexts(slot)) {
          takeWholeTexts(slot.key, {});
        }
      }
    }
    startAutoOperation();
  }
  // What was selected before a command whose picks apply at once is applied
  // now, each its own undo step (mitcad#3836: a face selected, then P).
  if (m_def.appliesEachPick) {
    if (const InputDef* input = m_def.primarySelection(); input != nullptr && !m_state.items(input->id).isEmpty()) {
      applyPicks(input->id);
    }
  }
  return true;
}

ItemResolver CommandSession::resolver() const {
  // Asked once per item while the resolver lives (a pick, a start): the
  // model does not change in between.
  return profileResolver(m_host);
}

bool CommandSession::takesWholeTexts(const Slot& slot) const {
  return slot.def->type == InputDef::Type::Selection && slot.def->wholeTexts && slot.def->wholeTexts(scopeOf(slot));
}

TextProfilesOf CommandSession::textsOf() const {
  return [host = &m_host](const QString& sketch) { return textProfilesOf(sketch, *host); };
}

void CommandSession::takeWholeTexts(const QString& key, const Selection& before) {
  const auto slot = slotOf(key);
  if (!slot || !takesWholeTexts(*slot)) {
    return;
  }
  Selection& items = m_state.items(key);
  const Selection whole = withWholeTexts(before, items, m_host);
  if (whole != items) {
    qDebug().noquote() << QStringLiteral("%1 %2: every letter of a text picked, taken as the text")
                              .arg(m_def.name, slot->def->label);
    items = whole;
  }
}

void CommandSession::canonicalizeSelections() {
  const ItemResolver resolve = resolver();
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type != InputDef::Type::Selection) {
      continue;
    }
    Selection& items = m_state.items(slot.key);
    for (SelectionItem& item : items) {
      if (item.kind == SelectKind::Profile) {
        // An occurrence given stays (mitcad#3553): a region of another
        // component's sketch loaded where its link saw it, or selected
        // before at the occurrence clicked, as a click in the command
        // keeps it.
        if (item.occurrence.isEmpty()) {
          item.occurrence = m_host.profileOccurrence(item.owner);
        }
      } else if (item.occurrence.isEmpty() &&
                 (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint)) {
        // Where the view shows the sketch, as a pick there gives: a loaded
        // To Object or Start Object of a component's sketch is then in the
        // profiles' occurrence, not refused as another's (mitcad#1599).
        item.occurrence = m_host.profileOccurrence(item.owner);
      } else if (item.occurrence.isEmpty() &&
                 (item.kind == SelectKind::Face || item.kind == SelectKind::Edge ||
                  item.kind == SelectKind::Vertex || item.kind == SelectKind::Body)) {
        item.occurrence = m_host.bodyOccurrence(item.owner);
      } else if (item.occurrence.isEmpty() && !slot.def->takesOtherOrigins &&
                 (item.kind == SelectKind::Plane || item.kind == SelectKind::Axis ||
                  item.kind == SelectKind::Point)) {
        // Not for an input that takes another component's origin
        // (mitcad#6000): its loaded items carry their path from the root,
        // where the empty path is the root's own origin.
        item.occurrence = m_host.datumOccurrence(item.owner);
      }
    }
    items = uniqueProfiles(items, resolve);
  }
}

void CommandSession::startAsync(const Selection& preselection,
                                std::function<void(bool, const QString&)> completion) {
  if (m_done || m_cancelRequested) {
    if (!m_done) { finish(false); }
    completion(false, tr("Computation canceled."));
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this, preselection, completion = std::move(completion)] {
      startAsync(preselection, completion);
    });
    return;
  }
  m_deferStartRollback = true;
  QString error;
  const bool ready = start(preselection, error);
  m_deferStartRollback = false;
  if (!ready) {
    completion(false, error);
    return;
  }
  const auto stopped = [this, completion](const QString& reason) {
    connect(this, &CommandSession::finished, this, [completion, reason](bool) {
      completion(false, reason);
    });
    finish(false);
  };
  m_asyncPending = true;
  commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("begin_command")}}},
      [this, completion, stopped](const CommandHost::AsyncResult& checkpoint) {
        if (checkpoint.succeeded()) {
          m_checkpoint = checkpoint.answer.value(QStringLiteral("token"));
        }
        if (!checkpoint.succeeded() || !m_checkpoint.isString()) {
          m_asyncPending = false;
          const QString error = checkpoint.cancelled ? tr("Computation canceled.") : checkpoint.error;
          if (m_cancelRequested) { stopped(error); }
          else { completion(false, error); }
          return;
        }
        if (m_cancelRequested) {
          m_asyncPending = false;
          stopped(tr("Computation canceled."));
          return;
        }
        if (m_startRollback.isEmpty()) {
          m_asyncPending = false;
          completion(true, QString());
          return;
        }
        commandSequenceAsync(QJsonArray{m_startRollback},
            [this, completion, stopped](const CommandHost::AsyncResult& result) {
              m_asyncPending = false;
              m_markerMoved = result.succeeded();
              m_startRollback = {};
              const QString error = result.cancelled ? tr("Computation canceled.") : result.error;
              if (m_cancelRequested || !result.succeeded()) {
                if (!error.isEmpty()) { m_host.showHint(error); }
                stopped(error);
                return;
              }
              m_host.refreshScene();
              if (m_def.rolledBack) {
                m_def.rolledBack(m_state, m_host);
              }
              completion(true, QString());
            });
      });
}

CommandPanel* CommandSession::createPanel(QWidget* parent) {
  m_panel = new CommandPanel(m_def, m_state, isEditing() || !m_analysis.isEmpty(), parent);
  m_panel->setLengthUnit(m_host.lengthUnit());
  setPresenter(*m_panel);
  return m_panel;
}

void CommandSession::setPresenter(CommandPresenter& presenter) {
  if (m_presenter != nullptr) {
    m_presenter->setActions({});
  }
  m_presenter = &presenter;
  m_drawnInputColorRevision = 0;
  m_presenter->setInputBackgroundDark(m_host.viewer().backgroundDark());
  CommandPresenter::Actions actions;
  actions.textEdited = [this](const QString& key, const QString& text) {
    m_state.setText(key, text);
    const auto slot = slotOf(key);
    if (slot && slot->def->type == InputDef::Type::Value) {
      m_valueTyped = true; // Ctrl hides no preview there now (mitcad#1421)
      evaluate(key);
      // Typed into while it has the keyboard, also where the keyboard went
      // by itself: the preview shows its value (mitcad#5096).
      if (key == m_pickTarget && m_pickFocused) {
        setFocusedValue(key);
      }
      if (slot->def->onChange) {
        // A typed value sets the inputs that follow it (mitcad#375: a
        // length typed in BUILD detaches it from its auto length).
        slot->def->onChange(m_state, m_host);
        if (m_presenter) {
          m_presenter->refresh(m_state);
        }
      }
      // Typing in a field the keyboard moved to by itself: the names to
      // pick into it are wanted now (valueFocused), also while a selection
      // takes the picks (mitcad#4699).
      m_labelsHeld = false;
      if (key == m_pickTarget && m_pickFocused && !m_picker) {
        showParameterLabels();
      }
    } else if (slot) {
      logInputText(m_def, *slot->def, text);
      if (slot->def->onChange) {
        // A typed text too (mitcad#375: BUILD's search narrows its picker).
        // The value fields it sets (mitcad#6184: a designation's shape
        // values) are evaluated as if typed.
        QHash<QString, QString> before;
        for (const Slot& other : slotsOf(true)) {
          if (other.def->type == InputDef::Type::Value) {
            before.insert(other.key, m_state.text(other.key));
          }
        }
        slot->def->onChange(m_state, m_host);
        for (const Slot& other : slotsOf(true)) {
          if (other.def->type == InputDef::Type::Value && m_state.text(other.key) != before.value(other.key)) {
            evaluate(other.key);
          }
        }
      }
    }
    inputsChanged();
  };
  // A value entered with decimal commas shows them as points, as the model
  // keeps it ("12,5" becomes "12.5 mm"; mitcad#2), and a bare number gets
  // its unit ("15" becomes "15 mm", mitcad#656, as the value boxes do).
  actions.valueCommitted = [this](const QString& key) {
    // What reads the value only once it is committed (InputDef::onCommit).
    if (const auto slot = slotOf(key); !m_done && slot && slot->def->onCommit) {
      slot->def->onCommit(m_state, m_host);
      inputsChanged();
    }
    const QString text = m_state.text(key).trimmed();
    const QString expression = m_state.expression(key);
    const bool bare = parsePlainNumber(text).has_value();
    if (m_done || !std::isfinite(m_state.value(key)) || (!text.contains(QLatin1Char(',')) && !bare) ||
        expression.isEmpty() || expression == text) {
      return;
    }
    // A grid's cell (InputDef::gridRows) keeps a bare number as typed: its
    // column's heading and the design's unit say what it is, and the cell
    // is narrow; the expression has the unit all the same.
    const QString listId = key.section(QLatin1Char('.'), 0, 0);
    for (const InputDef& input : m_def.inputs) {
      if (bare && input.type == InputDef::Type::List && input.gridRows && input.id == listId) {
        return;
      }
    }
    const double value = m_state.value(key);
    m_state.setText(key, expression);
    evaluate(key);
    if (m_state.expression(key) == expression && m_state.value(key) == value) {
      // Leaving "50" writes "50 mm" to the field. Its preview already
      // uses that expression. Keep the target list enabled so the click
      // that moved focus to a row can select it for the Space key.
      if (m_presenter) { m_presenter->refresh(m_state); }
      updateCursorBox();
      return;
    }
    ++m_generation;
    inputsChanged();
  };
  actions.choiceChanged = [this](const QString& key, const QString& value) {
    m_state.setChoice(key, value);
    autoOperationOverruled(key);
    if (const auto slot = slotOf(key)) {
      for (const auto& [choice, label] : slot->def->choicesIn(scopeOf(*slot))) {
        if (choice == value) {
          qDebug().noquote()
              << QStringLiteral("%1: %2 = %3").arg(m_def.name, slot->def->label, label);
          break;
        }
      }
      if (slot->def->onChange) {
        // The picks of the input that takes them, before the reaction.
        const QString active = m_active;
        const Selection activeBefore =
            active.isEmpty() ? Selection{} : std::as_const(m_state).items(active);
        const int rows = m_state.rowsRevision();
        const QVector<QPair<QString, Selection>> picksBefore = heldPicks();
        slot->def->onChange(m_state, m_host);
        if (rowsEdited(rows, false)) { // another row's inputs (mitcad#7196)
          inputsChanged();
          return;
        }
        // Picks it changed (mitcad#7363: a Cut's starting areas) are listed
        // and highlighted as they are now; the user picked nothing.
        showPicksSet(picksBefore);
        // A reaction that fills the input taking the picks moves on as a
        // pick does (mitcad#4374: Mount Component's From Library… puts the
        // inserted copy in Component; the next click goes to the side).
        if (!active.isEmpty() && active == m_active &&
            std::as_const(m_state).items(active) != activeBefore) {
          advanceIfFull();
        }
        // Values it set (made NaN) are evaluated again (Drive
        // Joint: the motion's value where it is).
        if (m_presenter) {
          m_presenter->refresh(m_state);
        }
        for (const Slot& other : slotsOf(true)) {
          if (other.def->type == InputDef::Type::Value && std::isnan(m_state.value(other.key))) {
            evaluate(other.key);
          }
        }
      }
    }
    inputsChanged();
  };
  actions.checkChanged = [this](const QString& key, bool on) {
    const auto slot = slotOf(key);
    // A flip that is an action (InputDef::flipAction, mitcad#3416) keeps no
    // state of its own: each click reverses once.
    const bool action = slot && slot->def->type == InputDef::Type::Flip && slot->def->flipAction;
    m_state.setChecked(key, on && !action);
    if (slot) {
      if (action) {
        qDebug().noquote() << QStringLiteral("%1: %2").arg(m_def.name, slot->def->label);
      } else {
        qDebug().noquote() << QStringLiteral("%1: %2 = %3")
                                  .arg(m_def.name, slot->def->label,
                                       on ? QStringLiteral("on") : QStringLiteral("off"));
      }
      // A check's own reaction (InputDef::onChange), as a choice's and an
      // object's: Send to Slicer keeps Center on Plate, Drop to Bed and
      // Use the Open Slicer Window as soon as they change (mitcad#1162).
      if (slot->def->onChange) {
        // The selections it changes are changed picks: listed,
        // highlighted, their own reaction run (mitcad#3642: Manual Profile
        // Selection empties or fills Extrude's Profiles).
        QVector<QPair<QString, Selection>> picksBefore;
        for (const Slot& other : slotsOf(false)) {
          if (other.def->type == InputDef::Type::Selection) {
            picksBefore.append(qMakePair(other.key, std::as_const(m_state).items(other.key)));
          }
        }
        slot->def->onChange(m_state, m_host);
        for (const QPair<QString, Selection>& before : picksBefore) {
          if (std::as_const(m_state).items(before.first) != before.second) {
            selectionChanged(before.first);
          }
        }
        // Values it set (made NaN) are evaluated again, as after a
        // choice's: Flip Start Offset's reversed Offset (mitcad#3416),
        // checked, logged and previewed as if typed.
        if (m_presenter) {
          m_presenter->refresh(m_state);
        }
        for (const Slot& other : slotsOf(true)) {
          if (other.def->type == InputDef::Type::Value && std::isnan(m_state.value(other.key))) {
            evaluate(other.key);
          }
        }
      }
    }
    // Whole Opening (mitcad#1955): the picked free edges of the inputs it
    // decides as their whole openings (on), or as the edges they were
    // picked by (off; an opening read from the definition stays whole).
    for (const Slot& other : slotsOf(false)) {
      const InputDef& input = *other.def;
      if (input.type != InputDef::Type::Selection || !input.takesOpenings || input.wholeOpeningCheck != key) {
        continue;
      }
      Selection converted;
      for (const SelectionItem& item : std::as_const(m_state).items(other.key)) {
        const SelectionItem kept = on ? wholeOpeningItem(item) : singleFreeEdgeItem(item);
        if (!converted.contains(kept)) {
          converted.append(kept);
        }
      }
      if (converted != std::as_const(m_state).items(other.key)) {
        m_state.setItems(other.key, converted);
        selectionChanged(other.key); // logged, highlighted, previewed
      }
    }
    inputsChanged();
  };
  actions.objectChanged = [this](const QString& key, const QJsonObject& value) {
    autoOperationOverruled(key);
    m_state.setObject(key, value);
    if (const auto slot = slotOf(key); slot && slot->def->onChange) {
      slot->def->onChange(m_state, m_host);
    }
    inputsChanged();
  };
  actions.highlightRequested = [this](const Selection& items) {
    m_previewHighlights = items;
    updateHighlights();
  };
  actions.selectionActivated = [this](const QString& key) {
    activate(key);
    // Its button pressed again while it is the active one already (a value
    // field kept the keyboard): its picks are wanted, not the labels
    // (mitcad#4699).
    holdParameterLabels();
  };
  actions.selectionCleared = [this](const QString& key) {
    m_state.items(key).clear();
    activate(key);
    selectionChanged(key);
  };
  actions.itemMoved = [this](const QString& key, int from, int to) {
    Selection& items = m_state.items(key);
    if (from >= 0 && from < items.size() && to >= 0 && to < items.size()) {
      items.move(from, to);
      selectionChanged(key);
    }
  };
  actions.itemRemoved = [this](const QString& key, int index) {
    Selection& items = m_state.items(key);
    if (index >= 0 && index < items.size()) {
      items.removeAt(index);
      selectionChanged(key);
    }
  };
  actions.rowAdded = [this](const QString& list) {
    const int row = m_state.rows(list);
    m_state.setRows(list, row + 1);
    setRowDefaults();
    if (const int index = m_def.inputIndex(list); index >= 0 && m_def.inputs[index].onRowAdded) {
      m_def.inputs[index].onRowAdded(m_state, row);
    }
    m_presenter->refresh(m_state);
    QString first;
    for (const Slot& slot : slotsOf(false)) {
      if (slot.list == list && slot.row == row) {
        if (slot.def->type == InputDef::Type::Value) {
          evaluate(slot.key);
        } else if (slot.def->type == InputDef::Type::Selection && first.isEmpty()) {
          first = slot.key;
        }
      }
    }
    qDebug().noquote() << QStringLiteral("%1: added %2 row %3").arg(m_def.name, list).arg(row + 1);
    if (!first.isEmpty()) {
      activate(first);
    }
    // The row just added is the one being edited (mitcad#4639).
    setEditedRow(list, row);
    updateHighlights();
    inputsChanged();
  };
  actions.rowRemoved = [this](const QString& list, int index) {
    const int list_ = m_def.inputIndex(list);
    if (list_ < 0 || m_state.rows(list) <= m_def.inputs[list_].minRows) {
      return;
    }
    m_state.removeRow(list, index);
    if (m_def.inputs[list_].onRowRemoved) {
      m_def.inputs[list_].onRowRemoved(m_state, index);
    }
    qDebug().noquote() << QStringLiteral("%1: removed %2 row %3").arg(m_def.name, list).arg(index + 1);
    // The row being edited stays the same row (mitcad#4639); taken out,
    // none is (the last one then).
    if (const int edited = m_editedRows.value(list, -1); edited == index) {
      m_editedRows.remove(list);
    } else if (edited > index) {
      m_editedRows.insert(list, edited - 1);
    }
    m_presenter->refresh(m_state);
    for (const Slot& slot : slotsOf(false)) {
      if (slot.list == list && slot.def->type == InputDef::Type::Value) {
        evaluate(slot.key);
      }
    }
    if (m_active.startsWith(list + QLatin1Char('.'))) {
      activateFirstNeeded();
    }
    updateHighlights();
    inputsChanged();
  };
  // A row moved up or down (InputDef::orderedRows, mitcad#2506): its
  // inputs' values go with it.
  actions.rowMoved = [this](const QString& list, int from, int to) {
    const int count = m_state.rows(list);
    if (from == to || from < 0 || to < 0 || from >= count || to >= count) {
      return;
    }
    m_state.moveRow(list, from, to);
    qDebug().noquote() << QStringLiteral("%1: moved %2 row %3 to %4").arg(m_def.name, list).arg(from + 1).arg(to + 1);
    m_presenter->refresh(m_state);
    for (const Slot& slot : slotsOf(false)) {
      if (slot.list == list && slot.def->type == InputDef::Type::Value) {
        evaluate(slot.key);
      }
    }
    updateHighlights();
    inputsChanged();
  };
  actions.accepted = [this] {
    m_okAgain = false; // OK closes, also after a Shift + click that waited (mitcad#2670)
    commit();
  };
  actions.acceptedAgain = [this] { commitAgain(); };
  actions.acceptedThen = [this] { commitThen(); };
  actions.nameTyped = [this](const QString& text) { nameTyped(text); }; // mitcad#6699
  actions.rejected = [this] { cancel(); };

  // Both frontends can deliver edits while a preview computes. Numeric
  // motion replaces the pending value without cancelling useful work.
  {
    auto action = actions.textEdited;
    actions.textEdited = [this, action](const QString& key, const QString& value) {
      const auto slot = slotOf(key);
      if (slot && slot->def->type == InputDef::Type::Value) {
        // Typing takes over from a drag: nothing provisional of the drag
        // stays (mitcad#636).
        hideDragProxy(QStringLiteral("a value was typed"), true);
        m_valueCommits.typed(key);
        numericInputAction(key, [action, key, value] { action(key, value); }, true);
      } else if (slot && slot->def->type == InputDef::Type::Text) {
        // A text field's edits too, one pending per field (mitcad#3222): an
        // edit queued while the model computed ran after a later one taken
        // at once and put the older text back (a formula's closing bracket
        // lost: the field showed it, the command had not).
        numericInputAction(key, [action, key, value] { action(key, value); }, true);
      } else {
        inputAction([action, key, value] { action(key, value); });
      }
    };
  }
  {
    auto action = actions.valueCommitted;
    actions.valueCommitted = [this, action](const QString& key) {
      // Normalize the latest pending text, never a superseded expression.
      if (const auto pending = m_pendingNumbers.value(key)) {
        auto edited = std::move(*pending);
        *pending = [edited = std::move(edited), action, key] { edited(); action(key); };
      } else {
        // Of this text only: typed into again before the model is idle, the
        // input keeps what is typed (mitcad#6850).
        inputAction(m_valueCommits.ofTyped(key, [action, key] { action(key); }), false);
      }
    };
  }
  {
    auto action = actions.choiceChanged;
    actions.choiceChanged = [this, action](const QString& key, const QString& value) {
      inputAction([action, key, value] { action(key, value); });
    };
  }
  {
    auto action = actions.checkChanged;
    actions.checkChanged = [this, action](const QString& key, bool value) {
      inputAction([action, key, value] { action(key, value); });
    };
  }
  {
    auto action = actions.objectChanged;
    actions.objectChanged = [this, action](const QString& key, const QJsonObject& value) {
      inputAction([action, key, value] { action(key, value); });
    };
  }
  {
    auto action = actions.selectionActivated;
    actions.selectionActivated = [this, action](const QString& key) {
      inputAction([action, key] { action(key); });
    };
  }
  {
    auto action = actions.selectionCleared;
    actions.selectionCleared = [this, action](const QString& key) {
      structuralInputAction(key, [action, key] { action(key); });
    };
  }
  {
    auto action = actions.itemMoved;
    actions.itemMoved = [this, action](const QString& key, int from, int to) {
      structuralInputAction(key, [action, key, from, to] { action(key, from, to); });
    };
  }
  {
    auto action = actions.itemRemoved;
    actions.itemRemoved = [this, action](const QString& key, int index) {
      structuralInputAction(key, [action, key, index] { action(key, index); });
    };
  }
  {
    auto action = actions.rowAdded;
    actions.rowAdded = [this, action](const QString& key) {
      structuralInputAction(key, [action, key] { action(key); });
    };
  }
  {
    auto action = actions.rowRemoved;
    actions.rowRemoved = [this, action](const QString& key, int index) {
      structuralInputAction(key, [action, key, index] { action(key, index); });
    };
  }
  {
    auto action = actions.rowMoved;
    actions.rowMoved = [this, action](const QString& key, int from, int to) {
      structuralInputAction(key, [action, key, from, to] { action(key, from, to); });
    };
  }
  actions.valueFocused = [this](const QString& key, bool focused) { valueFocused(key, focused); };
  // The first key typed into a field given the keyboard: the value editor
  // at the input's arrow or ring (mitcad#4142).
  actions.givenValueTyped = [this](const QString& key, const QString& text) { return typeAtHandle(key, text); };
  // The button beside a choice (InputDef::onButton, mitcad#418): once the
  // model is idle, with the input's state; it changes no input itself.
  actions.buttonClicked = [this](const QString& key) {
    inputAction(
        [this, key] {
          const auto slot = slotOf(key);
          if (slot && slot->def->onButton) {
            qDebug().noquote() << QStringLiteral("%1: %2 button").arg(m_def.name, slot->def->label);
            slot->def->onButton(scopeOf(*slot), m_host);
          } else if (slot && slot->def->onButtonEdit) {
            // A button that fills in fields: the values it typed are
            // evaluated as typed ones are, and shown.
            qDebug().noquote() << QStringLiteral("%1: %2 button").arg(m_def.name, slot->def->label);
            // It can show a dialog in whose loop the design and this command
            // can close, as a note's action can (mitcad#8219).
            const QPointer<CommandSession> self(this);
            slot->def->onButtonEdit(m_state, m_host);
            if (!self || m_done || m_cancelRequested) {
              return;
            }
            for (const Slot& other : slotsOf(true)) {
              if (other.def->type == InputDef::Type::Value) {
                evaluate(other.key);
              }
            }
            if (m_presenter) {
              m_presenter->refresh(m_state);
            }
            inputsChanged();
          }
        },
        false);
  };
  // A note row's button (InputDef::onNoteAction, mitcad#655): once the
  // model is idle, with the row's state; the inputs that show the model
  // follow it (CommandDef::modelChanged) and are shown again.
  actions.noteAction = [this](const QString& key, int index) {
    inputAction(
        [this, key, index] {
          const auto slot = slotOf(key);
          if (slot && slot->def->onNoteAction) {
            qDebug().noquote() << QStringLiteral("%1: %2 action %3").arg(m_def.name, key).arg(index);
            // An action can show a menu (3D Print's Own settings, mitcad#655)
            // in whose loop the design and this command can close
            // (mitcad#3341).
            const QPointer<CommandSession> self(this);
            slot->def->onNoteAction(index, scopeOf(*slot), m_host);
            if (!self || m_done || m_cancelRequested) {
              return;
            }
          }
          // A button that changes the panel's values (InputDef::onNoteEdit,
          // idea A1): shown again as after a field's mark click.
          if (slot && slot->def->onNoteEdit) {
            qDebug().noquote() << QStringLiteral("%1: %2 edit %3").arg(m_def.name, key).arg(index);
            QHash<QString, QString> before;
            for (const Slot& other : slotsOf(true)) {
              if (other.def->type == InputDef::Type::Value) {
                before.insert(other.key, m_state.text(other.key));
              }
            }
            const int rows = m_state.rowsRevision();
            const QVector<QPair<QString, Selection>> picksBefore = heldPicks();
            slot->def->onNoteEdit(index, m_state, m_host);
            if (rowsEdited(rows, true)) { // a row added, moved … (mitcad#7196)
              inputsChanged();
              return;
            }
            showPicksSet(picksBefore);
            if (m_presenter) {
              m_presenter->refresh(m_state);
            }
            // The fields it set evaluated as if typed, so that what reads
            // them from the model follows; those left without a value too.
            for (const Slot& other : slotsOf(true)) {
              if (other.def->type == InputDef::Type::Value &&
                  (m_state.text(other.key) != before.value(other.key) || std::isnan(m_state.value(other.key)))) {
                evaluate(other.key);
              }
            }
            inputsChanged();
            return;
          }
          refreshInputs();
          // The handles where the model now puts them (mitcad#5529: Edit
          // Form's Undo Last Edit moves the picks back, their handles with
          // them).
          if (!m_done) {
            updateManipulators();
          }
        },
        false);
  };
  // A value field's mark (InputDef::onMark, mitcad#980: a Hole field's
  // Reset to size): once the model is idle, as a choice's change does: the
  // inputs it set shown again, those it left without a value evaluated.
  actions.markClicked = [this](const QString& key) {
    inputAction([this, key] {
      const auto slot = slotOf(key);
      if (!slot || !slot->def->onMark || !slot->def->markFor || slot->def->markFor(m_state).action.isEmpty()) {
        return;
      }
      qDebug().noquote() << QStringLiteral("%1: %2 mark clicked").arg(m_def.name, key);
      slot->def->onMark(m_state, m_host);
      if (m_presenter) {
        m_presenter->refresh(m_state);
      }
      for (const Slot& other : slotsOf(true)) {
        if (other.def->type == InputDef::Type::Value && std::isnan(m_state.value(other.key))) {
          evaluate(other.key);
        }
      }
      inputsChanged();
    });
  };
  actions.detached = [this] { presenterDetached(); };
  // The pointer over the panel's message (mitcad#1327): the places of the
  // preview's notices are painted in the view while it stays.
  actions.messageHovered = [this](bool on) { hoverMessage(on); };
  // The pointer over a failed row of the Affected components list
  // (mitcad#5895): where the cut's boolean failed, painted as a notice's
  // places are (empty: none any more).
  actions.cutTargetPlacesHovered = [this](const QJsonArray& places) {
    if (!m_done) {
      m_host.hoverNoticePlaces(QStringLiteral("cut target"), places, std::vector<BodyDisplay>());
    }
  };
  // The pointer over a note row (mitcad#1643): what the row is about.
  actions.noteHovered = [this](const QString& key, bool on) { hoverNote(key, on); };
  // Over a line of its table (mitcad#6149): what the line is about.
  actions.noteLineHovered = [this](const QString& key, int line) { hoverNote(key, line >= 0, line); };
  // The pointer over a row of an input's list of picks (mitcad#2064): that
  // pick.
  actions.pickHovered = [this](const QString& key, int index) { hoverPick(key, index); };
  // The pointer over a selection field's button (mitcad#4636): its picks
  // in its colour.
  actions.fieldHovered = [this](const QString& key, bool on) { hoverField(key, on); };
  // The pointer over a row of a choice's list (mitcad#1794): what the
  // row's option is about.
  actions.choiceHovered = [this](const QString& key, const QString& value) { hoverChoice(key, value); };
  // The pointer over a row of an inspection's answer (mitcad#1979): its
  // places, Measure's distance between its points.
  actions.resultHovered = [this](const QString& key, bool on) { hoverResult(key, on); };
  // A row chosen by its click, and a button under the rows (mitcad#5423:
  // Interference's pair and Isolate).
  actions.resultChosen = [this](const QString& key, bool beside) { chooseResult(key, beside); };
  actions.resultRowCommand = [this](const QString& id, const QStringList& keys) { runRowCommand(id, keys); };
  actions.resultAction = [this](int index) { runResultAction(index); };
  // Make Parameter… in a row's context menu (mitcad#4708).
  actions.resultMakeParameter = [this](const QString& key) { makeParameter(key); };
  // The button beside the message (mitcad#1634): Activate <component>
  // beside the refusal of picks of several components; once the model is
  // idle, the host activates it and keeps only its picks.
  actions.messageAction = [this] {
    inputAction([this] {
      if (m_activationOffer.isEmpty()) {
        return;
      }
      qDebug().noquote() << QStringLiteral("Panel %1 activate %2 clicked")
                                .arg(m_def.name, m_activationOffer.value(QStringLiteral("name")).toString());
      m_host.takeActivationOffer(*this);
      updateActivationOffer();
    });
  };
  // A link of an inspection's result ("point:x,y,z", Print Analysis'
  // thinnest wall, mitcad#620): the view shows that point of the design,
  // 20 mm across; "box:x0,y0,z0,x1,y1,z1" (a result row's faces,
  // Accessibility Analysis, mitcad#2638) shows that box.
  actions.resultLinkActivated = [this](const QString& link) {
    const bool isBox = link.startsWith(QStringLiteral("box:"));
    const QStringList numbers = link.startsWith(QStringLiteral("point:")) ? link.mid(6).split(QLatin1Char(','))
                                : isBox ? link.mid(4).split(QLatin1Char(','))
                                        : QStringList();
    if (numbers.size() != (isBox ? 6 : 3)) {
      return;
    }
    double at[6] = {0.0, 0.0, 0.0, 0.0, 0.0, 0.0};
    for (int i = 0; i < numbers.size(); ++i) {
      bool ok = false;
      at[i] = numbers.at(i).toDouble(&ok);
      if (!ok || !std::isfinite(at[i])) {
        return;
      }
    }
    Bnd_Box box;
    if (isBox) {
      box.Update(at[0], at[1], at[2], at[3], at[4], at[5]);
    } else {
      box.Update(at[0] - 10.0, at[1] - 10.0, at[2] - 10.0, at[0] + 10.0, at[1] + 10.0, at[2] + 10.0);
    }
    m_host.viewer().frameBox(box);
    qDebug().noquote() << QStringLiteral("%1: shows %2").arg(m_def.name, link);
  };
  presenter.setActions(std::move(actions));
  noteFeaturesBefore();
  refreshFeatureName({}); // the title row's name field (mitcad#6699)

  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type == InputDef::Type::Value) {
      evaluate(slot.key);
    } else if (slot.def->type == InputDef::Type::Selection) {
      logSelection(slot.key);
    }
  }
  for (const auto& rows : m_def.editedRows) {
    rows->evaluate(m_state, m_host, true);
  }
  listItems();
  // The selection made before the command may span components
  // (mitcad#1634): the new presenter shows the Activate button.
  m_activationOffer = QJsonObject();
  updateActivationOffer();
  const QVector<Slot> shown = slotsOf(true);
  m_selectionsComplete = selectionsSatisfied();
  for (const Slot& slot : shown) {
    if (slot.def->type == InputDef::Type::Selection) {
      m_shownSelections.insert(slot.key);
    }
  }
  m_presenter->refresh(m_state);
  activateFirstNeeded();
  refreshHeadingSummaries();
  logMarks(); // an edited feature's fields that do not follow (mitcad#980)
  if (m_def.inspect) {
    m_sectionBefore = m_host.section();
  }
  bool handles = static_cast<bool>(m_def.previewMarkers) || static_cast<bool>(m_def.previewMarkersIn) ||
                 static_cast<bool>(m_def.viewLines) || static_cast<bool>(m_def.pickMarkers) ||
                 static_cast<bool>(m_def.hoverMarker) || static_cast<bool>(m_def.viewZones);
  for (const Slot& slot : slotsOf(false)) {
    handles = handles || static_cast<bool>(slot.def->manipulator) || static_cast<bool>(slot.def->manipulators) ||
              static_cast<bool>(slot.def->previewManipulator) || static_cast<bool>(slot.def->toggles);
  }
  if (handles) {
    m_manipulators = new ManipulatorOverlay(m_host.viewer(), m_def.name);
    connect(m_manipulators, &ManipulatorOverlay::dragStarted, this, &CommandSession::manipulatorDragStarted);
    connect(m_manipulators, &ManipulatorOverlay::dragged, this,
            &CommandSession::manipulatorDragged);
    // A value editor kept open through its handle's drag follows the knob
    // (mitcad#4638).
    connect(m_manipulators, &ManipulatorOverlay::dragMoved, this, &CommandSession::followHandle);
    connect(m_manipulators, &ManipulatorOverlay::dragFinished, this, [this](const QString& key) {
      // The drag of a value editor's handle is over: losing the keyboard
      // closes the editor again (dragReleased gives it the keyboard back
      // after a release, mitcad#4638).
      m_valueBoxHeld = false;
      dragProxyFinished(key);
      // The input's answer to the drag's end (InputDef::onHandleReleased,
      // mitcad#5789), after the drag's last value, which may wait for the
      // model.
      if (const auto slot = slotOf(key); slot && slot->def->onHandleReleased) {
        inputAction([this, key] {
          const auto now = slotOf(key);
          if (!now || m_done || !now->def->onHandleReleased) {
            return;
          }
          ++m_generation;
          now->def->onHandleReleased(m_state, m_host);
          evaluate(key);
          // The other values it set back are evaluated again, as after Apply
          // (startNext), and a value editor open at a handle shows its
          // field's text (mitcad#8224: Edit Form's Transform, applied here).
          for (const Slot& other : slotsOf(false)) {
            if (other.key != key && other.def->type == InputDef::Type::Value &&
                std::isnan(m_state.value(other.key))) {
              evaluate(other.key);
            }
          }
          if (m_valueBox && m_valueBox->text() != m_state.text(m_valueBoxKey)) {
            m_valueBox->setText(m_state.text(m_valueBoxKey));
          }
          if (m_presenter) {
            m_presenter->refresh(m_state);
          }
          inputsChanged();
        });
      }
      // The plane dragged to is shown as a typed one (mitcad#3662): what
      // still cuts an older plane of the drag gives way to it.
      if (m_sectionDrag) {
        m_sectionDrag = false;
        qDebug().noquote() << QStringLiteral("Panel %1: the section's drag ended").arg(m_def.name);
        // At once, not with the answer below (mitcad#5028): a round of a
        // passed plane landing before it is not drawn.
        m_sectionReleased = true;
        m_host.endSectionDrag();
      }
      schedulePreview(0);
      scheduleRefinement();
    });
    connect(m_manipulators, &ManipulatorOverlay::toggled, this, &CommandSession::toggleElement);
    // A dimension's or an angle's value box clicked: a field there edits
    // it (mitcad#656).
    connect(m_manipulators, &ManipulatorOverlay::valueBoxClicked, this,
            [this](const QString& key, const QPoint& at) { openValueBox(key, at, true); });
    // Released after a drag: the value's panel field takes the keyboard; an
    // arrow or a ring clicked: a value editor at its knob (mitcad#3828).
    connect(m_manipulators, &ManipulatorOverlay::dragReleased, this, &CommandSession::dragReleased);
    connect(m_manipulators, &ManipulatorOverlay::handleClicked, this,
            [this](const QString& key, const QPoint& at) { openValueBox(key, at, false); });
    // The pointer on a value arrow: the row of the field a drag of it
    // changes drawn as hovered in the panel; none when it leaves
    // (mitcad#3833).
    connect(m_manipulators, &ManipulatorOverlay::arrowPointed, this, [this](const QString& key) {
      if (m_presenter != nullptr) {
        m_presenter->setInputHighlighted(key);
      }
    });
  }
  // Tab steps a choice with a cycle wherever the window has the keyboard
  // (mitcad#375: BUILD's auto length), or a selection's picks
  // (InputDef::tabPicks, mitcad#857).
  // The box at the cursor of a value (mitcad#375) follows the mouse too.
  if (std::any_of(m_def.inputs.begin(), m_def.inputs.end(), [](const InputDef& input) {
        return !input.tabCycle.isEmpty() || static_cast<bool>(input.tabCycleFor) || static_cast<bool>(input.tabPicks) ||
               input.cursorBox || input.viewKey != 0 || input.routed.has_value(); // its tooltip in the view
      }) ||
      m_def.backspace || m_def.undo) { // Backspace takes a route's last node back, Undo a session's change (mitcad#1713)
    if (auto* application = QCoreApplication::instance()) {
      application->installEventFilter(this);
    }
  }
  setUpPreviewHold(); // Ctrl held hides a feature's preview (mitcad#1421)
  createCursorBox();
  updateHighlights();
  updateManipulators();
  if (isEditing()) {
    qDebug().noquote() << QStringLiteral("Editing %1 with %2").arg(m_editUid, m_def.name);
  } else if (!m_analysis.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Editing %1 %2 with %3")
                              .arg(m_def.editedKind, m_analysis.value(QStringLiteral("name")).toString(), m_def.name);
  } else {
    qDebug().noquote() << QStringLiteral("Command %1 started").arg(m_def.name);
  }
  // The choices the panel starts with (P11: metric defaults), for UI tests.
  QStringList choices;
  for (const InputDef& input : m_def.inputs) {
    if (input.type == InputDef::Type::Choice && !input.unloggedAtStart) {
      choices << QStringLiteral("%1=%2").arg(input.id, m_state.choice(input.id));
    }
  }
  if (!choices.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 choices: %2").arg(m_def.name, choices.join(QStringLiteral(", ")));
  }
  // The check boxes too: an edited feature's stored options as the panel
  // shows them (mitcad#545: a symmetric circular pattern).
  QStringList checks;
  for (const InputDef& input : m_def.inputs) {
    if (input.type == InputDef::Type::Check || input.type == InputDef::Type::Flip) {
      checks << QStringLiteral("%1=%2").arg(input.id, m_state.checked(input.id) ? QStringLiteral("on")
                                                                                 : QStringLiteral("off"));
    }
  }
  if (!checks.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 checks: %2").arg(m_def.name, checks.join(QStringLiteral(", ")));
  }
  // Once the panel is shown and laid out.
  TestSync::singleShot(100, this, [this] {
    if (m_presenter != nullptr) {
      m_presenter->logLayout();
    }
  });
  // What the command shows beside its panel for the picks it started with
  // (mitcad#7326): once the window has the panel in its place.
  if (m_def.inputsFollowed) {
    TestSync::singleShot(0, this, [this] {
      if (!m_done && m_presenter != nullptr) {
        m_def.inputsFollowed(m_state, m_host);
      }
    });
  }
  m_previewTimer.start(0);
}

// ---------------------------------------------------------------------------
// Selection

const InputDef* CommandSession::activeInput() const {
  const auto slot = slotOf(m_active);
  return slot ? slot->def : nullptr;
}

bool CommandSession::activeTakes(SelectKind kind) const {
  const InputDef* input = activeInput();
  return input != nullptr && activeKinds(input).testFlag(kind);
}

bool CommandSession::activeAccepts(const SelectionItem& item) const {
  const InputDef* input = activeInput();
  return input != nullptr && activeKinds(input).testFlag(item.kind) && acceptsNow(input, item) &&
         isReferable(item);
}

WholePick CommandSession::wholePickOffered(WholePick whole) const {
  const InputDef* input = activeInput();
  if (m_done || m_suspended || input == nullptr || input->type != InputDef::Type::Selection || m_def.readsAlt ||
      m_def.sketchCommand || m_host.commandScope() != nullptr) {
    return WholePick::None;
  }
  // (While a job runs the model answers nothing: the input's own kinds.)
  const SelectFilter kinds = m_host.modelBusy() ? input->filter : activeKinds(input);
  return kinds.testFlag(whole == WholePick::Component ? SelectKind::Component : SelectKind::Body) ? whole
                                                                                                  : WholePick::None;
}

bool CommandSession::activeTakesSketchAxes() const {
  const InputDef* input = activeInput();
  return input != nullptr && !m_done && input->sketchAxes;
}

bool CommandSession::activeTakesSketchSnaps() const {
  const InputDef* input = activeInput();
  return input != nullptr && !m_done && input->sketchSnaps;
}

std::optional<SketchHandle> CommandSession::sketchHandle() const {
  if (m_done || !m_def.sketchHandle) {
    return std::nullopt;
  }
  return m_def.sketchHandle(m_state);
}

bool CommandSession::takesSketchPointer() const {
  if (m_done || m_suspended || !m_def.sketchPointer.event) {
    return false;
  }
  return !m_def.sketchPointer.takes || m_def.sketchPointer.takes(m_state);
}

SketchPointerAnswer CommandSession::sketchPointerEvent(const SketchPointerEvent& event) {
  if (!takesSketchPointer()) {
    return SketchPointerAnswer::Ignored;
  }
  // A copy: a choice made by the event changes the state.
  const CommandState state = m_state;
  const auto choose = [this](const QString& key, const QString& value) { this->choose(key, value); };
  return m_def.sketchPointer.event(event, state, choose);
}

std::vector<SketchGuide> CommandSession::sketchGuides() const {
  if (!takesSketchPointer() || !m_def.sketchPointer.guides) {
    return {};
  }
  return m_def.sketchPointer.guides(m_state);
}

void CommandSession::activateFirstNeeded() {
  // The one a choice names (InputDef::takenWhile, mitcad#7845).
  if (const QString taken = inputTakenNow(); !taken.isEmpty()) {
    activate(taken);
    return;
  }
  // The first selection that is still needed, else the first one; not one
  // that takes picks only when its row is clicked (mitcad#3642).
  QString first;
  QString needed;
  for (const Slot& slot : slotsOf(true)) {
    if (slot.def->type != InputDef::Type::Selection || slot.def->chosenByClick) {
      continue;
    }
    if (first.isEmpty()) {
      first = slot.key;
    }
    // An optional input that takes the picks while it is empty
    // (InputDef::picksWhileEmpty, mitcad#4619) counts as needing them, and
    // so does one whose pick is gone (mitcad#7366).
    const qsizetype count = m_state.items(slot.key).size();
    if (needed.isEmpty() &&
        (count < slot.def->min || (slot.def->picksWhileEmpty && count == 0) || pickIsGone(slot))) {
      needed = slot.key;
    }
  }
  if (needed.isEmpty()) {
    // The first input full of a selection made before the command: the
    // input that opts in takes the next picks (mitcad#3168).
    const QString after = inputAfterPreselection();
    if (!after.isEmpty()) {
      if (after != m_active) {
        const auto slot = slotOf(after);
        qDebug().noquote() << QStringLiteral("Panel %1 %2 takes the next picks after the selection made before "
                                             "the command")
                                  .arg(m_def.name, slot ? slot->def->labelIn(scopeOf(*slot)) : after);
      }
      activate(after);
      return;
    }
  }
  activate(needed.isEmpty() ? first : needed);
}

QString CommandSession::inputAfterPreselection() const {
  if (m_preselectedInputs.isEmpty()) {
    return {};
  }
  bool first = true;
  for (const Slot& slot : slotsOf(true)) {
    if (slot.def->type != InputDef::Type::Selection || slot.def->chosenByClick) {
      continue;
    }
    const int max = slot.def->maxWhen(isEditing());
    const bool room = max == 0 || m_state.items(slot.key).size() < max;
    if (first) {
      // An input that takes several items keeps the clicks (Fillet's
      // Edges); so does one the selection did not fill.
      if (room || !m_preselectedInputs.contains(slot.key)) {
        return {};
      }
      first = false;
      continue;
    }
    if (slot.def->activeAfterPreselection && room) {
      return slot.key;
    }
  }
  return {};
}

void CommandSession::activate(const QString& key) {
  const QString previous = m_active;
  m_active = key;
  const InputDef* input = activeInput();
  if (input == nullptr) {
    m_active.clear();
  }
  // A selection that takes more picks now takes them: no parameter labels
  // over the view while it does (mitcad#4699).
  if (previous != m_active) {
    holdParameterLabels();
  }
  // An input drawn only while it takes the picks (InputDef::chosenByClick,
  // mitcad#3642) is drawn or no longer drawn.
  if (previous != m_active) {
    const auto chosenByClick = [this](const QString& slotKey) {
      if (slotKey.isEmpty()) {
        return false;
      }
      const auto slot = slotOf(slotKey);
      return slot.has_value() && slot->def->chosenByClick;
    };
    if (chosenByClick(previous) || chosenByClick(m_active)) {
      updateHighlights();
    }
  }
  // Another input takes the picks: the provisional marker of what a click
  // would have given the one before goes (mitcad#3467).
  if (m_hoverMarker && m_hoverMarker->input != m_active) {
    clearHoverMarker();
  }
  if (input != nullptr) {
    chooseTaken(*input); // mitcad#7845
  }
  if (m_presenter) {
    m_presenter->setActiveSelection(m_active);
  }
  // Dots that show only while their input takes the picks
  // (InputDef::togglesWhileActive, mitcad#7161).
  if (previous != m_active && std::any_of(m_def.inputs.cbegin(), m_def.inputs.cend(),
                                          [](const InputDef& each) { return each.togglesWhileActive; })) {
    updateManipulators();
  }
  OcctViewer& viewer = m_host.viewer();
  // A placement input picks the model before the planes in front of it
  // (mitcad#656).
  viewer.setPlanesBehind(input != nullptr && input->places);
  // An extent's object: a face in front of an origin plane is the pick,
  // also one of another component (mitcad#762).
  viewer.setPlanesByDepth(input != nullptr && input->planesByDepth);
  // Patch's edges: a surface body's free edge picks its opening (mitcad#1927).
  viewer.setOpeningEdges(input != nullptr && input->takesOpenings);
  // The milling outline picks: edges win within a wider reach of the
  // pointer (AF3b P3), applied with the pick filter below.
  viewer.setEdgesFirst(input != nullptr && input->type == InputDef::Type::Selection && input->edgesFirst);
  // Measure's Faces, Edges and Vertices: a body's corner or edge before the
  // sketch point or line on it, but the edited sketch's own (mitcad#869).
  viewer.setSketchesBehind(input != nullptr && input->sketchesBehind, m_host.editedSketch());
  // Revolve's, Sweep's and Loft's Profiles: a region before a sketch curve
  // across it (mitcad#3447).
  viewer.setCurvesBehindProfiles(input != nullptr && input->curvesBehindProfiles);
  // Extrude's and Emboss's Profiles: a letter or counter before the text's
  // outline around it (mitcad#4339).
  viewer.setTextOutlinesBehindLetters(input != nullptr && input->textOutlinesBehindLetters);
  // An input that takes sketch profiles: the regions on offer drawn over
  // the bodies and picked before the faces in front of them, also where
  // their plane lies inside a body (mitcad#1222).
  viewer.setProfilesFirst(input != nullptr && input->filter.testFlag(SelectKind::Profile));
  // Extrude's Profiles: the Sketch's regions before another sketch's
  // lying on them (mitcad#5378).
  applyProfilesFirstOf();
  // Move/Copy's Origin Point and Target Point: the point a click takes
  // marked, and the close-up beside the pick list (mitcad#3544); another
  // input closes a list that shows one.
  // Measure's Points on Faces too (mitcad#4114), whose mark follows the
  // pointer over the face, without the face's highlight.
  const bool clickPoints = input != nullptr && input->type == InputDef::Type::Selection && input->clickPoints;
  viewer.setPointPickCue(
      input != nullptr && input->type == InputDef::Type::Selection && (input->pickCloseUp || clickPoints)
          ? m_def.name + QLatin1Char('/') + input->id
          : QString(),
      input == nullptr || input->pickCloseUpFaces);
  // Nor under a whole thing's own highlight (mitcad#7845).
  listWholeThings(input);
  viewer.setHoverHighlightShown(!clickPoints && !(input != nullptr && input->wholeThings));
  viewer.setExactFacePicks(clickPoints); // the point under the pointer, not OCCT's nearest
  if (input == nullptr) {
    viewer.setPickFilter(SelectFilter());
    viewer.setKeepsBusyClicks(false); // no input takes a click (mitcad#3827)
    updateGhosts();
    m_activeFilter = SelectFilter();
    m_host.setConstructionHidden(false);
    m_host.inputActivated(SelectFilter());
    followToolOverlays();
    return;
  }
  // A consumed tool's other occurrences drawn for its input (mitcad#561),
  // before the pick filter makes them pickable.
  followToolOverlays();
  applyPickFilter(input);
  // Before the input logs its pick places: the ghosts let picks through.
  updateGhosts();
  // The hover in the input's colour, the view's Hover over what it is not
  // readable on (a construction curve's orange under Input2, mitcad#3180).
  if (m_presenter) {
    viewer.setInputHoverColor(activeHoverColor());
  }
  showActiveKinds(input);
  // Where a click hits each face, edge or vertex of the input's kinds that
  // it refuses, after the host's pick places, for UI tests of
  // InputDef::refusedHint (mitcad#857; only on request, as those).
  // MITCAD_LOG_REFUSED_PICKS=0 leaves them out (mitcad#4686): the search
  // tries every face, edge and vertex shown twice, minutes on a large
  // design under a software renderer, for a test that reads none of them.
  // Only the items MITCAD_LOG_PICKS_ONLY names when it is set, as the
  // pick places (mitcad#5736).
  if (input->refusedHint && qEnvironmentVariableIsSet("MITCAD_LOG_PICKS") &&
      qEnvironmentVariable("MITCAD_LOG_REFUSED_PICKS") != QLatin1String("0") &&
      (m_activeFilter & (SelectKind::Face | SelectKind::Edge | SelectKind::Vertex))) {
    for (const auto& [item, at] : viewer.refusedPickPoints(m_activeFilter, OcctViewer::loggedPlacesWanted())) {
      const QPoint point = viewer.mapTo(viewer.window(), at);
      qDebug().noquote() << QStringLiteral("Pick refused %1 %2/%3%4 at %5,%6")
                                .arg(SelectionItem::kindName(item.kind), item.owner, item.name,
                                     item.occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + item.occurrence)
                                .arg(point.x())
                                .arg(point.y());
    }
  }
  m_host.showHint(selectionHint(inputPrompt(input)));
  updateHoverChain();
}

QString CommandSession::inputPrompt(const InputDef* input) const {
  // The status line's own strings, as before mitcad#4890: their
  // translations ("%1: select %2.") are read by the language tests. The
  // row named as the panel shows it now ("select Place On", mitcad#5568;
  // Frame Plate's "select Joints", mitcad#8029), not in lower case.
  const QString own = inputRequest(input);
  if (!own.isEmpty()) {
    return tr("%1: %2").arg(m_def.name, own);
  }
  const auto slot = slotOf(m_active);
  return tr("%1: select %2.").arg(m_def.name, input->labelIn(slot ? scopeOf(*slot) : m_state));
}

QString CommandSession::inputRequest(const InputDef* input) const {
  // The input's own words where it has them (InputDef::missingText,
  // mitcad#4533: Mount Component's "Click its mount holes").
  QString own;
  if (input->missingText) {
    try {
      own = input->missingText(m_state, m_host);
    } catch (const std::exception&) {
      own.clear();
    }
  }
  return own;
}

QString CommandSession::selectionHint(QString hint) const {
  if (const InputDef* input = activeInput(); input && !input->keepOnRepick) {
    hint += tr(" Click a selected item to remove it; ✕ clears this input.");
  }
  return hint;
}

SelectFilter CommandSession::activeKinds(const InputDef* input) const {
  const auto slot = slotOf(m_active);
  return input->filterIn(slot ? scopeOf(*slot) : m_state);
}

void CommandSession::showActiveKinds(const InputDef* input) {
  // What the input takes now (InputDef::filterNow, mitcad#394):
  // construction geometry hidden while an input that hides it takes none.
  // The origin stays as its light bulb shows it (mitcad#1030).
  const SelectFilter kinds = activeKinds(input);
  if (input->filterNow && kinds != m_activeFilter) {
    qDebug().noquote() << QStringLiteral("%1 %2 takes now: %3").arg(m_def.name, input->label, selectFilterText(kinds));
  }
  m_activeFilter = kinds;
  m_shownPickedState = pickedState();
  m_host.setConstructionHidden(input->hidesConstruction && !(m_activeFilter & kConstructionGeometry));
  m_host.inputActivated(m_activeFilter | input->snapKinds);
}

QString CommandSession::pickedState() const {
  QStringList picks;
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type != InputDef::Type::Selection) {
      continue;
    }
    picks << slot.key;
    for (const SelectionItem& item : m_state.items(slot.key)) {
      picks << item.logDescription();
    }
  }
  return picks.join(QLatin1Char('\n'));
}

void CommandSession::followActiveKinds() {
  const InputDef* input = activeInput();
  if (input == nullptr || (!input->filterNow && !input->testNow) || m_done) {
    return;
  }
  if (activeKinds(input) != m_activeFilter) {
    applyPickFilter(input);
    showActiveKinds(input);
  } else if (input->testNow && pickedState() != m_shownPickedState) {
    // The same kinds, another test after a pick: what a click takes, and
    // so the pick places, may differ.
    applyPickFilter(input);
    showActiveKinds(input);
  } else {
    // The same kinds, another test: the hover asks the test again.
    applyPickFilter(input);
  }
}

void CommandSession::applyPickFilter(const InputDef* input) {
  OcctViewer& viewer = m_host.viewer();
  const SelectionScope* scope = m_host.commandScope();
  const SelectFilter kinds = activeKinds(input);
  // A click on the model while the preview computes, which the view cannot
  // pick then, is the pick input's once the preview has ended (mitcad#3827:
  // a Fillet edge clicked meanwhile was lost without a word). Not a click
  // a command takes on its plane or sketch at once.
  viewer.setKeepsBusyClicks(input->type == InputDef::Type::Selection && !m_def.sketchCommand &&
                            !(m_def.cursorPlane && m_def.cursorPlaneClicked) && !m_def.sketchPointer.event);
  if (scope == nullptr) {
    // What a 3D sketch's snaps find beside the input's own kinds
    // (InputDef::snapKinds, mitcad#6144): other sketches' points too.
    const bool snaps = input->sketchSnaps && input->snapKinds != SelectFilter();
    viewer.setPickFilter(kinds | input->snapKinds, [this, input, snaps](const SelectionItem& item) {
      return snaps || ((acceptsNow(input, item) || routedTo(item) != nullptr) && isReferable(item));
    });
    applyRefusedFaces(input);
    return;
  }
  // Through the host's selection filter context (mitcad#217): its rows
  // decide clicks and windows, Shift widens a click to its empty rows; the
  // input's own test always holds. Sketches other than the edited one have
  // a row of their own (Project's, mitcad#904).
  const QString edited = m_host.editedSketch();
  viewer.setPickScope(kinds & scope->kinds(false), kinds & scope->kinds(true),
                      [this, input, scope, edited](const SelectionItem& item, const PickCase& how) {
                        return (acceptsNow(input, item) || routedTo(item) != nullptr) && isReferable(item) &&
                               scopeAccepts(*scope, item, how, edited, SketchRowOf());
                      });
  applyRefusedFaces(input);
}

void CommandSession::applyRefusedFaces(const InputDef* input) {
  if (!input->refusedFaceHides || !input->refusedHint) {
    return; // the filter just set ended the input's before
  }
  m_host.viewer().setRefusedFacesHide([this, input](const SelectionItem& item) {
    if (acceptsNow(input, item) || routedTo(item) != nullptr) {
      return false;
    }
    const auto slot = slotOf(m_active);
    return !input->refusedHint(item, slot && slot->def == input ? scopeOf(*slot) : m_state).isEmpty();
  });
}

bool CommandSession::acceptsNow(const InputDef* input, const SelectionItem& item) const {
  if (!input->filterNow && !input->testNow) {
    return input->accepts(item);
  }
  const auto slot = slotOf(m_active);
  return input->acceptsIn(item, slot && slot->def == input ? scopeOf(*slot) : m_state);
}

void CommandSession::scopeChanged() {
  if (const InputDef* input = activeInput(); input != nullptr && !m_done) {
    applyPickFilter(input);
  }
}

// Items made by the previewed feature itself, such as a fillet's own faces
// on a preview body, cannot be its input; items the preview changed are
// taken as the items they come from (referable, mitcad#1458).
bool CommandSession::isReferable(const SelectionItem& item) const {
  return referable(item).has_value();
}

void CommandSession::picked(const Selection& items, Qt::KeyboardModifiers modifiers, bool window, quint64 click) {
  // Set aside, the panel takes no picks either (mitcad#1844: a drag where
  // a hidden handle was).
  if (m_suspended || (m_presenter && !m_presenter->inputEnabled(m_active))) { return; }
  if (m_host.modelBusy()) {
    // How long the pick waited for the model's job, on a UI test's slow
    // step (mitcad#5772).
    QElapsedTimer waited;
    waited.start();
    inputAction([this, items, modifiers, window, click, waited] {
      StepTimings::add(QStringLiteral("pick waited for the model"), waited.elapsed());
      picked(items, modifiers, window, click);
    });
    return;
  }
  ++m_takingInputs;
  const auto taken = qScopeGuard([this] { inputTaken(); });
  // What the pick takes until it goes in (the input's test, the
  // item it names, what the input takes of it), on a UI test's slow step
  // (mitcad#5772); ended before a question about the pick, whose own event
  // loop runs the next steps.
  ScopedTiming checks("command pick");
  // Shift with Alt named the component picked (mitcad#8142): it neither adds
  // nor places at once.
  modifiers = wholePickSelectionKeys(modifiers);
  // The view's click that clickedAt took already, on the command's plane or
  // as the item under it (mitcad#1713): its own pick is the same click.
  if (click != 0 && click == m_clickTaken) {
    qDebug().noquote() << QStringLiteral("%1: the click's own pick is not taken again").arg(m_def.name);
    return;
  }
  ++m_generation;
  const InputDef* input = activeInput();
  if (input == nullptr || m_done) {
    if (!m_done) {
      // For UI tests: a click or a window the view took itself while no input
      // takes picks (mitcad#7574: Edit Form's cage keeps its own from it).
      qDebug().noquote() << QStringLiteral("%1: the view's %2 picked %3 item(s), taken by no input")
                                .arg(m_def.name, window ? QStringLiteral("window") : QStringLiteral("click"))
                                .arg(items.size());
    }
    return;
  }
  // A Ctrl + click (Cmd on macOS) that chains (CommandDef::ctrlClickChains,
  // mitcad#5069: Measure): the pair's second input takes the click, and
  // its pick moves into the first one once the click is taken (below).
  QString chainFrom;
  if (!window && !items.isEmpty() && modifiers.testFlag(Qt::ControlModifier) &&
      !modifiers.testFlag(Qt::ShiftModifier)) {
    if (const auto chain = chainOf(items.first())) {
      if (chain->second != m_active) {
        activate(chain->second);
        input = activeInput();
        if (input == nullptr) {
          return;
        }
      }
      chainFrom = chain->first;
    }
  }
  // A Ctrl + click (Cmd on macOS) on an item that an input of one item
  // also holds several of (InputDef::ctrlAddsKinds, mitcad#4419: Measure's
  // Selection 1, several edges): that input takes the click, whichever
  // input takes the picks now, and adds the item or takes it out. Not a
  // window, not Ctrl + Shift; not while it holds items of another kind.
  bool ctrlAdds = false;
  if (chainFrom.isEmpty() && !window && !items.isEmpty() && modifiers.testFlag(Qt::ControlModifier) &&
      !modifiers.testFlag(Qt::ShiftModifier)) {
    const SelectionItem& clicked = items.first();
    for (const Slot& slot : slotsOf(true)) {
      const InputDef* target = slot.def;
      if (!slot.list.isEmpty() || target->type != InputDef::Type::Selection ||
          !target->ctrlAddsKinds.testFlag(clicked.kind) || !acceptsNow(target, clicked)) {
        continue;
      }
      const Selection& held = m_state.items(slot.key);
      if (!std::all_of(held.cbegin(), held.cend(),
                       [&clicked](const SelectionItem& item) { return item.kind == clicked.kind; })) {
        // Picks of another kind that the click turns into picks of its own
        // kind (InputDef::ctrlClickTurns, mitcad#5421: Measure's faces into
        // the edges of a boundary loop); else a plain click.
        if (!target->ctrlClickTurns) {
          continue;
        }
        const std::optional<Selection> turned = target->ctrlClickTurns(clicked, m_state, m_host);
        if (!turned || turned->isEmpty()) {
          continue;
        }
        if (slot.key != m_active) {
          activate(slot.key);
          if (activeInput() == nullptr) {
            return;
          }
        }
        if (click != 0) {
          m_clickTaken = click;
        }
        m_hoverMarker.reset();
        m_hoverMarkerItem = SelectionItem();
        qDebug().noquote() << QStringLiteral("%1 %2: Ctrl+click on %3 turns %4 %5 into %6 %7")
                                  .arg(m_def.name, target->label, clicked.logDescription())
                                  .arg(held.size())
                                  .arg(SelectionItem::kindName(held.first().kind, static_cast<int>(held.size())))
                                  .arg(turned->size())
                                  .arg(SelectionItem::kindName(turned->first().kind, static_cast<int>(turned->size())));
        m_state.setItems(slot.key, *turned);
        selectionChanged(slot.key);
        advanceIfFull();
        moveKeyboardToValues();
        return;
      }
      if (slot.key != m_active) {
        activate(slot.key);
        input = activeInput();
        if (input == nullptr) {
          return;
        }
      }
      ctrlAdds = true;
      qDebug().noquote() << QStringLiteral("%1 %2: Ctrl+click adds or takes out %3")
                                .arg(m_def.name, input->label, clicked.logDescription());
      break;
    }
  }
  const QString key = m_active;
  // The click takes what the provisional marker showed (mitcad#3467): the
  // pick's own marker stands there now, the next move asks again.
  m_hoverMarker.reset();
  m_hoverMarkerItem = SelectionItem();
  // A click on an item that goes to another input (InputDef::routed,
  // mitcad#8068: a face beside Extrude's sketch profiles).
  if (!window && !ctrlAdds && chainFrom.isEmpty() && !items.isEmpty() && takeRouted(items.first(), click)) {
    return;
  }
  // One item in an edit where a new feature takes several (mitcad#2670);
  // any number by a Ctrl + click that adds (mitcad#4419).
  const int max = ctrlAdds ? 0 : input->maxWhen(isEditing());
  Selection accepted;
  Selection raw; // as picked, with where the click hit
  bool refusalTold = false; // the status line said why an item was not taken
  for (const SelectionItem& item : items) {
    // An item the preview changed is the item it comes from (mitcad#1458).
    const std::optional<SelectionItem> named = acceptsNow(input, item) ? referable(item) : std::nullopt;
    if (named) {
      if (named->name != item.name) {
        qDebug().noquote() << QStringLiteral("%1 %2: %3 of the preview taken as %4")
                                  .arg(m_def.name, input->label, item.logDescription(), named->name);
      }
      const SelectionItem entry = input->takenIn(*named, m_state, m_host);
      if (input->wholeThings && !entry.isValid()) {
        // Nothing there the input takes (mitcad#7845).
        if (!window) {
          refuseWholeThing(*input, *named);
          refusalTold = true;
        }
        continue;
      }
      accepted.append(entry);
      raw.append(*named);
    } else if (input->refusesMeshes && item.geometry == QStringLiteral("mesh") && input->filter.testFlag(item.kind)) {
      // A mesh body picked in the browser (the view does not offer one):
      // say why it is not taken (mitcad#399).
      qDebug().noquote() << QStringLiteral("%1 %2: %3 not taken: a mesh body")
                                .arg(m_def.name, input->label, item.logDescription());
      m_host.showHint(tr("%1 works on solid and surface bodies; %2 is a mesh body (triangles without surfaces).")
                          .arg(m_def.name, m_host.itemText(item)));
      refusalTold = true;
    }
  }
  // Shift + click on an input of one item that places (mitcad#451): the
  // pick taken, then OK. Not a window, not with Ctrl (Ctrl + Shift adds).
  const bool shiftApplies = !window && input->shiftClickApplies && max == 1 &&
                            modifiers.testFlag(Qt::ShiftModifier) && !modifiers.testFlag(Qt::ControlModifier);
  // A click on another component's geometry may ask to activate that
  // component first (mitcad#960, the Construct commands' question), or
  // activate it (mitcad#1634, a feature that changes the picked body):
  // before the pick goes in and previews, not for a pick a click takes out
  // again.
  if (!window && !accepted.isEmpty() && !isEditing() &&
      !containsEntry(m_state.items(key), accepted.first(), resolver())) {
    checks.finish();
    m_host.pickComing(m_def, *input, raw.first());
    if (m_done || activeInput() != input) {
      return;
    }
  }
  // Another component's origin, from its Origin folder in the Browser
  // (mitcad#3322), unless the question above activated that component:
  // not taken, the status bar saying why; taken by the joint family's
  // origins (InputDef::takesOtherOrigins, mitcad#6000).
  {
    Selection keptAccepted;
    Selection keptRaw;
    QString why;
    for (int i = 0; i < static_cast<int>(raw.size()); ++i) {
      const QString refusal = m_host.originRefusal(raw.at(i), input->takesOtherOrigins);
      if (refusal.isEmpty()) {
        keptAccepted.append(accepted.at(i));
        keptRaw.append(raw.at(i));
        continue;
      }
      qDebug().noquote() << QStringLiteral("%1 %2: %3 not taken: %4")
                                .arg(m_def.name, input->label, raw.at(i).logDescription(), logname::text(refusal));
      if (why.isEmpty()) {
        why = refusal;
      }
    }
    if (!why.isEmpty()) {
      m_host.showHint(why);
      accepted = keptAccepted;
      raw = keptRaw;
      if (accepted.isEmpty()) {
        return;
      }
    }
  }
  // The chain (mitcad#5069): the second input's picks are the first one's
  // now, and the click goes into the emptied second one (Measure: from the
  // last pick to the new one).
  if (!chainFrom.isEmpty() && !accepted.isEmpty()) {
    const Selection moved = m_state.items(key);
    m_state.setItems(chainFrom, moved);
    m_state.setItems(key, Selection());
    const auto from = slotOf(chainFrom);
    qDebug().noquote() << QStringLiteral("%1: Ctrl+click chains: %2 into %3, %4 into %2")
                              .arg(m_def.name, input->label, from ? from->def->label : chainFrom,
                                   raw.first().logDescription());
    selectionChanged(chainFrom); // its reaction, logged and highlighted
    if (m_done || activeInput() != input) {
      return;
    }
  }
  Selection& selection = m_state.items(key);
  // One entry per model item: a profile clicked where the view shows it is
  // the entry the newest profile or the edited definition put there, under
  // whatever key or occurrence (mitcad#199). A piece of a region a sketch
  // edit split is part of the entry that means the whole region: a click
  // takes just that piece out (mitcad#410).
  const ItemResolver resolve = resolver();
  const Selection heldBefore = selection;
  // What the user changed before the pick, not what the pick's own
  // reaction sets (Thread's suggested size): the kept settings leave only
  // those as they are (mitcad#1298, selectionChanged).
  if (m_def.settingsKey) {
    m_changedBeforePick = changedSinceStart();
  }
  // The item the click before this one picked (a double click's first
  // click, InputDef::doubleClickPicks); this click's own from here.
  const SelectionItem previousClick = std::exchange(m_lastClickItem, SelectionItem());
  if (!window && click != 0 && !accepted.isEmpty()) {
    m_lastClickItem = accepted.first();
  }
  // A double click's second click on what its first one picked, by an
  // input that takes more for it (mitcad#5278: Project's loop or chain of
  // another sketch's curve): the item stays picked, never taken out
  // again, and what it brings is added; Ctrl and Shift change nothing.
  std::optional<InputDef::DoubleClickPicks> doubled;
  if (!window && click != 0 && !accepted.isEmpty() && input->doubleClickPicks && previousClick.isValid() &&
      previousClick == accepted.first() && m_host.viewer().clickWasDoubleClick(click)) {
    doubled = input->doubleClickPicks(raw.first(), m_host);
  }
  if (doubled) {
    m_clickTaken = click;
    const SelectionItem& item = accepted.first();
    if (!containsEntry(selection, item, resolve) && (max == 0 || selection.size() < max)) {
      selection.append(item);
    }
    Selection added;
    for (const SelectionItem& member : std::as_const(doubled->items)) {
      if (!acceptsNow(input, member)) {
        continue;
      }
      const SelectionItem entry = input->takenIn(member, m_state, m_host);
      if (containsEntry(selection, entry, resolve) || (max != 0 && selection.size() >= max)) {
        continue;
      }
      selection.append(entry);
      added.append(entry);
    }
    qDebug().noquote() << QStringLiteral("%1 %2: double-click on %3: %4")
                              .arg(m_def.name, input->label, item.logDescription(), doubled->words);
    if (m_def.appliesEachPick) {
      m_pickBatch = PickBatch{item, added, doubled->words};
    }
  } else if (window) {
    // A window keeps one kind, and adds to what is there. Through a
    // selection filter context (mitcad#217) it keeps every kind the
    // context let it take.
    const bool scoped = m_host.commandScope() != nullptr;
    const SelectKind kind = scoped ? SelectKind::None : preferredKind(accepted);
    // Around a text it leaves the openings in the letters open (mitcad#7368).
    const auto slot = slotOf(key);
    const Selection framed =
        slot && takesWholeTexts(*slot) ? withoutFramedOpenings(accepted, resolve, textsOf()) : accepted;
    for (const SelectionItem& item : framed) {
      if ((scoped || item.kind == kind) && !containsEntry(selection, item, resolve) &&
          (max == 0 || selection.size() < max)) {
        selection.append(item);
      }
    }
  } else if (!accepted.isEmpty()) {
    // (Should clickedAt come after it, the click is taken: mitcad#1713.)
    if (click != 0) {
      m_clickTaken = click;
    }
    // A click toggles; an input of one item takes the new one instead. A
    // Shift + click that places (mitcad#451) keeps the item picked already.
    const SelectionItem& item = accepted.first();
    if (containsEntry(selection, item, resolve)) {
      const bool chooses = input->repickChooses && input->repickChooses(raw.first(), m_state, m_host);
      if (!input->keepOnRepick && !shiftApplies && !chooses) {
        removeEntry(selection, item, resolve);
      }
    } else if (max == 1) {
      selection = {item};
    } else if (max == 0 || selection.size() < max) {
      selection.append(item);
    }
    if (input->onPick && containsEntry(selection, item, resolve)) {
      input->onPick(raw.first(), m_state, m_host);
      if (input->places && !m_clearedOnce) {
        m_clearAfterPick = true;
      }
      if (m_presenter) {
        m_presenter->refresh(m_state);
      }
      // Values the pick set (positions, a centre) are evaluated again.
      for (const Slot& slot : slotsOf(false)) {
        if (slot.def->type == InputDef::Type::Value && std::isnan(m_state.value(slot.key))) {
          evaluate(slot.key);
        }
      }
    }
  } else {
    // A click on an item of the input's kinds that it does not take: what
    // to click instead, in the status bar (InputDef::refusedHint,
    // mitcad#857). A click on nothing changes nothing in a command, unless
    // it clears the picks on empty space (CommandDef::emptyClickClears,
    // mitcad#5069: Measure).
    m_changedBeforePick.reset();
    if (window) {
      return;
    }
    const std::optional<SelectionItem> refused =
        !items.isEmpty() ? std::optional<SelectionItem>(items.first()) : m_host.viewer().takeRefusedClick();
    const bool plain = !modifiers.testFlag(Qt::ControlModifier) && !modifiers.testFlag(Qt::ShiftModifier) &&
                       !modifiers.testFlag(Qt::AltModifier) && !modifiers.testFlag(Qt::MetaModifier);
    if (m_def.emptyClickClears && items.isEmpty() && !refused && click != 0 && plain &&
        m_host.viewer().emptySpaceAt(m_host.viewer().clickPosition())) {
      clearPicksOnEmptyClick();
      return;
    }
    // The preview's own item, or one whose item before it cannot be told:
    // why, and that Ctrl held shows the part's own (mitcad#1458).
    if (refused && (acceptsNow(input, *refused) || routedTo(*refused) != nullptr)) {
      const QString why = previewRefusal(*refused);
      if (!why.isEmpty()) {
        qDebug().noquote() << QStringLiteral("%1 %2: %3 not taken: %4")
                                  .arg(m_def.name, input->label, refused->logDescription(), logname::text(why));
        m_host.showHint(why);
        return;
      }
    }
    if (input->refusedHint) {
      // In the input's scope, as its pick rule (acceptsNow): a list row's
      // input reads its own row (mitcad#3067).
      const auto slot = slotOf(m_active);
      const CommandState scope = slot && slot->def == input ? scopeOf(*slot) : m_state;
      const QString hint = refused ? input->refusedHint(*refused, scope) : QString();
      if (!hint.isEmpty()) {
        qDebug().noquote() << QStringLiteral("%1 %2: %3 not taken: %4")
                                  .arg(m_def.name, input->label, refused->logDescription(), logname::text(hint));
        m_host.showHint(hint);
        return;
      }
    }
    if (refused && !refusalTold) {
      // Without words of the input's own: what the row wants, in the
      // command's words (mitcad#4890: "Router Edge: Select edges of the
      // face."), so that a refused pick is never met with silence.
      // The log line starts with words of its own and has no "<command>
      // <row>: " in it: UI tests read those lines as the row's state
      // (tools/ui-intersection-curve-test.sh reads "Sweep Path: ").
      const QString own = inputRequest(input);
      qDebug().noquote() << QStringLiteral("Refused pick %1 for %2's %3 row (%4)")
                                .arg(refused->logDescription(), m_def.name, input->label,
                                     own.isEmpty() ? QStringLiteral("select %1").arg(input->label)
                                                   : own);
      m_host.showHint(selectionHint(inputPrompt(input)));
    }
    return;
  }
  // The last letter of a text picked, by a click or a frame: the text
  // (mitcad#7368).
  takeWholeTexts(key, heldBefore);
  if (key == m_routedKey) {
    m_routedBack = nullptr; // picked by hand in the input itself: a failed preview keeps it
  }
  const bool applyNow = shiftApplies && containsEntry(m_state.items(key), accepted.first(), resolve);
  selectionChanged(key);
  advanceIfFull();
  moveKeyboardToValues();
  if (applyNow && !m_done) {
    qDebug().noquote() << QStringLiteral("%1 %2: Shift+click places at once").arg(m_def.name, input->label);
    commit();
    return;
  }
  // A click that ends the command (CommandDef::clickConfirms, mitcad#1713:
  // a double click at a route's last node, an end on an end port).
  if (!window && !m_done && input->onPick && m_def.clickConfirms && m_def.clickConfirms(m_state)) {
    qDebug().noquote() << QStringLiteral("%1 %2: the click confirms").arg(m_def.name, input->label);
    commit();
  }
}

std::optional<std::pair<QString, QString>> CommandSession::chainOf(const SelectionItem& clicked) const {
  if (m_def.ctrlClickChains.empty()) {
    return std::nullopt;
  }
  const QVector<Slot> shown = slotsOf(true);
  const auto shownSelection = [&shown](const QString& key) -> const InputDef* {
    for (const Slot& slot : shown) {
      if (slot.key == key && slot.list.isEmpty() && slot.def->type == InputDef::Type::Selection) {
        return slot.def;
      }
    }
    return nullptr;
  };
  for (const std::pair<QString, QString>& chain : m_def.ctrlClickChains) {
    const InputDef* first = shownSelection(chain.first);
    const InputDef* second = shownSelection(chain.second);
    if (first == nullptr || second == nullptr) {
      continue;
    }
    const Selection& held = m_state.items(chain.second);
    if (held.isEmpty() || !acceptsNow(second, clicked) || !isReferable(clicked)) {
      continue;
    }
    // The item it holds clicked again is no new measurement: what a
    // Ctrl + click on it did before (a point clicked on the face it holds
    // is another point).
    if (!second->clickPoints && containsEntry(held, clicked, resolver())) {
      continue;
    }
    return chain;
  }
  return std::nullopt;
}

void CommandSession::clearPicksOnEmptyClick() {
  QString first;
  QStringList cleared;
  QStringList labels;
  for (const Slot& slot : slotsOf(true)) {
    // A reference beside the picks stays (mitcad#8215: Measure's Direction).
    if (slot.def->type != InputDef::Type::Selection || !slot.list.isEmpty() || slot.def->standingReference) {
      continue;
    }
    if (first.isEmpty()) {
      first = slot.key;
    }
    if (!m_state.items(slot.key).isEmpty()) {
      cleared << slot.key;
      labels << slot.def->label;
    }
  }
  qDebug().noquote() << QStringLiteral("%1: a click on empty space clears %2")
                            .arg(m_def.name, labels.isEmpty() ? QStringLiteral("nothing (no picks)")
                                                              : labels.join(QStringLiteral(", ")));
  for (const QString& key : std::as_const(cleared)) {
    m_state.setItems(key, Selection());
  }
  if (!first.isEmpty() && first != m_active) {
    activate(first);
  }
  for (const QString& key : std::as_const(cleared)) {
    if (m_done) {
      return;
    }
    selectionChanged(key);
  }
}

bool CommandSession::invertPicks(const std::function<Selection(SelectFilter)>& shown) {
  if (m_done || m_suspended || (m_presenter && !m_presenter->inputEnabled(m_active))) {
    return false;
  }
  const InputDef* input = activeInput();
  if (input == nullptr || input->type != InputDef::Type::Selection) {
    return false;
  }
  if (m_host.modelBusy()) {
    // After the job, as a pick waits for it.
    inputAction([this, shown] { invertPicks(shown); });
    return true;
  }
  const QString key = m_active;
  Selection& selection = m_state.items(key);
  // The kinds it holds; with nothing picked yet, every kind it takes now.
  SelectFilter kinds;
  for (const SelectionItem& item : std::as_const(selection)) {
    kinds |= item.kind;
  }
  kinds = kinds == SelectFilter() ? activeKinds(input) : kinds & activeKinds(input);
  const ItemResolver resolve = resolver();
  // By sets: a large design shows tens of thousands of edges (mitcad#1631).
  // A profile is one entry under other keys too (containsEntry).
  const QSet<SelectionItem> held(selection.cbegin(), selection.cend());
  const auto holds = [&](const SelectionItem& item) {
    return held.contains(item) || (item.kind == SelectKind::Profile && containsEntry(selection, item, resolve));
  };
  Selection next;
  QSet<SelectionItem> taken;
  for (const SelectionItem& item : shown(kinds)) {
    if (input->max != 0 && next.size() >= input->max) {
      break;
    }
    if (!kinds.testFlag(item.kind) || !acceptsNow(input, item)) {
      continue;
    }
    // An item the preview changed is the item it comes from (mitcad#1458);
    // one the preview made has none and is left out.
    const std::optional<SelectionItem> named = referable(item);
    if (!named) {
      continue;
    }
    const SelectionItem entry = input->takenIn(*named, m_state, m_host);
    if (holds(entry) || taken.contains(entry) ||
        (entry.kind == SelectKind::Profile && containsEntry(next, entry, resolve))) {
      continue;
    }
    taken.insert(entry);
    next.append(entry);
  }
  qDebug().noquote() << QStringLiteral("Invert Selection in %1 %2: %3 to %4")
                            .arg(m_def.name, input->label, summarize(selection), summarize(next));
  ++m_generation;
  if (m_def.settingsKey) {
    m_changedBeforePick = changedSinceStart();
  }
  const Selection heldBefore = std::exchange(selection, next);
  takeWholeTexts(key, heldBefore);
  selectionChanged(key);
  moveKeyboardToValues();
  return true;
}

bool CommandSession::selectionsSatisfied() const {
  const QVector<Slot> shown = slotsOf(true);
  return !std::any_of(shown.begin(), shown.end(), [this](const Slot& s) {
    return s.def->type == InputDef::Type::Selection && m_state.items(s.key).size() < s.def->min;
  });
}

// A command that starts with a selection has no field to type in until the
// required picks are there: then the first value gets the keyboard, its
// text selected. Not while a field has it already, nor after the user chose
// a field himself (mitcad#338).
void CommandSession::moveKeyboardToValues() {
  if (m_done || !m_presenter || m_valueKeyboard || m_valueTouched || !selectionsSatisfied()) {
    return;
  }
  m_autoFocusing = true;
  m_presenter->focusFirstValue();
  m_autoFocusing = false;
}

void CommandSession::advanceIfFull() {
  const InputDef* input = activeInput();
  if (input == nullptr || input->maxWhen(isEditing()) == 0 || input->keepOnRepick ||
      m_state.items(m_active).size() < input->maxWhen(isEditing())) {
    return; // (one item in an edit where a new feature takes several, mitcad#2670)
  }
  const QVector<Slot> shown = slotsOf(true);
  // A reference beside the command's own picks (InputDef::standingReference,
  // mitcad#8215) has its pick: the picks go back to those.
  if (input->standingReference) {
    QString back;
    for (const Slot& slot : shown) {
      if (slot.def->type != InputDef::Type::Selection || slot.def->standingReference || slot.def->chosenByClick) {
        continue;
      }
      back = slot.key;
      const int slotMax = slot.def->maxWhen(isEditing());
      if (slotMax == 0 || m_state.items(slot.key).size() < slotMax) {
        break;
      }
    }
    if (!back.isEmpty()) {
      activate(back);
    }
    return;
  }
  bool after = false;
  for (const Slot& slot : shown) {
    if (slot.key == m_active) {
      after = true;
      continue;
    }
    const int slotMax = slot.def->maxWhen(isEditing());
    if (after && slot.def->type == InputDef::Type::Selection && !slot.def->standingReference &&
        (slotMax == 0 || m_state.items(slot.key).size() < slotMax || pickIsGone(slot))) {
      activate(slot.key);
      return;
    }
  }
}

void CommandSession::selectionChanged(const QString& key) {
  // Picks applied at once (mitcad#3836: Project): what was picked runs now,
  // what was picked again is taken back; a refused pick leaves the input.
  if (m_def.appliesEachPick) {
    applyPicks(key);
  }
  autoOperationOverruled(key);
  // The picks moved or went: which are gone is known again from the next
  // preview (mitcad#1780), and which a notice is about (mitcad#5895).
  clearMissingPicks(key);
  clearNoticedPicks(key);
  // Their words too, named again with the next gone pick (mitcad#1844); an
  // ordered input's are listed again below (listItems).
  if (const auto slot = slotOf(key); slot && !slot->def->ordered) {
    m_state.setItemWords(key, {});
  }
  // A new size from the picks (mitcad#1298): the last settings of the same
  // size, before the selection's own reaction (Thread's side keeps the
  // class on it).
  if (m_def.settingsKey) {
    const QSet<QString> changed = m_changedBeforePick ? *m_changedBeforePick : changedSinceStart();
    m_changedBeforePick.reset();
    considerKeptSettings(changed);
  }
  if (const auto slot = slotOf(key); slot && slot->def->onChange) {
    slot->def->onChange(m_state, m_host);
    // Values it set (made NaN) are evaluated again, as after a pick or a
    // choice: a Place row's new reference measures the part where it is
    // (mitcad#1285). An empty Auto field is NaN on purpose.
    const auto unevaluated = [this](const Slot& other) {
      return other.def->type == InputDef::Type::Value && std::isnan(m_state.value(other.key)) &&
             !(other.def->autoText && m_state.text(other.key).trimmed().isEmpty());
    };
    const QVector<Slot> all = slotsOf(false);
    if (std::any_of(all.begin(), all.end(), unevaluated)) {
      if (m_presenter) {
        m_presenter->refresh(m_state);
      }
      for (const Slot& other : all) {
        if (unevaluated(other)) {
          evaluate(other.key);
        }
      }
    }
  }
  logSelection(key);
  listItems();
  if (m_presenter) {
    m_presenter->showTabOf(key);
  }
  // The window follows an input that shows its sketch (mitcad#5378:
  // Extrude's Sketch), before the highlights of the regions it shows; the
  // regions picked first follow the Sketch too.
  m_host.picksChanged(*this);
  applyProfilesFirstOf();
  updateHighlights();
  updateActivationOffer(); // mitcad#1634
  inputsChanged(previewsOnPause(key));
}

void CommandSession::applyProfilesFirstOf() {
  const InputDef* input = m_done ? nullptr : activeInput();
  m_host.viewer().setProfilesOfFirst(input != nullptr && input->profilesFirstOf ? input->profilesFirstOf(m_state)
                                                                                : QString());
}

QVector<QPair<QString, Selection>> CommandSession::heldPicks() const {
  QVector<QPair<QString, Selection>> held;
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type == InputDef::Type::Selection) {
      held.append(qMakePair(slot.key, m_state.items(slot.key)));
    }
  }
  return held;
}

void CommandSession::showPicksSet(const QVector<QPair<QString, Selection>>& before) {
  bool set = false;
  for (const auto& [key, items] : before) {
    if (std::as_const(m_state).items(key) != items) {
      clearMissingPicks(key);
      clearNoticedPicks(key);
      set = true;
    }
  }
  if (!set) {
    return;
  }
  listItems();
  m_host.picksChanged(*this);
  applyProfilesFirstOf();
  updateHighlights();
}

void CommandSession::applyPicks(const QString& key) {
  // A double click's picks (mitcad#5278), for this round only.
  const std::optional<PickBatch> batch = std::exchange(m_pickBatch, std::nullopt);
  const InputDef* input = m_def.primarySelection();
  if (m_applyingPicks || m_done || input == nullptr || input->id != key) {
    return;
  }
  m_applyingPicks = true;
  const ItemResolver resolve = resolver();
  bool changed = false;
  // Taken back: the applied picks no longer in the input (picked a second
  // time), the latest first; what the picks still applied reused stays.
  for (int i = static_cast<int>(m_appliedPicks.size()) - 1; i >= 0; --i) {
    const AppliedPick applied = m_appliedPicks.at(i);
    if (containsEntry(m_state.items(key), applied.item, resolve)) {
      continue;
    }
    QVector<QJsonArray> kept;
    for (int j = 0; j < static_cast<int>(m_appliedPicks.size()); ++j) {
      if (j != i) {
        kept.append(m_appliedPicks.at(j).answers);
      }
    }
    const QJsonArray commands =
        m_def.takeBackPick ? m_def.takeBackPick(applied.answers, kept, m_host) : QJsonArray();
    if (!commands.isEmpty() && !m_host.runCommands(commands, tr("Take Back %1").arg(m_def.name))) {
      // The model refused (its words shown): the pick stays applied.
      m_state.items(key).append(applied.item);
      qDebug().noquote() << QStringLiteral("%1 %2: %3 not taken back: %4")
                                .arg(m_def.name, input->label, applied.item.logDescription(),
                                     logname::text(m_host.lastError()));
      continue;
    }
    m_appliedPicks.removeAt(i);
    if (!commands.isEmpty()) {
      ++m_applied;
      changed = true;
    }
    qDebug().noquote() << QStringLiteral("%1 %2: %3 taken back").arg(m_def.name, input->label,
                                                                        applied.item.logDescription());
  }
  // Applied: the new picks, each its own undo step; a double click's
  // (mitcad#5278) one step together, joined to its first click's step
  // when that click's pick was the last thing done.
  Selection appliedItems;
  for (const AppliedPick& applied : m_appliedPicks) {
    appliedItems.append(applied.item);
  }
  int batchDepth = batch ? undoDepth() : -1;
  if (batch && !m_appliedPicks.isEmpty() && m_appliedPicks.last().item == batch->clicked &&
      m_appliedPicks.last().depth >= 0 && m_appliedPicks.last().after == batchDepth) {
    batchDepth = m_appliedPicks.last().depth;
  }
  Selection batchApplied;
  QStringList notes; // the model's words about what was added
  const Selection now = m_state.items(key);
  Selection kept;
  for (const SelectionItem& item : now) {
    if (containsEntry(appliedItems, item, resolve)) {
      kept.append(item);
      continue;
    }
    const bool inBatch = batch && containsEntry(batch->items, item, resolve);
    CommandState one = m_state;
    one.setItems(key, Selection{item});
    const Built built = m_def.build(one, m_host);
    const QJsonArray commands = built.def.contains(QStringLiteral("commands"))
                                    ? built.def.value(QStringLiteral("commands")).toArray()
                                    : QJsonArray{built.def};
    const int depth = undoDepth();
    QJsonArray answers;
    bool ran = !commands.isEmpty();
    for (const QJsonValue& command : commands) {
      QJsonObject answer;
      if (!m_host.runCommand(command.toObject(), &answer)) {
        ran = false;
        break;
      }
      answers.append(answer);
    }
    const bool added = ran && std::any_of(answers.begin(), answers.end(), [](const QJsonValue& answer) {
                         return !answer.toObject().value(QStringLiteral("entities")).toArray().isEmpty();
                       });
    if (!added) {
      // Refused (the model's words shown) or nothing new: whatever ran is
      // taken back, and the pick is not taken; the others stay.
      const QString refusal = ran ? QString() : m_host.lastError();
      undoSteps(depth).rollBack();
      if (ran) {
        m_host.showHint(tr("%1: %2 is in the sketch already; nothing was added.")
                            .arg(m_def.name, m_host.itemText(item)));
      }
      qDebug().noquote() << QStringLiteral("%1 %2: %3 not taken: %4")
                                .arg(m_def.name, input->label, item.logDescription(),
                                     ran ? QStringLiteral("nothing added") : logname::text(refusal));
      continue;
    }
    if (undoDepth() > depth + 1) {
      m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                         {QStringLiteral("depth"), depth},
                         {QStringLiteral("label"), m_def.name}});
    }
    // The sketch its commands added to (mitcad#5437: its row's hover).
    QString sketch;
    for (const QJsonValue& command : commands) {
      sketch = command.toObject().value(QStringLiteral("sketch")).toString();
      if (!sketch.isEmpty()) {
        break;
      }
    }
    m_appliedPicks.append(AppliedPick{item, answers, depth, depth + 1, // one step, merged above
                                      sketch.isEmpty() ? m_host.editedSketch() : sketch});
    kept.append(item);
    ++m_applied;
    changed = true;
    // A pick projected without its link (mitcad#6140), each note once.
    for (const QJsonValue& answer : answers) {
      for (const QString& note : answerNotes(answer.toObject())) {
        if (!notes.contains(note)) {
          notes.append(note);
        }
      }
    }
    if (inBatch) {
      batchApplied.append(item); // logged together below
      continue;
    }
    if (m_def.describe) {
      qDebug().noquote() << m_def.describe(one, m_host);
    }
    qDebug().noquote() << QStringLiteral("%1 %2: %3 applied").arg(m_def.name, input->label, item.logDescription());
  }
  if (batch && !batchApplied.isEmpty()) {
    // One undo step: the double click's curves with its first click's.
    if (undoDepth() > batchDepth + 1) {
      m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                         {QStringLiteral("depth"), batchDepth},
                         {QStringLiteral("label"), m_def.name}});
    }
    if (m_def.describe) {
      CommandState all = m_state;
      all.setItems(key, batchApplied);
      qDebug().noquote() << m_def.describe(all, m_host);
    }
    qDebug().noquote() << QStringLiteral("%1 %2: %3 applied").arg(m_def.name, input->label, batch->words);
  }
  m_state.setItems(key, kept);
  if (changed) {
    m_host.refreshScene();
  }
  if (!notes.isEmpty()) {
    // Information, as a 3D sketch's notes and the panels' (mitcad#6314): they
    // say how the picks were added and ask for nothing, so the message band
    // shows them also while hints are kept out of it.
    m_host.showStatus(modelMessages(notes).join(QStringLiteral("; ")), NoticeLevel::Information);
    // For UI tests: "Project note: projected where it is shown, …".
    qDebug().noquote() << QStringLiteral("%1 note: %2").arg(m_def.name, notes.join(QStringLiteral("; ")));
  }
  m_applyingPicks = false;
}

void CommandSession::listItems() {
  const QVector<Slot> all = slotsOf(false);
  // Every selection input: the panel lists each pick in words (mitcad#1741;
  // every input since mitcad#2064, its list of picks and its chip's
  // tooltip), and some list their picks by name (itemsText).
  const auto lists = [](const Slot& slot) { return slot.def->type == InputDef::Type::Selection; };
  if (std::none_of(all.begin(), all.end(), lists)) {
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this] {
      if (!m_done) {
        listItems();
        if (m_presenter) {
          m_presenter->refresh(m_state);
        }
      }
    });
    return;
  }
  for (const Slot& slot : all) {
    if (!lists(slot)) {
      continue;
    }
    // Each owner asked once: a Fillet's edges of one body, a window's
    // faces.
    const QStringList words = wordsOfPicks(*slot.def, std::as_const(m_state).items(slot.key));
    if (words != std::as_const(m_state).itemWords(slot.key)) {
      m_state.setItemWords(slot.key, words);
    }
    if (!slot.def->itemsText) {
      continue;
    }
    const QString text = slot.def->itemsText(std::as_const(m_state).items(slot.key), scopeOf(slot), m_host);
    if (slot.def->itemsWords) {
      m_state.setItemsWords(slot.key,
                            slot.def->itemsWords(std::as_const(m_state).items(slot.key), scopeOf(slot), m_host));
    }
    if (text != m_state.itemsText(slot.key)) {
      m_state.setItemsText(slot.key, text);
      if (!text.isEmpty()) {
        qDebug().noquote() << QStringLiteral("%1 %2 listed: %3").arg(m_def.name, slot.def->label, text);
      }
    }
  }
}

void CommandSession::logSelection(const QString& key) const {
  const auto slot = slotOf(key);
  if (!slot) {
    return;
  }
  const Selection& items = m_state.items(key);
  QStringList names;
  for (const SelectionItem& item : items) {
    names << item.logDescription();
  }
  qDebug().noquote() << QStringLiteral("%1 %2: %3%4")
                            .arg(m_def.name, slot->def->label, summarize(items),
                                 names.isEmpty() ? QString()
                                                 : QStringLiteral(" [%1]").arg(names.join(
                                                       QStringLiteral("; "))));
}

void CommandSession::updateHighlights() {
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this] { if (!m_done) { updateHighlights(); } });
    return;
  }
  if (m_presenter && m_presenter->inputColorRevision() != m_drawnInputColorRevision) {
    m_drawnInputColorRevision = m_presenter->inputColorRevision();
    if (!m_active.isEmpty()) {
      m_host.viewer().setInputHoverColor(activeHoverColor());
    }
  }
  std::vector<HighlightDisplay> highlights;
  // An item in two inputs is drawn once, in the first one's colour
  // (mitcad#656: Align following Reference 1 keeps its edge green).
  QSet<QString> drawn;
  // Each sketch read once for its selected curves and points (mitcad#679).
  std::shared_ptr<void> batch = m_host.itemShapeBatch();
  // The command's own marks (mitcad#857: 3D Print's print bed faces to
  // choose from). While there are any, only the active input's picks are
  // drawn besides them, so that they stand out (mitcad#857 review: the
  // green over the bodies' blue came out teal).
  const std::vector<std::pair<SelectionItem, QColor>> marks =
      m_def.marks ? m_def.marks(m_state) : std::vector<std::pair<SelectionItem, QColor>>();
  // Marks drawn beside the picks (CommandDef::marksAlone, mitcad#1109).
  const bool alone = !marks.empty() && (!m_def.marksAlone || m_def.marksAlone(m_state));
  QStringList unmarked;
  QStringList addedPicks; // "<input> <pick>": drawn by InputDef::addedPicks (mitcad#5639)
  // "<input> <pick>": the inputs' own picks drawn, and those the view finds
  // no shape of (mitcad#5874: a pick an edit loads by a name the body lacks).
  QStringList inputPicks;
  QStringList shapelessPicks;
  int movedPicks = 0; // drawn where the preview places their component (pickMoved)
  int hiddenPicks = 0; // left out with the component the preview hides
  // A pick drawn in `color` as `input`'s, once: false when it is left out
  // (on a hidden body, with the component the preview hides, or drawn
  // already in an earlier input's colour). `hovered`: the hovered field's
  // pick, drawn before the inputs' (not counted in hiddenPicks, which the
  // inputs' own count).
  const auto addPick = [&](const SelectionItem& item, const QColor& color, const InputDef& input, bool hovered) {
    if (!onShownBody(item)) {
      return false; // selected still, on a body hidden meanwhile (mitcad#295)
    }
    if (inPreviewHide(item)) {
      if (!hovered) {
        ++hiddenPicks;
      }
      return false; // the preview draws its component elsewhere (mitcad#4533)
    }
    const QString identity = QStringLiteral("%1|%2|%3|%4")
                                 .arg(static_cast<int>(item.kind))
                                 .arg(item.owner, item.name, item.occurrence);
    if (drawn.contains(identity)) {
      return false;
    }
    drawn.insert(identity);
    HighlightDisplay shown{item, shapeOfPick(input, item), color};
    if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge) {
      shown.body = m_host.bodyShape(item.owner);
    }
    // A whole body or component: a faint tint outlined in the input's
    // colour, with no copy through the bodies over the preview
    // (mitcad#2069: a Join's target read as red). Failed: as before.
    shown.faintWhole = !m_failed && (item.kind == SelectKind::Body || item.kind == SelectKind::Component);
    shown.noThroughCopy = input.noThroughCopy; // mitcad#4533
    if (input.drawsPick) {
      shown.pickable = false; // mitcad#6169
    }
    // A definition's fixed plane or axis lies over the part it is of, and
    // nothing under it in the view is it: a click there is meant for what
    // is behind it, and would only take it out of the input (mitcad#6685).
    // Not where a pick clicked again stays and is read (Place On).
    if ((isFixedPlane(item) || isFixedAxis(item)) && !input.keepOnRepick) {
      shown.pickable = false;
    }
    // A milling outline pick's edges and curves drawn bolder (AF3b P4).
    shown.outline = input.edgesFirst;
    // On a component the preview moves, where the preview puts it, not
    // also where the design has it (mitcad#1813); where the design has
    // it while no preview is drawn.
    if (m_def.pickMoved && m_drawnPreview && !shown.shape.IsNull()) {
      if (const auto by = m_def.pickMoved(item, m_state, m_host)) {
        shown.shape = shown.shape.Moved(TopLoc_Location(*by));
        ++movedPicks;
      }
    }
    highlights.push_back(std::move(shown));
    return true;
  };
  // The selection field whose button the pointer is over (mitcad#4636,
  // GitHub mitcad/Mitcad#1520) first: its picks (InputDef::hoverPicks) in
  // its own colour, over the colour of an earlier input that shares them,
  // also while marks or a click-only row would leave them undrawn.
  QString hoveredField;
  if (!m_hoveredField.isEmpty()) {
    for (const Slot& slot : slotsOf(true)) {
      if (slot.key != m_hoveredField) {
        continue;
      }
      if (slot.def->type == InputDef::Type::Selection && !slot.def->clickPoints) {
        const QColor color = m_presenter ? m_presenter->colorOf(slot.key) : QColor(Qt::blue);
        const Selection items =
            slot.def->hoverPicks ? slot.def->hoverPicks(scopeOf(slot)) : Selection(m_state.items(slot.key));
        QStringList names;
        for (const SelectionItem& item : items) {
          if (addPick(item, color, *slot.def, true)) {
            names << item.logDescription();
          }
        }
        hoveredField = QStringLiteral("%1 highlighted in %2: %3")
                           .arg(slot.key, color.name(),
                                names.isEmpty() ? QStringLiteral("nothing") : names.join(QStringLiteral("; ")));
      }
      break;
    }
  }
  if (hoveredField != m_loggedHoveredField) {
    qDebug().noquote() << (hoveredField.isEmpty() ? QStringLiteral("%1 field highlighted: none").arg(m_def.name)
                                                  : QStringLiteral("%1 field %2").arg(m_def.name, hoveredField));
    m_loggedHoveredField = hoveredField;
  }
  for (const Slot& slot : slotsOf(true)) {
    if (slot.def->type != InputDef::Type::Selection) {
      continue;
    }
    if (alone && slot.key != m_active) {
      if (!m_state.items(slot.key).isEmpty()) {
        unmarked << slot.def->label;
      }
      continue;
    }
    // An input that takes picks only when its row is clicked shows its
    // pick only then (mitcad#3642: Extrude's Sketch, whose whole sketch
    // drawn over its areas and curves would take the clicks meant for
    // Profiles).
    if (slot.def->chosenByClick && slot.key != m_active) {
      continue;
    }
    // Points where clicks hit faces (mitcad#4114): the command marks the
    // points, not the whole faces.
    if (slot.def->clickPoints) {
      continue;
    }
    const QColor color =
        m_failed ? kFailedColor : (m_presenter ? m_presenter->colorOf(slot.key) : QColor(Qt::blue));
    for (const SelectionItem& item : m_state.items(slot.key)) {
      // What the command draws itself (InputDef::drawsPick, mitcad#6169).
      if (slot.def->drawsPick && !slot.def->drawsPick(item, scopeOf(slot))) {
        continue;
      }
      const bool lighter = !m_failed && slot.def->lighterPick && slot.def->lighterPick(item, scopeOf(slot));
      if (addPick(item, lighter ? color.lighter(150) : color, *slot.def, false)) {
        (highlights.back().shape.IsNull() ? shapelessPicks : inputPicks)
            << QStringLiteral("%1 %2").arg(slot.key, item.logDescription());
      }
    }
    // What the input follows beside its picks, in its colour
    // (InputDef::addedPicks, mitcad#5639: the curves Chain Selection joins
    // to a picked one).
    if (slot.def->addedPicks) {
      for (const SelectionItem& item : slot.def->addedPicks(m_state.items(slot.key), scopeOf(slot), m_host)) {
        if (addPick(item, color, *slot.def, false)) {
          addedPicks << QStringLiteral("%1 %2").arg(slot.key, item.logDescription());
        }
      }
    }
  }
  // The added picks drawn, for UI tests (mitcad#5639).
  const QString addedText = addedPicks.isEmpty() ? QStringLiteral("none") : addedPicks.join(QStringLiteral("; "));
  if (addedText != m_loggedAddedPicks && !(m_loggedAddedPicks.isEmpty() && addedPicks.isEmpty())) {
    qDebug().noquote() << QStringLiteral("%1 picks added by the inputs highlighted: %2").arg(m_def.name, addedText);
  }
  m_loggedAddedPicks = addedText;
  // The inputs' picks drawn, for UI tests (mitcad#5874: the Fixed Face an
  // Unfold's edit loads shown on the roll's body).
  QString inputText = inputPicks.isEmpty() ? QStringLiteral("none") : inputPicks.join(QStringLiteral("; "));
  if (!shapelessPicks.isEmpty()) {
    inputText += QStringLiteral("; not found on the body: %1").arg(shapelessPicks.join(QStringLiteral("; ")));
  }
  if (inputText != m_loggedInputPicks &&
      !(m_loggedInputPicks.isEmpty() && inputPicks.isEmpty() && shapelessPicks.isEmpty())) {
    qDebug().noquote() << QStringLiteral("%1 input picks highlighted: %2").arg(m_def.name, inputText);
  }
  m_loggedInputPicks = inputText;
  // What a note row the pointer is over is about (mitcad#1643).
  for (const SelectionItem& item : m_noteHighlights) {
    HighlightDisplay shown{item, m_host.itemShape(item), kTargetColor};
    if (item.kind == SelectKind::Face) {
      shown.body = m_host.bodyShape(item.owner);
    }
    highlights.push_back(std::move(shown));
  }
  // The pick of a list of picks under the pointer (mitcad#2064), over its
  // input's colour: in the hover's look, as the press-and-hold pick list
  // shows the row under the pointer, while it is still picked.
  QString hoveredPick;
  if (!m_hoveredPickKey.isEmpty() && m_state.items(m_hoveredPickKey).contains(m_hoveredPick) &&
      onShownBody(m_hoveredPick)) {
    const auto hoveredSlot = slotOf(m_hoveredPickKey);
    const bool whole = hoveredSlot && hoveredSlot->def->wholeThings;
    HighlightDisplay shown{m_hoveredPick,
                           hoveredSlot ? shapeOfPick(*hoveredSlot->def, m_hoveredPick) : m_host.itemShape(m_hoveredPick),
                           viewColor(ColorRole::Hover, false)};
    shown.pickable = false;
    shown.hoverLook = m_hoveredPick.kind == SelectKind::Face || m_hoveredPick.kind == SelectKind::Body ||
                      m_hoveredPick.kind == SelectKind::Profile || whole;
    // Seen where a body hides it too, as a notice's places (mitcad#7845).
    shown.throughSolid = whole;
    if (m_hoveredPick.kind == SelectKind::Face || m_hoveredPick.kind == SelectKind::Edge) {
      shown.body = m_host.bodyShape(m_hoveredPick.owner);
    }
    if (!shown.shape.IsNull()) {
      hoveredPick = m_hoveredPick.logDescription();
      highlights.push_back(std::move(shown));
    }
  }
  if (hoveredPick != m_loggedHoveredPick) {
    qDebug().noquote() << QStringLiteral("%1 pick highlighted: %2")
                              .arg(m_def.name, hoveredPick.isEmpty() ? QStringLiteral("none") : hoveredPick);
    m_loggedHoveredPick = hoveredPick;
  }
  // What that pick added to the open sketch (mitcad#5437, GitHub
  // mitcad/Mitcad#1735), in the same look: the projection may lie over its
  // source and hide its highlight. Also while the source itself is hidden.
  QStringList appliedNames;
  for (const SelectionItem& item : appliedPickHighlights()) {
    HighlightDisplay shown{item, m_host.itemShape(item), viewColor(ColorRole::Hover, false)};
    shown.pickable = false;
    if (!shown.shape.IsNull()) {
      appliedNames << item.logDescription();
      highlights.push_back(std::move(shown));
    }
  }
  const QString appliedPick = appliedNames.join(QStringLiteral("; "));
  if (appliedPick != m_loggedAppliedPick) {
    qDebug().noquote() << QStringLiteral("%1 pick in the sketch highlighted: %2")
                              .arg(m_def.name, appliedPick.isEmpty() ? QStringLiteral("none") : appliedPick);
    m_loggedAppliedPick = appliedPick;
  }
  for (const SelectionItem& item : m_previewHighlights) {
    if (item.kind == SelectKind::Component) {
      // A retained exclusion outside the current tool has no intersected
      // body list. Identify this exact owner, without its child components.
      for (const BodyDisplay& body : m_host.modelBodies()) {
        if (QString::fromStdString(body.occurrence) != item.occurrence) { continue; }
        const SelectionItem owned{SelectKind::Body, QString::fromStdString(body.uid), QString(), QString(), item.occurrence};
        highlights.push_back({owned, m_host.itemShape(owned), kTargetColor});
      }
      continue;
    }
    highlights.push_back({item, m_host.itemShape(item), kTargetColor});
  }
  // The chosen result row's marks (mitcad#5423: the two bodies of
  // Interference's pair), as the selection is drawn; never picked, the
  // inputs keep their picks.
  // (mitcad#7242: of every chosen row, each item once.)
  Selection resultMarks;
  for (const QString& row : m_chosenResults) {
    for (const SelectionItem& item : m_resultMarks.value(row)) {
      if (!resultMarks.contains(item)) {
        resultMarks.append(item);
      }
    }
  }
  for (const SelectionItem& item : resultMarks) {
    if (!onShownBody(item)) {
      continue;
    }
    HighlightDisplay shown{item, m_host.itemShape(item), selectionColor()};
    shown.fillColor = selectedFaceColor();
    shown.pickable = false;
    highlights.push_back(std::move(shown));
  }
  // The marks, each in its colour; a click picks the item.
  QStringList marked;
  for (const auto& [item, color] : marks) {
    HighlightDisplay shown{item, m_host.itemShape(item), color};
    if (item.kind == SelectKind::Face || item.kind == SelectKind::Edge) {
      shown.body = m_host.bodyShape(item.owner);
    }
    highlights.push_back(std::move(shown));
    marked << QStringLiteral("%1 %2/%3%4")
                  .arg(SelectionItem::kindName(item.kind), item.owner, item.name,
                       item.occurrence.isEmpty() ? QString() : QStringLiteral(" in ") + item.occurrence);
  }
  const QString markText = marked.isEmpty() ? QStringLiteral("none") : marked.join(QStringLiteral(", "));
  if (markText != m_loggedMarks && !(m_loggedMarks.isEmpty() && marked.isEmpty())) {
    qDebug().noquote() << QStringLiteral("%1 marks: %2").arg(m_def.name, markText);
  }
  m_loggedMarks = markText;
  // The inputs whose picks the marks leave undrawn, for UI tests.
  const QString unmarkedText = unmarked.isEmpty() ? QStringLiteral("none") : unmarked.join(QStringLiteral(", "));
  if (unmarkedText != m_loggedUnmarked && !(m_loggedUnmarked.isEmpty() && unmarked.isEmpty())) {
    qDebug().noquote() << QStringLiteral("%1 picks not drawn beside the marks: %2").arg(m_def.name, unmarkedText);
  }
  m_loggedUnmarked = unmarkedText;
  // How many picks are drawn where the preview places their component, for
  // UI tests (mitcad#1813: none of them also where the design has it).
  if (m_def.pickMoved) {
    const QString movedText = QString::number(movedPicks);
    if (movedText != m_loggedMovedPicks && !(m_loggedMovedPicks.isEmpty() && movedPicks == 0)) {
      qDebug().noquote() << QStringLiteral("%1 picks drawn where the preview places them: %2").arg(m_def.name, movedText);
    }
    m_loggedMovedPicks = movedText;
  }
  // How many picks are left out with the occurrences the preview hides,
  // for UI tests (mitcad#4533: nothing drawn at the component's old place).
  const QString hiddenText = QString::number(hiddenPicks);
  if (hiddenText != m_loggedHiddenPicks && !(m_loggedHiddenPicks.isEmpty() && hiddenPicks == 0)) {
    qDebug().noquote() << QStringLiteral("%1 picks left out with the component the preview hides: %2")
                              .arg(m_def.name, hiddenText);
  }
  m_loggedHiddenPicks = hiddenText;
  // The places of a notice under the pointer (mitcad#1327).
  for (HighlightDisplay& place : m_host.noticeHighlights()) {
    highlights.push_back(std::move(place));
  }
  batch.reset();
  m_host.viewer().setHighlights(highlights);
  updateGhosts();
}

void CommandSession::updateGhosts() {
  if (m_done) {
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this] { updateGhosts(); });
    return;
  }
  QStringList ghosts;
  for (const Slot& slot : slotsOf(true)) {
    // The active input's own picks may lie on them.
    if (slot.def->type != InputDef::Type::Selection || !slot.def->ghosts || slot.key == m_active) {
      continue;
    }
    const CommandState scope = scopeOf(slot);
    for (const SelectionItem& item : m_state.items(slot.key)) {
      for (const QString& occurrence : slot.def->ghosts(item, scope, m_host)) {
        if (!occurrence.isEmpty() && !ghosts.contains(occurrence)) {
          ghosts << occurrence;
        }
      }
    }
  }
  m_host.viewer().setGhosts(ghosts);
}

// ---------------------------------------------------------------------------
// Values and previews

void CommandSession::evaluate(const QString& key) {
  const auto slot = slotOf(key);
  if (!slot) {
    return;
  }
  const InputDef& input = *slot->def;
  QString text = m_state.text(key).trimmed();
  // `name = value` names the slot's parameter (mitcad#231): the name is
  // checked and the value evaluated here. A name with a space or another
  // character no name has is not taken apart: the model's `evaluate` says
  // why in the same words (mitcad#6560).
  QString rename;
  {
    static const QRegularExpression named(QStringLiteral(R"(^(\w+)\s*=(?!=)\s*(.*)$)"),
                                          QRegularExpression::UseUnicodePropertiesOption);
    const QRegularExpressionMatch match = named.match(text);
    if (match.hasMatch()) {
      rename = match.captured(1);
      text = match.captured(2).trimmed();
    }
  }
  m_state.setValue(key, std::numeric_limits<double>::quiet_NaN());
  m_unanswered.remove(key);
  QString problem;
  QString hint;
  QString shown;
  if (text.isEmpty() && input.autoText) {
    // Left empty: the model works it out (InputDef::autoText, mitcad#656).
    m_state.setExpression(key, QString());
    shown = QStringLiteral("auto");
  } else if (input.keptText && input.keptText(text, scopeOf(*slot))) {
    // As it was loaded, no value (InputDef::keptText, mitcad#8084).
    m_state.setExpression(key, QString());
    shown = text;
  } else if (text.isEmpty()) {
    problem = tr("Enter a value.");
  } else if (const QString badName = rename.isEmpty() ? QString() : parameterNameProblem(rename);
             !badName.isEmpty()) {
    problem = badName;
  } else {
    try {
      const QJsonObject answer = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                                     {QStringLiteral("expression"), text},
                                                     {QStringLiteral("printed_fits"), !input.printedFitFeature.isEmpty()},
                                                     {QStringLiteral("kind"), valueKindKey(input.valueKind)}});
      m_state.setValue(key, answer.value(QStringLiteral("value")).toDouble());
      shown = answer.value(QStringLiteral("text")).toString();
      // The model's text has decimal points where commas were typed.
      const QString expression = answer.value(QStringLiteral("expression")).toString(text);
      const bool isNumber = parsePlainNumber(text).has_value();
      const int space = static_cast<int>(shown.lastIndexOf(QLatin1Char(' ')));
      // A ratio's number comes back in percent already: "0.12" -> "12 %".
      const bool ratio = input.valueKind == ValueKind::Ratio;
      const QString normalized = isNumber && space > 0 && !ratio ? expression + shown.mid(space) // "20" -> "20 mm"
                                                                 : expression;
      m_state.setExpression(key, rename.isEmpty() ? normalized : QStringLiteral("%1 = %2").arg(rename, normalized));
      // Only worth showing when the expression is more than the value: a
      // signed number ("-8 mm", as a drag writes it) is not (mitcad#994).
      // A bare ratio says how many percent it is (mitcad#6184: 12 is 1200 %).
      if ((ratio && isNumber) ||
          valueHintWorthShowing(text, !answer.value(QStringLiteral("references")).toArray().isEmpty())) {
        hint = QStringLiteral("= %1").arg(shown);
      }
    } catch (const ModelBusy&) {
      // Nothing is wrong with the text: the model could not be asked. Asked
      // again before the next preview (evaluateUnanswered, mitcad#8158).
      m_unanswered.insert(key);
    } catch (const std::exception& e) {
      problem = errorText(e);
    }
  }
  describeParameter(key, rename, text, problem.isEmpty() ? shown : QString());
  if (problem.isEmpty()) {
    // The field's own parameter's limits (mitcad#665).
    if (const QString limit = limitHint(key, text); !limit.isEmpty()) {
      hint = limit;
    }
  }
  if (m_presenter) {
    m_presenter->setInputError(key, problem);
    m_presenter->setValueHint(key, hint);
  }
  if (m_valueBox && key == m_valueBoxKey) {
    markValueBox(!problem.isEmpty()); // the box in the view too (mitcad#1181)
  }
  // The line under the field, when it comes, changes or goes (mitcad#994):
  // the rows below move with it.
  if (m_valueHints.value(key) != hint) {
    m_valueHints.insert(key, hint);
    qDebug().noquote() << (hint.isEmpty() ? QStringLiteral("Panel %1 %2 hint cleared").arg(m_def.name, key)
                                          : QStringLiteral("Panel %1 %2 hint: %3").arg(m_def.name, key, logname::text(hint)));
  }
  qDebug().noquote() << QStringLiteral("%1 %2: %3 %4")
                            .arg(m_def.name, input.labelIn(scopeOf(*slot)), text,
                                 m_unanswered.contains(key) ? QStringLiteral("waits for the model")
                                 : problem.isEmpty()        ? QStringLiteral("= %1").arg(shown)
                                                            : QStringLiteral("is invalid: %1").arg(logname::text(problem)));
}

// The values the model could not be asked for (evaluate: ModelBusy), asked
// now; false while it still cannot be.
bool CommandSession::evaluateUnanswered() {
  if (m_unanswered.isEmpty()) {
    return true;
  }
  const QSet<QString> keys = std::exchange(m_unanswered, {});
  for (const QString& key : keys) {
    evaluate(key); // of an input that is gone meanwhile: nothing
  }
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
  return m_unanswered.isEmpty();
}

bool CommandSession::showsEditedRow(const QString& key) const {
  return std::any_of(m_def.editedRows.begin(), m_def.editedRows.end(),
                     [&key](const auto& rows) { return rows->takes(key); });
}

bool CommandSession::rowsEdited(int revision, bool all) {
  if (m_state.rowsRevision() == revision) {
    return false;
  }
  for (const auto& rows : m_def.editedRows) {
    rows->evaluate(m_state, m_host, all);
    qDebug().noquote() << QStringLiteral("%1: %2 row %3 of %4")
                              .arg(m_def.name, rows->list())
                              .arg(rows->current(m_state) + 1)
                              .arg(rows->count(m_state));
  }
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
  // Every value input, also the hidden ones: an error or a hint of the row
  // shown before goes. The other inputs may have changed with an action.
  bool picks = false;
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type == InputDef::Type::Value && (all || showsEditedRow(slot.key))) {
      evaluate(slot.key);
    }
    picks = picks || slot.def->type == InputDef::Type::Selection;
  }
  if (picks) {
    listItems();
    updateHighlights();
  }
  if (m_presenter) {
    m_presenter->refresh(m_state); // the table's cells read the values
  }
  return true;
}

void CommandSession::inputsChanged(bool pausing) {
  m_routedRefusal.clear();
  m_previewHighlights.clear();
  if (m_presenter) { m_presenter->setPreviewReport({}); }
  if (!m_active.isEmpty()) {
    // An input that a choice hid takes no more picks.
    const auto slot = slotOf(m_active);
    if (!slot || !isShown(*slot)) {
      activateFirstNeeded();
    }
  }
  // A selection a choice showed, still empty, takes the next picks
  // (Extrude's To Object); one that needs none when it says so, also with
  // picks (InputDef::activeWhenShown).
  QSet<QString> shownSelections;
  QString newlyShown;
  for (const Slot& slot : slotsOf(true)) {
    if (slot.def->type != InputDef::Type::Selection) {
      continue;
    }
    shownSelections.insert(slot.key);
    if (newlyShown.isEmpty() && !m_shownSelections.contains(slot.key) &&
        ((slot.def->min > 0 && m_state.items(slot.key).isEmpty()) || slot.def->activeWhenShown)) {
      newlyShown = slot.key;
    }
  }
  m_shownSelections = shownSelections;
  if (!newlyShown.isEmpty() && newlyShown != m_active) {
    activate(newlyShown);
  }
  // Another option of the choice of what a click takes (mitcad#7845).
  if (const QString taken = inputTakenNow(); !taken.isEmpty() && taken != m_active) {
    activate(taken);
  }
  if (m_presenter) {
    m_presenter->refresh(m_state);
    if (m_presenter->inputColorRevision() != m_drawnInputColorRevision) {
      updateHighlights();
    }
    refreshHeadingSummaries();
  }
  // Off until what the inputs ask for now is there (mitcad#6519); the
  // preview scheduled below says when.
  if (m_presenter && m_def.okWaitsForInspection) {
    m_presenter->setOkEnabled(false);
  }
  updateManipulators();
  // A light preview that still waits is of the inputs before; the next
  // move asks for its own.
  m_lightRestTimer.stop();
  if (pausing) {
    schedulePreviewOnPause();
  } else {
    schedulePreview();
  }
  updateDragProxy(); // still of the inputs as they are (mitcad#636)
  updateHoverChain(); // Tangent Chain turned on or off (mitcad#290)
  updateCursorBox();  // its input shown or hidden, its text (mitcad#375)
  followActiveKinds(); // what the active input takes now (mitcad#394)
  logMarks();          // a field that no longer follows (mitcad#980)
  if (m_def.inputsFollowed && !m_done) {
    m_def.inputsFollowed(m_state, m_host); // mitcad#7326
  }
}

void CommandSession::logMarks() {
  for (const InputDef& input : m_def.inputs) {
    if (!input.markFor) {
      continue;
    }
    const QString tooltip = input.markFor(m_state).tooltip;
    if (m_marks.value(input.id) == tooltip) {
      continue;
    }
    m_marks.insert(input.id, tooltip);
    qDebug().noquote() << (tooltip.isEmpty() ? QStringLiteral("Panel %1 %2 mark cleared").arg(m_def.name, input.id)
                                             : QStringLiteral("Panel %1 %2 mark: %3").arg(m_def.name, input.id, tooltip));
  }
}

void CommandSession::updateManipulators() {
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this] { if (!m_done) { updateManipulators(); } });
    return;
  }
  if (!m_manipulators) {
    return;
  }
  // What the handles stand on, worked out once for all of them and kept
  // while one is dragged (mitcad#8055).
  const CommandContext::KeptHandleFacts facts(m_host, m_manipulators->isDragging());
  std::vector<ManipulatorOverlay::Handle> handles;
  // The preview markers an arrow of the command may stand for
  // (PreviewMarker::unlessArrow), by their place in `handles`.
  std::vector<std::size_t> unlessArrow;
  if ((m_def.previewMarkers || m_def.previewMarkersIn) && !m_shownReport.isEmpty()) {
    const std::vector<PreviewMarker> markers =
        m_def.previewMarkersIn ? m_def.previewMarkersIn(m_shownReport, m_state) : m_def.previewMarkers(m_shownReport);
    // A datum's markers where the view shows the datum (mitcad#1029,
    // mitcad#2048: a construction plane's normal).
    const bool datum = m_shownReport.contains(QStringLiteral("datum"));
    const gp_Trsf placed = datum ? m_host.datumPlacement(m_editUid) : gp_Trsf();
    for (const PreviewMarker& marker : markers) {
      Manipulator point;
      point.kind = Manipulator::Kind::Marker;
      point.origin = marker.point;
      if (marker.direction) {
        point.direction = *marker.direction;
        point.pointing = true;
        if (marker.captioned) {
          // Drawn beside the arrow (mitcad#3529), its own text where it
          // has one (mitcad#3895).
          point.text = marker.caption.isEmpty() ? marker.label : marker.caption;
        }
      }
      point.measuredTo = marker.measuredTo;
      if (datum) {
        point.origin.Transform(placed);
        point.direction.Transform(placed);
        if (point.measuredTo) {
          point.measuredTo->Transform(placed);
        }
      }
      if (marker.unlessArrow && point.pointing) {
        unlessArrow.push_back(handles.size());
      }
      handles.push_back({QStringLiteral("preview_anchor"), marker.label, point, 0.0});
      handles.back().logged = marker.logged;
      if (point.measuredTo) {
        // As a length's value box shows it (mitcad#7307).
        handles.back().text = plain(point.origin.Distance(*point.measuredTo) / m_host.unitMillimetres(), 4) +
                              QLatin1Char(' ') + m_host.lengthUnit();
      }
    }
  }
  // The picks' own markers (mitcad#3467), whatever the preview does, and
  // the provisional one of what a click would give the active input.
  if (m_def.pickMarkers || m_hoverMarker) {
    std::vector<PreviewMarker> markers;
    if (m_def.pickMarkers) {
      try {
        markers = m_def.pickMarkers(m_state, m_host);
      } catch (const std::exception&) {
        markers.clear(); // the model could not place them
      }
    }
    if (m_hoverMarker && m_hoverMarker->input == m_active) {
      markers.push_back(*m_hoverMarker);
    }
    // A provisional marker in the input's hover colour, as the view's hover
    // in a command (docs/ui-conventions.md, "Colors", rule 12): the input's
    // colour lighter, the view's Hover where that is under 3:1 against the
    // view's background it is drawn on, and Hover darker or lighter where
    // that is too (readableHoverColor).
    QColor top;
    QColor bottom;
    m_host.viewer().backgroundColors(top, bottom);
    const QColor background((top.red() + bottom.red()) / 2, (top.green() + bottom.green()) / 2,
                            (top.blue() + bottom.blue()) / 2);
    const QColor hover = viewColor(ColorRole::Hover, m_host.viewer().backgroundDark());
    QStringList logged;
    for (const PreviewMarker& marker : markers) {
      Manipulator point;
      point.kind = Manipulator::Kind::Marker;
      point.origin = marker.point;
      if (marker.direction) {
        // An arrow the way it points (mitcad#4350: a joint origin's Z
        // axis), its caption beside it.
        point.direction = *marker.direction;
        point.pointing = true;
        if (marker.captioned) {
          point.text = marker.caption.isEmpty() ? marker.label : marker.caption;
        }
      }
      ManipulatorOverlay::Handle handle{QStringLiteral("pick_marker"), marker.label, point, 0.0};
      // The input's swatch colour, as the panel shows it beside the input.
      const QColor swatch = m_presenter ? m_presenter->colorOf(marker.input) : commandInputColor(0);
      handle.tint = marker.provisional ? readableHoverColor(swatch.lighter(130), background, hover) : swatch;
      // Where a click gives nothing (mitcad#4873): the error colour, the
      // reason its label.
      if (marker.refused) {
        handle.tint = viewColor(ColorRole::ErrorBorder, m_host.viewer().backgroundDark());
      }
      handle.provisional = marker.provisional;
      handles.push_back(std::move(handle));
      logged << QStringLiteral("%1%2%3 (%4)")
                    .arg(marker.label, marker.provisional ? QStringLiteral(" provisional") : QString(),
                         marker.refused ? QStringLiteral(" refused") : QString(), marker.input);
    }
    // Which markers stand now, for UI tests (their places: "Pick marker
    // ..." of ManipulatorOverlay).
    const QString line = logged.isEmpty() ? QStringLiteral("none") : logged.join(QStringLiteral(", "));
    if (line != m_loggedPickMarkers) {
      m_loggedPickMarkers = line;
      qDebug().noquote() << QStringLiteral("%1 pick markers: %2").arg(m_def.name, line);
    }
  } else if (m_def.hoverMarker && !m_loggedPickMarkers.isEmpty() && m_loggedPickMarkers != QStringLiteral("none")) {
    m_loggedPickMarkers = QStringLiteral("none");
    qDebug().noquote() << QStringLiteral("%1 pick markers: none").arg(m_def.name);
  }
  for (const Slot& slot : slotsOf(false)) {
    // The shown inputs' handles, and those that stay while folded away
    // (InputDef::handleWhenHidden, mitcad#656).
    if (!isShown(slot) && !slot.def->handleWhenHidden) {
      continue;
    }
    if (slot.def->toggles && (!m_shownReport.isEmpty() || slot.def->togglesUnpreviewed) &&
        (!slot.def->togglesWhileActive || slot.key == m_active)) {
      try {
        for (const Manipulator& toggle : slot.def->toggles(scopeOf(slot), m_host, m_shownReport)) {
          handles.push_back({slot.key, slot.def->label, toggle, 0.0});
        }
      } catch (const std::exception&) {
        // the model could not place them
      }
    }
    if (slot.def->type != InputDef::Type::Value ||
        (!slot.def->manipulator && !slot.def->manipulators && !slot.def->previewManipulator)) {
      continue;
    }
    // A list row's handles in the row being edited only (mitcad#4639).
    if (slot.def->handlesInEditedRow && !slot.list.isEmpty() && slot.row != editedRow(slot.list)) {
      continue;
    }
    const double typed = m_state.value(slot.key);
    // The input's handle while it has a value; its several handles
    // (mitcad#1747) also while it has none, at their autoValue.
    std::vector<Manipulator> made;
    try {
      if (slot.def->manipulator && std::isfinite(typed)) {
        if (const std::optional<Manipulator> one = slot.def->manipulator(scopeOf(slot), m_host)) {
          made.push_back(*one);
        }
      }
      // A handle placed by the shown preview's report (mitcad#3144).
      if (slot.def->previewManipulator && std::isfinite(typed)) {
        if (std::optional<Manipulator> one = slot.def->previewManipulator(scopeOf(slot), m_host, m_shownReport)) {
          // A datum's handle where the view shows the datum, as its
          // markers above (mitcad#3895: Plane Along Path's Distance).
          if (m_shownReport.contains(QStringLiteral("datum"))) {
            const gp_Trsf placed = m_host.datumPlacement(m_editUid);
            one->origin.Transform(placed);
            one->direction.Transform(placed);
            one->reference.Transform(placed);
          }
          made.push_back(*one);
        }
      }
      if (slot.def->manipulators) {
        for (const Manipulator& each : slot.def->manipulators(scopeOf(slot), m_host)) {
          made.push_back(each);
        }
      }
      // Worked out in the part's own coordinates: where its occurrence is
      // seen in the design (mitcad#1743).
      if (m_def.handlesSeenAt && !made.empty()) {
        if (const std::optional<gp_Trsf> seen = m_def.handlesSeenAt(scopeOf(slot), m_host)) {
          for (Manipulator& each : made) {
            each.origin.Transform(*seen);
            each.direction.Transform(*seen);
            each.reference.Transform(*seen);
          }
        }
      }
    } catch (const std::exception&) {
      made.clear(); // the model could not place them
    }
    // Whether the input's field may take the keyboard: its arrows and
    // rings then show the value in a box while dragged (mitcad#4638).
    std::optional<bool> keyboard;
    for (const Manipulator& handle : made) {
      const double value = std::isfinite(typed) ? typed : handle.autoValue;
      if (!std::isfinite(value)) {
        continue;
      }
      bool dragBox = false;
      if (!handle.valueBox &&
          (handle.kind == Manipulator::Kind::Arrow || handle.kind == Manipulator::Kind::Ring)) {
        if (!keyboard) {
          keyboard = fieldTakesKeyboard(slot.key);
        }
        dragBox = *keyboard;
      }
      // The value as a box shows it (mitcad#656): the number in the
      // document's unit, as a drag writes it.
      QString text;
      if (handle.valueBox || dragBox) {
        switch (slot.def->valueKind) {
        case ValueKind::Length:
          text = plain(value / m_host.unitMillimetres(), 4) + QLatin1Char(' ') + m_host.lengthUnit();
          break;
        case ValueKind::Angle:
          text = plain(value * kDegreesPerRadian, 2) + QChar(0x00B0); // a degree sign (mitcad#656)
          break;
        case ValueKind::Unitless:
          text = plain(value, 4);
          break;
        case ValueKind::Ratio:
          text = plain(value * 100.0, 2) + QStringLiteral(" %");
          break;
        }
      }
      handles.push_back({slot.key, slot.def->label, handle, value, text});
      // A drag's step (mitcad#1431): a length's own size may count as its
      // scale; no finer than the box's last decimal (4 in the unit shown).
      ManipulatorOverlay::Handle& added = handles.back();
      added.length = slot.def->valueKind == ValueKind::Length;
      added.finest = slot.def->valueKind == ValueKind::Length ? 1e-4 * m_host.unitMillimetres() : 1e-4;
      // The field's label as the panel shows it now: the arrow's tooltip
      // (mitcad#3833).
      added.field = slot.def->labelIn(scopeOf(slot));
      added.dragBox = dragBox;
    }
  }
  if (m_def.viewLines) {
    // The command's own lines (mitcad#656: a belt's pitch line).
    try {
      std::vector<std::vector<gp_Pnt>> lines = m_def.viewLines(m_state, m_host);
      // In the part's own coordinates, as its handles (mitcad#1743).
      if (m_def.handlesSeenAt && !lines.empty()) {
        if (const std::optional<gp_Trsf> seen = m_def.handlesSeenAt(m_state, m_host)) {
          for (std::vector<gp_Pnt>& line : lines) {
            for (gp_Pnt& point : line) {
              point.Transform(*seen);
            }
          }
        }
      }
      m_manipulators->setLines(std::move(lines));
    } catch (const std::exception&) {
      m_manipulators->setLines({});
    }
  }
  // From the last one, so that the places before it stay.
  for (auto index = unlessArrow.rbegin(); index != unlessArrow.rend(); ++index) {
    const Manipulator marker = handles[*index].manipulator;
    if (std::any_of(handles.begin(), handles.end(), [&marker](const ManipulatorOverlay::Handle& handle) {
          return arrowShowsWay(handle.manipulator, marker.origin, marker.direction);
        })) {
      handles.erase(handles.begin() + static_cast<std::ptrdiff_t>(*index));
    }
  }
  m_manipulators->setHandles(std::move(handles));
  // An open value editor keeps its knob clear, which the value moved
  // (mitcad#4638).
  if (m_valueBox) {
    keepKnobClear();
  }
  updateViewZones(); // the command's lines in colours of their own (mitcad#3997)
}

bool CommandSession::fieldTakesKeyboard(const QString& key) const {
  const auto slot = slotOf(key);
  if (!slot || slot->def->type != InputDef::Type::Value) {
    return false;
  }
  if (m_presenter != nullptr && !m_presenter->inputEnabled(key)) {
    return false;
  }
  // Disabled by its definition (InputDef::enabled), as the panel shows it
  // (mitcad#3917).
  if (slot->def->enabled && !slot->def->enabled(scopeOf(*slot))) {
    return false;
  }
  // Shown: not hidden by its conditions (mitcad#3828).
  const QVector<Slot> shown = slotsOf(true);
  return std::any_of(shown.begin(), shown.end(), [&key](const Slot& each) { return each.key == key; });
}

void CommandSession::openValueBox(const QString& key, const QPoint& at, bool overBox) {
  if (m_done || m_suspended || m_host.asynchronousCommands()) {
    return;
  }
  const auto slot = slotOf(key);
  if (!slot || slot->def->type != InputDef::Type::Value) {
    return;
  }
  // Only an input whose field the panel shows enabled (mitcad#3828): a
  // handle kept in the view while its field is hidden (a placement's Offset
  // folded under More) or disabled opens none (mitcad#3917); one whose
  // only field is the view's box opens it all the same (mitcad#4873).
  if (!fieldTakesKeyboard(key) && !slot->def->viewBoxWhenHidden) {
    qDebug().noquote() << QStringLiteral("Value box %1 %2 not opened: its field is hidden or disabled")
                              .arg(m_def.name, key);
    return;
  }
  m_dragFocusKey.clear(); // the box has the keyboard now
  closeValueBox(true);
  auto* box = new QLineEdit(&m_host.viewer());
  box->setObjectName(QStringLiteral("manipulatorValueBox"));
  box->setText(m_state.text(key));
  if (box->text().isEmpty() && slot->def->autoText) {
    // What the empty field works out to, as the panel shows it.
    box->setPlaceholderText(slot->def->autoText(scopeOf(*slot), m_host));
  }
  // Up, Down and the wheel step its value as the panel's field's
  // (mitcad#2327): the tooltip says how.
  box->setToolTip(
      ParameterField::stepTooltip(QString(), valueBoxSteps(m_def.name, *slot->def, scopeOf(*slot)).stepLimit));
  m_valueBoxWheel = 0;
  QWidget* viewer = &m_host.viewer();
  // Room for an expression at the text size in use (mitcad#3828:
  // "(d4 + 12.5 mm) / 2" and the fx button), never wider than the view.
  const int room = box->fontMetrics().horizontalAdvance(QStringLiteral("(d12 + 1000.25 mm) / 2")) +
                   box->fontMetrics().height() * 3;
  box->setFixedWidth(std::max(96, std::min(room, std::max(96, viewer->width() - 8))));
  box->move(valueBoxPlace(*box, at, overBox));
  box->installEventFilter(this);
  // The panel field's parameter tools (mitcad#3828): the parameters while a
  // name is typed, the fx list, name = value and Add User Parameter….
  // Attached after the box's own filter, so that its list takes Enter, Esc
  // and Up and Down first while it is open; the box steps the value itself
  // (stepBoxValue).
  ParameterFieldOptions tools = valueBoxSteps(m_def.name, *slot->def, scopeOf(*slot));
  tools.steps = false;
  tools.own = scopeOf(*slot).parameterName(slot->def->id);
  tools.keepOwn = !tools.own.isEmpty();
  tools.naming = true;
  ParameterField::attach(box, tools);
  // A press in the 3D View outside the box keeps what was typed and is
  // taken by it (valueBoxViewPress).
  m_valueBoxViewFilter.install(viewer);
  m_valueBoxSwallowRelease = false;
  connect(box, &QLineEdit::textEdited, this, [this, key](const QString& text) {
    if (!m_done && m_presenter != nullptr && m_presenter->actions().textEdited) {
      m_presenter->actions().textEdited(key, text);
    }
  });
  m_valueBox = box;
  m_valueBoxKey = key;
  m_valueBoxBefore = m_state.text(key);
  m_valueBoxHeld = false;
  if (m_manipulators) {
    m_manipulators->setEditorKey(key); // one box at the handle (mitcad#4638)
  }
  markValueBox(!std::isfinite(m_state.value(key)) && !slot->def->autoText);
  if (m_presenter != nullptr) {
    // Its label in the panel, "Distance (d4)", says it is edited here.
    m_presenter->setInputEditedInView(key, true);
  }
  box->show();
  box->raise();
  box->setFocus();
  box->selectAll();
  const QPoint centre = box->mapTo(box->window(), box->rect().center());
  qDebug().noquote() << QStringLiteral("Value box %1 %2 opened: %3 at %4,%5")
                            .arg(m_def.name, key, box->text())
                            .arg(centre.x())
                            .arg(centre.y());
  if (m_manipulators) {
    // Where it went in the view, for UI tests (mitcad#3917: a small window
    // and a large text size): inside the view, off the panels over it and
    // off the other value boxes.
    const QRect placed = box->geometry();
    qDebug().noquote() << QStringLiteral("Value box %1 %2 placed %3,%4 %5x%6 in a view of %7x%8: %9")
                              .arg(m_def.name, key)
                              .arg(placed.x())
                              .arg(placed.y())
                              .arg(placed.width())
                              .arg(placed.height())
                              .arg(viewer->width())
                              .arg(viewer->height())
                              .arg(m_manipulators->editorPlaceNote(placed, key));
  }
}

QPoint CommandSession::valueBoxPlace(const QWidget& box, const QPoint& at, bool overBox) const {
  const QWidget* viewer = &m_host.viewer();
  const QSize size(box.width(), box.sizeHint().height());
  const QRect place = m_manipulators ? m_manipulators->editorPlace(at, size, overBox)
                                     : QRect(QPoint(at.x() - size.width() / 2, at.y() - size.height() / 2), size);
  return {std::clamp(place.x(), 0, std::max(0, viewer->width() - size.width())),
          std::clamp(place.y(), 0, std::max(0, viewer->height() - size.height()))};
}

void CommandSession::followHandle(const QString& key) {
  if (!m_valueBox || key != m_valueBoxKey || !m_manipulators) {
    return;
  }
  // Beside the knob as it is drawn now (over the handle's value box when it
  // shows one), as the editor opened (mitcad#4638): a value typed or
  // dragged moves the knob, and the editor keeps clear of it, so that the
  // knob can still be grabbed.
  if (const auto anchor = m_manipulators->editorAnchor(key)) {
    const QPoint to = valueBoxPlace(*m_valueBox, anchor->at, anchor->overBox);
    if (to != m_valueBox->pos()) {
      m_valueBox->move(to);
    }
  }
}

void CommandSession::keepKnobClear() {
  if (!m_valueBox || !m_manipulators) {
    return;
  }
  // The editor stays where it opened, under the pointer that steps its
  // value with the wheel or the keys; only a knob that a typed value moved
  // under it moves it beside the knob again, so that the knob can still be
  // grabbed (mitcad#4638). An editor over the handle's own value box covers
  // that box by design and stays.
  const auto anchor = m_manipulators->editorAnchor(m_valueBoxKey);
  if (!anchor || anchor->overBox) {
    return;
  }
  constexpr int kKnobClearance = 10; // the knob's radius and a margin, pixels
  if (m_valueBox->geometry()
          .adjusted(-kKnobClearance, -kKnobClearance, kKnobClearance, kKnobClearance)
          .contains(anchor->at)) {
    followHandle(m_valueBoxKey);
  }
}

bool CommandSession::typeAtHandle(const QString& key, const QString& text) {
  if (m_done || m_suspended || m_valueBox || !m_manipulators || m_manipulators->isDragging() ||
      m_host.asynchronousCommands() || text.isEmpty()) {
    return false;
  }
  const auto anchor = m_manipulators->editorAnchor(key);
  if (!anchor) {
    qDebug().noquote() << QStringLiteral("Panel %1: %2 types in the panel: no arrow or ring of it in the 3D View")
                              .arg(m_def.name, key);
    return false;
  }
  if (!fieldTakesKeyboard(key)) {
    return false;
  }
  openValueBox(key, anchor->at, anchor->overBox);
  QLineEdit* box = m_valueBox;
  if (box == nullptr || m_valueBoxKey != key) {
    return false;
  }
  // What still has the keyboard while the view's window is not active yet
  // (the panel's field in a window of its own): the keys typed meanwhile go
  // on to the editor (eventFilter) until it closes.
  if (QWidget* from = QApplication::focusWidget(); from != nullptr && from != box) {
    m_typedFrom = from;
    from->installEventFilter(this);
  }
  // The panel's window may be one of its own (a floating card, a torn-off
  // dock) sharing the main window's keyboard: the view's window takes the
  // keys, as a value field's window does (focusField, mitcad#2391).
  QWidget* window = box->window();
  const QWidget* active = QApplication::activeWindow();
  if (active != nullptr && active != window && QApplication::activePopupWidget() == nullptr &&
      GlassCard::keyboardHost(active) == GlassCard::keyboardHost(window)) {
    window->activateWindow();
    TestInputTime::activated(window);
    box->setFocus();
  }
  // The key replaces the text, selected whole as it was in the field; as
  // typed (textEdited: the input and its preview follow, openValueBox).
  box->selectAll();
  box->insert(text);
  qDebug().noquote() << QStringLiteral("Value box %1 %2 opened by typing: %3").arg(m_def.name, key, box->text());
  return true;
}

void CommandSession::stepValueBox(bool back) {
  if (!m_valueBox || !m_manipulators) {
    return;
  }
  const QString from = m_valueBoxKey;
  // What was typed kept, as Enter keeps it; the keyboard goes on below.
  closeValueBox(true);
  if (m_done || m_suspended) {
    return;
  }
  const QStringList keys = m_manipulators->boxKeys();
  // The panel's own Tab order (mitcad#5623, GitHub report: Points from
  // Coordinates' X, Y and Z have arrows without value boxes, and Tab in
  // X's editor reached nothing): from the input edited on to the next
  // field the panel shows (the previous one with Shift+Tab), its hidden and
  // disabled fields skipped, never OK or Cancel. A field whose input has a
  // value box in the view opens its editor there (Hole's dimensions, box
  // to box); any other gets the keyboard in the panel, its text selected,
  // given, so that its first typed key opens the editor at its own arrow
  // or ring (typeAtHandle), as the first field's did.
  const std::vector<CommandPresenter::TabStop> stops =
      m_presenter != nullptr ? m_presenter->tabStops() : std::vector<CommandPresenter::TabStop>();
  const auto self = std::find_if(stops.begin(), stops.end(), [&from](const CommandPresenter::TabStop& stop) {
    return stop.key == from;
  });
  if (self != stops.end()) {
    const QString tab = back ? QStringLiteral("Shift+Tab") : QStringLiteral("Tab");
    const auto count = static_cast<qsizetype>(stops.size());
    const auto index = static_cast<qsizetype>(self - stops.begin());
    for (qsizetype i = 1; i < count; ++i) {
      const CommandPresenter::TabStop& stop = stops[static_cast<std::size_t>((index + (back ? count - i : i)) % count)];
      if (keys.contains(stop.key) && fieldTakesKeyboard(stop.key)) {
        if (const auto centre = m_manipulators->boxCentre(stop.key)) {
          qDebug().noquote() << QStringLiteral("Value box %1 %2: %3 -> %4 (its box in the view)")
                                    .arg(m_def.name, tab, from, stop.key);
          openValueBox(stop.key, *centre);
          return;
        }
      }
      if (stop.shown && m_presenter->focusTabStop(stop, back)) {
        qDebug().noquote() << QStringLiteral("Value box %1 %2: %3 -> %4 (its panel field)")
                                  .arg(m_def.name, tab, from, stop.key);
        return;
      }
    }
    // No other field: its own goes on with the keyboard, as after Enter.
    if (fieldTakesKeyboard(from) && m_presenter->focusValue(from)) {
      qDebug().noquote() << QStringLiteral("Value box %1 %2: %3 has no other field; its panel field has the keyboard")
                                .arg(m_def.name, tab, from);
    }
    return;
  }
  // A frontend without the panel's order: the next value box in the view.
  const qsizetype at = keys.indexOf(from);
  if (keys.isEmpty()) {
    return;
  }
  const qsizetype step = back ? keys.size() - 1 : 1;
  const QString next = keys.at(((at < 0 ? 0 : at) + step) % keys.size());
  if (const auto centre = m_manipulators->boxCentre(next)) {
    openValueBox(next, *centre);
  }
}

void CommandSession::stepBoxValue(double by, const QString& how) {
  if (!m_valueBox) {
    return;
  }
  const auto slot = slotOf(m_valueBoxKey);
  if (!slot) {
    return;
  }
  QLineEdit* box = m_valueBox;
  // The panel field's rules and log ("Value field Box Height: Up stepped
  // 10 mm to 11 mm"); the new text goes in as typed (textEdited: the input
  // and its preview follow, openValueBox), with the box's own undo.
  ParameterField::stepText(box->text(), valueBoxSteps(m_def.name, *slot->def, scopeOf(*slot)), by, how, box,
                           [box](const QString& after) {
                             box->selectAll();
                             box->insert(after);
                           });
}

void CommandSession::markValueBox(bool invalid) {
  if (!m_valueBox) {
    return;
  }
  const bool changed = invalid != m_valueBoxInvalid;
  m_valueBoxInvalid = invalid;
  // As the value boxes in the view look (ManipulatorOverlay); the error
  // colour round a text that is not a value.
  m_valueBox->setStyleSheet(
      QStringLiteral("QLineEdit { background: rgba(255, 255, 255, 245); color: %1;"
                     " border: 1.5px solid %2; border-radius: 4px; padding: 1px 5px; }")
          .arg(viewColor(ColorRole::ViewInk, false).name(),
               viewColor(invalid ? ColorRole::ErrorBorder : ColorRole::Select, false).name()));
  if (changed) {
    qDebug().noquote() << QStringLiteral("Value box %1 %2 %3")
                              .arg(m_def.name, m_valueBoxKey, invalid ? QStringLiteral("invalid") : QStringLiteral("valid"));
  }
}

bool CommandSession::valueBoxRefuses() const {
  // Not while the typed text waits for the model (numericInputAction): it
  // is not evaluated yet, and the panel shows what it gives.
  return m_valueBox && m_valueBoxInvalid && !m_pendingNumbers.contains(m_valueBoxKey);
}

void CommandSession::closeValueBox(bool keep, bool focusField) {
  if (!m_valueBox) {
    return;
  }
  QLineEdit* box = m_valueBox;
  m_valueBox = nullptr;
  const QString key = std::exchange(m_valueBoxKey, QString());
  m_valueBoxHeld = false;
  if (m_manipulators) {
    m_manipulators->setEditorKey(QString());
  }
  if (!m_valueBoxSwallowRelease) {
    m_valueBoxViewFilter.remove(); // else once the press's release is taken
  }
  if (ParameterField* tools = ParameterField::of(box)) {
    tools->close(); // its list with it
  }
  if (m_presenter != nullptr) {
    m_presenter->setInputEditedInView(key, false);
  }
  // What was typed is the box's text (every edit of it goes through
  // textEdited): the state has it only once the session's numeric input is
  // idle, and lags behind it while the model computes (numericInputAction;
  // mitcad#4221: Enter during a preview's display refinement).
  const QString typed = box->text();
  if (!keep && !m_done && m_presenter != nullptr && m_presenter->actions().textEdited &&
      (typed != m_valueBoxBefore || m_state.text(key) != m_valueBoxBefore)) {
    m_presenter->actions().textEdited(key, m_valueBoxBefore);
  }
  QString kept = typed;
  if (keep && !m_done && m_presenter != nullptr && m_presenter->actions().textEdited) {
    // A bare number keeps its unit in the panel ("15" is "15 mm").
    const auto slot = slotOf(key);
    const QString number = typed.trimmed();
    if (slot && slot->def->valueKind != ValueKind::Unitless && slot->def->valueKind != ValueKind::Ratio &&
        parsePlainNumber(number)) {
      // An angle with a degree sign, a length as "15 mm" (mitcad#656).
      const QString unit = slot->def->valueKind == ValueKind::Angle ? QString(QChar(0x00B0))
                                                                    : QLatin1Char(' ') + m_host.lengthUnit();
      kept = number + unit;
      m_presenter->actions().textEdited(key, kept);
    }
  }
  if (keep && !m_done && m_presenter != nullptr && m_presenter->actions().valueCommitted) {
    m_presenter->actions().valueCommitted(key);
  }
  m_valueBoxInvalid = false;
  box->removeEventFilter(this);
  if (QWidget* from = std::exchange(m_typedFrom, nullptr)) {
    from->removeEventFilter(this); // typeAtHandle's (mitcad#4142)
  }
  box->hide();
  box->deleteLater();
  // The text the input keeps: after Esc the one it had before the box,
  // which textEdited above gives it back on the next turn (the state
  // follows when the session's numeric input is idle, mitcad#3828); after
  // Enter the one given to it above, not the state's, which may still wait
  // for the model (mitcad#4221).
  qDebug().noquote() << QStringLiteral("Value box %1 %2 closed: %3")
                            .arg(m_def.name, key, m_done ? QString() : keep ? kept : m_valueBoxBefore);
  // Enter, Esc or a press in the view (mitcad#3828): the panel's field of
  // the value goes on with the keyboard, its text selected, while it is
  // still shown and enabled.
  if (focusField && !m_done && !m_suspended && m_presenter != nullptr) {
    if (fieldTakesKeyboard(key) && m_presenter->focusValue(key)) {
      qDebug().noquote() << QStringLiteral("Value box %1 %2: its panel field has the keyboard").arg(m_def.name, key);
    }
  }
}

bool CommandSession::valueBoxViewPress(const QMouseEvent& press) {
  if (!m_valueBox) {
    return false;
  }
  // On its own arrow or ring (mitcad#4638, GitHub #1523): it stays open
  // through the drag, its text following the value; a click without a
  // drag opens it again (handleClicked), keeping what was typed.
  // Not while its text is no value: refused below, as before.
  if (m_manipulators && !m_valueBoxKey.isEmpty() && !valueBoxRefuses() &&
      m_manipulators->pressedValueKey(press.position()) == m_valueBoxKey) {
    m_valueBoxHeld = true;
    qDebug().noquote() << QStringLiteral("Value box %1 %2 stays open for a drag of its handle")
                              .arg(m_def.name, m_valueBoxKey);
    return false;
  }
  // On a handle or a value box: it goes on to the handle (a drag of it, or
  // another box), the box keeping what was typed as it loses the keyboard.
  if (m_manipulators && m_manipulators->takesPress(press.position())) {
    if (!valueBoxRefuses()) {
      closeValueBox(true);
      return false;
    }
  }
  if (valueBoxRefuses()) {
    // Not a value (mitcad#1181): the box stays, its error shown, and the
    // press does nothing in the view.
    qDebug().noquote() << QStringLiteral("Value box %1 %2 refused: %3")
                              .arg(m_def.name, m_valueBoxKey, logname::text(m_valueBox->text()));
    m_valueBox->setFocus(Qt::OtherFocusReason);
    m_valueBoxSwallowRelease = true;
    return true;
  }
  qDebug().noquote() << QStringLiteral("Value box %1 %2: a press in the view keeps it").arg(m_def.name, m_valueBoxKey);
  m_valueBoxSwallowRelease = true;
  closeValueBox(true, true);
  return true;
}

void CommandSession::dragReleased(const QString& key) {
  if (m_done || m_suspended) {
    return;
  }
  if (m_valueBox) {
    // The value editor kept open through the drag of its own handle
    // (mitcad#4638, GitHub #1523): it has the keyboard again with the
    // dragged value selected, so that what is typed replaces it.
    if (key == m_valueBoxKey) {
      QLineEdit* box = m_valueBox;
      box->setFocus(Qt::OtherFocusReason);
      box->selectAll();
      qDebug().noquote() << QStringLiteral("Value box %1 %2 has the keyboard after the drag: %3")
                                .arg(m_def.name, key, box->text());
    }
    return;
  }
  m_dragFocusKey = key;
  m_dragFocusFrom = QApplication::focusWidget();
  handOffDragFocus();
}

void CommandSession::handOffDragFocus() {
  if (m_dragFocusKey.isEmpty() || m_pendingNumbers.contains(m_dragFocusKey)) {
    return; // none, or its last value still waits for the model
  }
  const QString key = std::exchange(m_dragFocusKey, QString());
  const QPointer<QWidget> from = std::exchange(m_dragFocusFrom, nullptr);
  if (m_done || m_suspended || m_cancelRequested || m_committing || m_presenter == nullptr || m_valueBox ||
      (m_manipulators && m_manipulators->isDragging())) {
    return;
  }
  // The keyboard went elsewhere since the release (a field clicked, a
  // dialog): it stays there.
  if (QApplication::focusWidget() != from.data() || QApplication::activeModalWidget() != nullptr ||
      QApplication::activePopupWidget() != nullptr) {
    qDebug().noquote() << QStringLiteral("Panel %1: the drag of %2 leaves the keyboard where it went")
                              .arg(m_def.name, key);
    return;
  }
  if (!fieldTakesKeyboard(key)) {
    // No field of its own shown and enabled (mitcad#3917: a placement's
    // Offset folded under More, a disabled field).
    qDebug().noquote() << QStringLiteral("Panel %1: the drag of %2 leaves the keyboard where it is: its field is "
                                         "hidden or disabled")
                              .arg(m_def.name, key);
    return;
  }
  // Given, not chosen: its first typed key may open the value editor at
  // the handle (mitcad#4142).
  if (m_presenter->focusValueGiven(key)) {
    qDebug().noquote() << QStringLiteral("Panel %1: the drag of %2 gives its field the keyboard: %3")
                              .arg(m_def.name, key, m_state.text(key));
  }
}

void CommandSession::manipulatorDragged(const QString& key, double value) {
  // Set aside, its handles take nothing (mitcad#1844), also a drag that
  // began before.
  if (m_suspended || (m_presenter && !m_presenter->inputEnabled(key))) { return; }
  // The provisional tool follows at once, also while the model computes
  // (mitcad#636).
  dragProxyMoved(key, value);
  if (m_host.modelBusy()) {
    numericInputAction(key, [this, key, value] { manipulatorDragged(key, value); });
    return;
  }
  supersedePendingNumbers(key);
  ++m_generation;
  const auto slot = slotOf(key);
  if (!slot || m_done) {
    return;
  }
  // The handle's bounds (Manipulator::minimum, maximum): the text reads
  // within them (mitcad#3098).
  const auto [minimum, maximum] = m_manipulators ? m_manipulators->boundsOf(key)
                                                 : std::pair{-std::numeric_limits<double>::infinity(),
                                                             std::numeric_limits<double>::infinity()};
  QString text;
  switch (slot->def->valueKind) {
  case ValueKind::Length: {
    const double size = m_host.unitMillimetres();
    text = boundedNumber(value / size, 4, size, minimum, maximum) + QLatin1Char(' ') + m_host.lengthUnit();
    break;
  }
  case ValueKind::Angle:
    // As a value box writes it (mitcad#656).
    text = boundedNumber(value * kDegreesPerRadian, 2, kRadiansPerDegree, minimum, maximum) + QChar(0x00B0);
    break;
  case ValueKind::Unitless:
    text = boundedNumber(value, 4, 1.0, minimum, maximum);
    break;
  case ValueKind::Ratio:
    text = boundedNumber(value * 100.0, 2, 0.01, minimum, maximum) + QStringLiteral(" %");
    break;
  }
  m_state.setText(key, text);
  evaluate(key);
  if (slot->def->onHandleDrag && m_handleDrag && m_handleDrag->key == key) {
    // The inputs that follow the handle dragged (mitcad#1747: an image's
    // corner moves its centre; mitcad#4553: a Free Move ring's turn read
    // into all three angles), from where they were when the drag began.
    QStringList before;
    for (const InputDef& input : m_def.inputs) {
      before << m_state.text(input.id);
    }
    slot->def->onHandleDrag(m_handleDrag->element, m_handleDrag->atStart, m_state, m_host);
    text = m_state.text(key);
    // For UI tests: what the drag set besides its own value.
    QStringList set;
    for (int i = 0; i < m_def.inputs.size(); ++i) {
      const QString& id = m_def.inputs.at(i).id;
      if (id != key && m_state.text(id) != before.at(i)) {
        set << QStringLiteral("%1 %2").arg(id, m_state.text(id));
      }
    }
    if (!set.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Panel %1: the drag of %2 to %3 sets %4")
                                .arg(m_def.name, key, text, set.join(QStringLiteral(", ")));
    }
  }
  // The value editor kept open through the drag of its handle shows the
  // dragged value (mitcad#4638), as its field has it; setText emits no
  // textEdited, so nothing is typed into the input twice. A value that
  // arrives after the release stays selected, as the release left the
  // text.
  if (m_valueBox && key == m_valueBoxKey && m_valueBox->text() != text) {
    m_valueBox->setText(text);
    if (m_valueBox->hasFocus()) {
      m_valueBox->selectAll();
    }
    qDebug().noquote() << QStringLiteral("Value box %1 %2 follows the drag: %3").arg(m_def.name, key, text);
  }
  if (slot->def->onChange) {
    // As a typed value (mitcad#375).
    slot->def->onChange(m_state, m_host);
  }
  // The box at the cursor shows the value whose handle is dragged
  // (mitcad#444: BUILD's tilt beside its length).
  if (slot->def->cursorBox && m_cursorBox && key != m_cursorKey) {
    setCursorKey(key);
  }
  inputsChanged();
  // Section Analysis' plane at about a frame's pace (mitcad#3662); other
  // commands keep the preview timer's.
  if (m_sectionDrag) {
    schedulePreview(kSectionDragDelayMs);
  }
}

void CommandSession::manipulatorDragStarted(const QString& key, int element) {
  // A new drag: the field of the one before does not take the keyboard
  // later (its value waited for the model, mitcad#3828).
  m_dragFocusKey.clear();
  m_handleDrag = HandleDrag{key, element, m_state};
  // A handle of a panel that shows a section moves its plane (Section
  // Analysis' Distance and Angle, mitcad#3662).
  m_sectionDrag = m_showsSection;
  if (m_sectionDrag) {
    qDebug().noquote() << QStringLiteral("Panel %1: the section follows the drag of %2").arg(m_def.name, key);
  }
}

void CommandSession::toggleElement(const QString& key, int element, Qt::KeyboardModifiers modifiers) {
  if (m_suspended || (m_presenter && !m_presenter->inputEnabled(key))) { return; }
  if (m_host.modelBusy()) {
    inputAction([this, key, element, modifiers] { toggleElement(key, element, modifiers); });
    return;
  }
  // The input's own answer to the click (InputDef::onToggle).
  if (const auto slot = slotOf(key); slot && slot->def->onToggle) {
    if (m_done) {
      return;
    }
    ++m_generation;
    const int rows = m_state.rowsRevision();
    slot->def->onToggle(element, m_state);
    qDebug().noquote() << QStringLiteral("%1 %2: toggle %3").arg(m_def.name, slot->def->label).arg(element);
    // A text input's new text, as the plain toggle below logs it (Pattern's
    // Suppressed, whose clicks may also pick an override's copy;
    // mitcad#5451), so the log tells the input's value whichever way the
    // click took.
    if (slot->def->type == InputDef::Type::Text) {
      logInputText(m_def, *slot->def, m_state.text(key));
    }
    // Another row's inputs (EditedRows::inView, mitcad#7196), as a click on
    // its line of the table shows them; the input taking the picks stays.
    rowsEdited(rows, false);
    inputsChanged();
    return;
  }
  // A selection's toggle picks its item, as a click on it in the view
  // would (InputDef::toggledItem, mitcad#3379: Bend Order's bend lines).
  if (const auto slot = slotOf(key); slot && slot->def->type == InputDef::Type::Selection) {
    if (m_done || !slot->def->toggledItem) {
      return;
    }
    std::optional<SelectionItem> item;
    try {
      item = slot->def->toggledItem(element, scopeOf(*slot), m_host);
    } catch (const std::exception&) {
      item.reset(); // the model could not tell it
    }
    if (!item) {
      return;
    }
    if (m_active != key) {
      activate(key);
    }
    qDebug().noquote() << QStringLiteral("%1 %2: toggle %3 picks %4")
                              .arg(m_def.name, slot->def->label)
                              .arg(element)
                              .arg(item->logDescription());
    // Shift held on a dot of an input that Shift + click places with does so
    // too (mitcad#7161: Piping's free ends). The click's own keys: the view
    // does not see a press that a dot takes.
    const bool places = slot->def->shiftClickApplies && modifiers.testFlag(Qt::ShiftModifier);
    picked({*item}, places ? Qt::ShiftModifier : Qt::NoModifier, false, 0);
    return;
  }
  ++m_generation;
  if (m_done) {
    return;
  }
  QList<int> numbers;
  for (const QString& part : m_state.text(key).split(QLatin1Char(','), Qt::SkipEmptyParts)) {
    bool ok = false;
    const int number = part.trimmed().toInt(&ok);
    if (ok && !numbers.contains(number)) {
      numbers.append(number);
    }
  }
  if (numbers.contains(element)) {
    numbers.removeAll(element);
  } else {
    numbers.append(element);
  }
  std::sort(numbers.begin(), numbers.end());
  QStringList texts;
  for (const int number : numbers) {
    texts << QString::number(number);
  }
  m_state.setText(key, texts.join(QStringLiteral(", ")));
  if (const auto slot = slotOf(key)) {
    logInputText(m_def, *slot->def, m_state.text(key));
  }
  inputsChanged();
}

void CommandSession::keepDraggedSection() {
  if (!m_sectionReleased) {
    return;
  }
  m_sectionReleased = false;
  ++m_measurements; // the numbers of an earlier plane are not this answer's
  qDebug().noquote() << QStringLiteral("Panel %1: no plane where the drag ended; the section stays").arg(m_def.name);
  m_host.keepDraggedSection();
}

void CommandSession::schedulePreview(int delay) {
  m_refineTimer.stop();
  if (m_sectionDrag || m_sectionReleased) {
    delay = std::max(delay, testSectionAnswerDelayMs());
  }
  if (!m_done && !m_cancelRequested && !m_committing && !m_suspended) {
    // Throttle from the first change; continuous input must not postpone
    // the timer forever. A completed job drains its latest input at once.
    if (!m_previewTimer.isActive() || m_previewTimer.remainingTime() > delay) {
      m_previewPauses = false;
      m_previewTimer.start(delay);
    }
  }
}

bool CommandSession::previewsOnPause(const QString& key) const {
  const auto slot = slotOf(key);
  if (!slot || !slot->def->previewOnPause) {
    return false;
  }
  const qsizetype picks = m_state.items(key).size();
  return picks > 1 || (picks == 1 && m_previewShown);
}

void CommandSession::schedulePreviewOnPause() {
  m_refineTimer.stop();
  if (m_done || m_cancelRequested || m_committing || m_suspended || (m_previewTimer.isActive() && !m_previewPauses)) {
    return;
  }
  if (!m_previewPauses) {
    qDebug().noquote() << QStringLiteral("Preview %1: waits for a pause in the picks").arg(m_def.name);
  }
  m_previewPauses = true;
  m_previewTimer.start(kPicksPauseMs);
}

void CommandSession::pickWaits() {
  if (m_done || m_cancelRequested || m_committing || m_commitRequested || m_previewGaveWay || !m_asyncPending ||
      !m_previewClock.isValid() || !m_host.asynchronousPreviews()) {
    return; // no preview computes (another job of the command is not stopped)
  }
  const InputDef* input = activeInput();
  if (input == nullptr || !input->previewOnPause) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Preview %1: gives way to the next pick").arg(m_def.name);
  m_previewGaveWay = true;
  m_host.cancelModelJob();
  // OK pressed now waits for the pick and computes the preview with it
  // (commitWaitsForInputs, commit).
  if (m_presenter) {
    m_presenter->setOkEnabled(true);
  }
}

bool CommandSession::previewReady(QString& message, bool& error) const {
  return previewReady(m_state, message, error);
}

bool CommandSession::previewReady(const CommandState& state, QString& message, bool& error) const {
  for (const Slot& slot : slotsOf(state, true)) {
    const InputDef& input = *slot.def;
    if (input.type == InputDef::Type::Selection && state.items(slot.key).size() < input.min) {
      // The input's own words (InputDef::missingText, mitcad#2194).
      QString own;
      if (input.missingText) {
        try {
          own = input.missingText(state, m_host);
        } catch (const std::exception&) {
          own.clear();
        }
      }
      message = m_missingProfiles > 0 && input.id == QStringLiteral("profiles")
                    ? tr("%n profile(s) deleted from %1: select a new one.", nullptr, m_missingProfiles)
                          .arg(m_missingSketches)
                : !own.isEmpty() ? own
                                 : tr("Select %1.").arg(input.label); // as the panel shows it (mitcad#5568)
      error = false;
      return false;
    }
    // An empty Auto field is NaN on purpose: the model works it out. So is
    // a loaded text that stands as it is (InputDef::keptText, mitcad#8084).
    if (input.type == InputDef::Type::Value && std::isnan(state.value(slot.key)) &&
        !(input.autoText && state.text(slot.key).trimmed().isEmpty()) &&
        !(input.keptText && input.keptText(state.text(slot.key).trimmed(), scopeOf(slot)))) {
      message = tr("%1: check the value.").arg(input.label);
      error = true;
      return false;
    }
  }
  // A row edited one at a time that is not shown now (mitcad#7196).
  for (const auto& rows : m_def.editedRows) {
    if (const auto invalid = rows->invalid(state)) {
      const QString name = rows->nameOf(state, invalid->row);
      message = name.isEmpty()
                    ? tr("%1 %2, %3: check the value.").arg(rows->rowName()).arg(invalid->row + 1).arg(invalid->label)
                    : tr("%1, %2: check the value.", "a row's name and its field").arg(name, invalid->label);
      error = true;
      return false;
    }
  }
  return true;
}

std::optional<CommandSession::RowsLeftOut> CommandSession::rowsLeftOut() const {
  RowsLeftOut out{m_state, QString(), QString()};
  QStringList rows;
  for (const InputDef& list : m_def.inputs) {
    if (list.type != InputDef::Type::List || !list.previewCompleteRows || (list.visible && !list.visible(m_state))) {
      continue;
    }
    // From the last row, so that the indices of those before stay.
    for (int i = out.state.rows(list.id) - 1; i >= 0; --i) {
      const CommandState row = out.state.row(list.id, i);
      const bool waits = std::any_of(list.children.begin(), list.children.end(), [&row](const InputDef& child) {
        return child.type == InputDef::Type::Selection && (!child.visible || child.visible(row)) &&
               row.items(child.id).size() < child.min;
      });
      if (waits) {
        out.state.removeRow(list.id, i);
        rows.prepend(QStringLiteral("%1 row %2").arg(list.id).arg(i + 1));
      }
    }
    if (out.state.rows(list.id) < std::max(1, list.minRows)) {
      return std::nullopt; // nothing of the list to preview
    }
  }
  if (rows.isEmpty()) {
    return std::nullopt;
  }
  QString unused;
  bool error = false;
  if (!previewReady(out.state, unused, error)) {
    return std::nullopt;
  }
  // What the first row left out needs, as the panel says it without the
  // preview.
  if (previewReady(m_state, out.message, error) || out.message.isEmpty()) {
    return std::nullopt;
  }
  out.rows = rows.join(QStringLiteral(", "));
  return out;
}

void CommandSession::runInspection() {
  QString message;
  bool error = false;
  if (!previewReady(message, error)) {
    // The cut this panel showed goes with the reference it came from
    // (mitcad#4552: Faces/Plane cleared with its ✕): the bodies whole
    // again, without its caps and hatch. A clip or measurement of the old
    // plane that lands later is not shown (showSectionRound reads no
    // section, measureInspection a newer generation). Cancel and OK give
    // back the view the panel opened over.
    if (m_showsSection) {
      m_host.showSection(QJsonValue());
    }
    m_showsSection = false;
    m_sectionReleased = false;
    m_presenter->setResult(QString());
    // The panel's notice stays first (mitcad#2769: what Measure measures
    // while a command is set aside under it).
    if (!m_activationNotice.isEmpty() && !error) {
      message = message.isEmpty() ? m_activationNotice : m_activationNotice + QLatin1Char('\n') + message;
    }
    showPanelMessage(message, error ? NoticeLevel::Error : NoticeLevel::Hint);
    m_host.viewer().setPreview(TopoDS_Shape());
    setPreviewHides({}); // no ghost: shown where it is (mitcad#4533)
    setPreviewPose({});  // nor a motion's position (mitcad#7238)
    if (m_def.keepsSection) {
      m_host.showPrintAnalysis(QJsonObject()); // nothing to analyse yet (mitcad#620)
    }
    if (m_manipulators) {
      m_manipulators->setHint(QString());
    }
    if (!m_shownReport.isEmpty()) {
      m_shownReport = {};
      updateManipulators();
    }
    setInspectionWaits(QString()); // nothing is asked for
    m_previewOk = true; // OK closes it anyway
    m_shownKey = QByteArrayLiteral("inspection");
    // A command with its own model commands (mitcad#375) has nothing to
    // apply yet: OK says what is missing.
    m_presenter->setOkEnabled(!m_def.apply && !m_def.okNeedsAnswer);
    return;
  }
  if (m_sectionReleased && testSectionAnswerFails()) {
    Inspection result;
    result.error = QObject::tr("The plane cannot be found."); // as sectionCommand says it
    acceptInspection(result);
    return;
  }
  if (m_host.asynchronousCommands()) {
    std::vector<InspectionShape> shapes;
    try {
      const std::shared_ptr<void> batch = m_host.itemShapeBatch(); // mitcad#679
      for (const Slot& slot : slotsOf(true)) {
        if (slot.def->type != InputDef::Type::Selection) { continue; }
        for (const SelectionItem& item : m_state.items(slot.key)) {
          const bool captured = std::any_of(shapes.begin(), shapes.end(), [&item](const InspectionShape& shape) {
            return shape.item == item;
          });
          if (!captured) { shapes.push_back({item, m_host.itemShape(item), {}, false}); }
        }
      }
    } catch (const std::exception& failure) {
      Inspection result;
      result.error = errorText(failure);
      acceptInspection(result);
      return;
    }
    const CommandState state = m_state;
    const auto inspect = m_def.inspect;
    const quint64 generation = m_generation;
    // The explode view shown, read here on the UI thread (mitcad#2328).
    const QJsonObject explode = m_host.shownExplode();
    m_asyncPending = true;
    showPanelMessage(tr("Computing inspection…"), NoticeLevel::Progress);
    m_presenter->setOkEnabled(false);
    const bool started = m_host.modelInspectionAsync(m_def.name, this,
        [state, inspect, shapes = std::move(shapes), explode](const Document& document) {
          const WorkerInspectionContext context(document, shapes, explode);
          return inspect(state, context);
        }, [this, generation](const Inspection& result, const CommandHost::AsyncResult& outcome) {
          if (!asyncPresenterAvailable()) { return; }
          m_asyncPending = false;
          if (m_cancelRequested) {
            finishAsyncCancel();
            return;
          }
          if (generation != m_generation) {
            schedulePreview();
            return;
          }
          if (outcome.cancelled) {
            showCancelledInspection();
          } else {
            Inspection shown = result;
            if (!outcome.error.isEmpty()) { shown.error = outcome.error; }
            acceptInspection(shown);
          }
          resumePendingCommit();
        });
    if (!started) {
      m_asyncPending = false;
      schedulePreview();
    }
    return;
  }
  Inspection result;
  try {
    result = m_def.inspect(m_state, m_host);
  } catch (const ComputationCancelled&) {
    // A check run as a model job (CommandHost::jobQuery: Interference,
    // mitcad#2577; Print Analysis) whose progress Cancel was pressed.
    showCancelledInspection();
    return;
  } catch (const std::exception& e) {
    result.error = errorText(e);
  }
  acceptInspection(result);
}

void CommandSession::showCancelledInspection() {
  if (m_done || !m_presenter) { return; }
  setInspectionWaits(QString());
  m_previewOk = true; // Close remains available after cancellation.
  m_failed = false;
  m_inspectionAsks = false;
  m_shownKey = QByteArrayLiteral("inspection");
  m_presenter->setResult(QString());
  showPanelMessage(tr("Inspection canceled; change an input to try again."), NoticeLevel::Information);
  m_presenter->setOkEnabled(true);
  m_host.viewer().setPreview(TopoDS_Shape());
  // No rows to choose any more (mitcad#5423); the emphasis went with the
  // preview.
  m_resultEmphasis.clear();
  m_resultMarks.clear();
  m_resultActions.clear();
  m_resultSubjects.clear();
  m_emphasizedResult.clear();
  m_chosenResults.clear();
  if (!m_chosenResult.isEmpty()) {
    m_chosenResult.clear();
    updateHighlights();
  }
  setPreviewHides({}); // what the preview drew elsewhere (mitcad#4533)
  setPreviewPose({});  // where a motion had the bodies (mitcad#7238)
  if (m_def.keepsSection) {
    m_host.showPrintAnalysis(QJsonObject());
  }
  keepDraggedSection(); // the section it was asked for stays (mitcad#7137)
  qDebug().noquote() << QStringLiteral("Inspect %1: cancelled").arg(m_def.name);
  // What the inputs offer may follow what was found before the cancel
  // (mitcad#7292: Manufacturing Check's limits).
  if (m_def.inspected && !m_committing && !m_finalizing && m_def.inspected(Inspection())) {
    m_presenter->refresh(m_state);
    if (!m_host.modelBusy()) {
      refreshRowNotes();
    }
  }
}

void CommandSession::setPreviewPose(const QJsonArray& placements) {
  if (placements == m_previewPose) {
    return;
  }
  m_previewPose = placements;
  m_host.showMotionPose(placements);
  if (!m_done) {
    updateHighlights(); // drawn on the bodies where they are now
  }
}

void CommandSession::setPreviewHides(const QStringList& occurrences, const QStringList& unhighlighted) {
  const bool changed = occurrences != m_previewHides || unhighlighted != m_previewUnhighlighted;
  m_previewHides = occurrences;
  m_previewUnhighlighted = unhighlighted;
  m_host.setOccurrencesHidden(occurrences);
  if (changed && !m_done) {
    updateHighlights(); // the picks on them go and come with them
  }
}

// Whether a row of an answer offers Make Parameter… (mitcad#4708).
static bool offersParameters(const Inspection& result) {
  const auto offers = [](const std::vector<Inspection::Value>& values) {
    return std::any_of(values.cbegin(), values.cend(),
                       [](const Inspection::Value& value) { return !value.parameter.isEmpty(); });
  };
  return offers(result.values) ||
         std::any_of(result.groups.cbegin(), result.groups.cend(),
                     [&offers](const Inspection::Group& group) { return offers(group.values); });
}

void CommandSession::acceptInspection(const Inspection& result) {
  if (m_done || !m_presenter) { return; }
  // Opened from another command's panel (mitcad#2769), Measure changes
  // nothing in the design: its rows offer no Make Parameter… (mitcad#4708).
  if (m_host.commandSetAside() && offersParameters(result)) {
    Inspection shown = result;
    for (Inspection::Value& value : shown.values) {
      value.parameter = QJsonObject();
    }
    for (Inspection::Group& group : shown.groups) {
      for (Inspection::Value& value : group.values) {
        value.parameter = QJsonObject();
      }
    }
    acceptInspection(shown);
    return;
  }
  // What the inspection waits for next is a hint, not a failure
  // (mitcad#2819: Build's next placement before its click).
  m_inspectionAsks = result.asks && !result.error.isEmpty();
  m_failed = !result.error.isEmpty() && !m_inspectionAsks;
  setInspectionWaits(result.error.isEmpty() ? result.waits : QString());
  m_presenter->setInspection(result);
  // The panel's notice before the answer (mitcad#2769: Measure over a
  // command set aside says which geometry it measures).
  QString message = result.error;
  if (!m_activationNotice.isEmpty()) {
    message = message.isEmpty() ? m_activationNotice : m_activationNotice + QLatin1Char('\n') + message;
  }
  // The answer's warnings (mitcad#3655) with the places they name.
  QStringList warned;
  if (result.error.isEmpty()) {
    for (const QString& warning : noticeMessages(QJsonObject{{QStringLiteral("notices"), result.notices}},
                                                 QStringLiteral("warning"))) {
      warned << modelMessage(warning);
    }
  }
  if (!warned.isEmpty()) {
    const QString warnings = warned.join(QLatin1Char('\n'));
    message = message.isEmpty() ? warnings : message + QLatin1Char('\n') + warnings;
  }
  showPanelMessage(message, m_failed           ? NoticeLevel::Error
                            : m_inspectionAsks ? NoticeLevel::Hint
                            : !warned.isEmpty() ? NoticeLevel::Warning
                                                : NoticeLevel::Information);
  // An error's own places too (mitcad#6892: the mount holes past the edge of
  // the face).
  if (!warned.isEmpty() || (m_failed && !result.notices.isEmpty())) {
    m_messagePlaces = noticePlaces(result.notices);
    if (m_messageHovered) {
      m_host.hoverNoticePlaces(QStringLiteral("panel"), m_messagePlaces, m_messageBodies);
    }
  }
  const auto style = result.red               ? OcctViewer::PreviewStyle::Interference
                   : result.measurementWire ? OcctViewer::PreviewStyle::MeasurementWire
                                            : OcctViewer::PreviewStyle::Add;
  if (!result.takesAway.isEmpty()) { // mitcad#7845
    m_host.viewer().setTakenAway(shapesLogged(result.takesAway, QStringLiteral("Preview takes away")));
  } else if (result.placed.empty()) {
    m_host.viewer().setPreview(result.shape, style);
  } else {
    // A component being placed, in its own look (mitcad#6717).
    std::vector<PlacedBody> placed = result.placed;
    resolvePlacedTextures(placed, m_host);
    m_host.viewer().setPlacedPreview(placed);
  }
  // The emphasis went with the preview (mitcad#5423); drawn again below.
  m_emphasizedResult.clear();
  // What the preview draws elsewhere, left out where it is now (mitcad#4533:
  // Mount Component's component); an inspection without it shows it again.
  // Never while OK commits or the panel closes: the model's change shows
  // the occurrence where the command put it.
  // So with the bodies a motion has elsewhere (Inspection::pose,
  // mitcad#7238).
  if (m_committing || m_finalizing) {
    setPreviewHides({});
    setPreviewPose({});
  } else {
    setPreviewHides(result.hides, result.unhighlighted);
    setPreviewPose(result.pose);
  }
  // Measure's axes and axis distance beside the main distance
  // (mitcad#1979); setPreview took the last ones away.
  if (!result.guide.IsNull()) {
    m_host.viewer().setPreviewGuide(result.guide);
  }
  // Continuity Analysis' edges by their classes (mitcad#2521); setPreview
  // took the last ones away.
  if (!result.coloredEdges.empty()) {
    m_host.viewer().setPreviewEdges(result.coloredEdges);
  }
  // Measure's readout over the view (mitcad#3551); setPreview took the
  // last one away. The row the pointer is over in the view is drawn so in
  // the panel.
  if (!result.readout.empty()) {
    const QPointer<CommandSession> self(this);
    MeasureReadoutActions actions;
    actions.hovered = [self](const QString& key) {
      if (self && self->m_presenter && !self->m_done) {
        self->m_presenter->setResultHighlighted(key);
      }
    };
    // A callout row's Make Parameter…, as its panel row's (mitcad#4708).
    actions.offersParameter = [self](const QString& key) {
      return self && !self->m_done && self->m_resultParameters.contains(key);
    };
    actions.makeParameter = [self](const QString& key) {
      if (self) {
        self->makeParameter(key);
      }
    };
    m_host.viewer().setMeasureReadout(result.readout, std::move(actions));
  }
  m_hoveredReadout.clear();
  // The rows that paint their places while the pointer is over them
  // (Inspection::Value::places, mitcad#1979): those of this answer. A row
  // hovered went with the rows the panel made again.
  if (!m_hoveredResult.isEmpty()) {
    hoverResult(m_hoveredResult, false);
  }
  m_resultPlaces.clear();
  for (const Inspection::Value& value : result.values) {
    if (!value.places.isEmpty()) {
      m_resultPlaces.insert(value.name, value.places);
    }
  }
  // The rows that offer Make Parameter… (mitcad#4708), only while nothing
  // waits set aside under this command: Measure opened from another
  // command's panel changes nothing in the design.
  m_resultParameters.clear();
  if (!m_host.commandSetAside()) {
    for (const Inspection::Value& value : result.values) {
      if (!value.parameter.isEmpty()) {
        m_resultParameters.insert(value.name, value.parameter);
      }
    }
    for (std::size_t g = 0; g < result.groups.size(); ++g) {
      for (const Inspection::Value& value : result.groups[g].values) {
        if (!value.parameter.isEmpty()) {
          m_resultParameters.insert(QStringLiteral("%1 %2").arg(g + 1).arg(value.name), value.parameter);
        }
      }
    }
  }
  for (std::size_t g = 0; g < result.groups.size(); ++g) {
    for (const Inspection::Value& value : result.groups[g].values) {
      if (!value.places.isEmpty()) {
        m_resultPlaces.insert(QStringLiteral("%1 %2").arg(g + 1).arg(value.name), value.places);
      }
    }
    // The group's own, painted while the pointer is over its header
    // (mitcad#3702: a chain's curves).
    if (!result.groups[g].places.isEmpty()) {
      m_resultPlaces.insert(QStringLiteral("group %1").arg(g + 1), result.groups[g].places);
    }
  }
  // The rows chosen by a click (mitcad#5423: Interference's pairs, their
  // overlaps and bodies) and the buttons under them; a row of the same key
  // stays chosen in the new answer.
  m_resultEmphasis.clear();
  m_resultMarks.clear();
  m_resultSubjects.clear();
  m_resultSets.clear();
  const auto choosable = [this](const QString& key, const Inspection::Value& value) {
    if (!value.commands.isEmpty()) {
      m_resultSubjects.insert(key, value.subject);
    }
    if (!value.emphasis.IsNull()) {
      m_resultEmphasis.insert(key, value.emphasis);
    }
    if (!value.marks.isEmpty()) {
      m_resultMarks.insert(key, value.marks);
    }
    if (!value.sets.isEmpty()) {
      m_resultSets.insert(key, {value.sets, value.setsTo});
      if (std::as_const(m_state).text(value.sets) != value.setsTo) {
        // The input has another value than the row stands for (mitcad#7238:
        // the position moved elsewhere with the slider): without anything
        // to draw or mark the row does not stay chosen below, and then it
        // is offered again.
        m_resultEmphasis.remove(key);
        m_resultMarks.remove(key);
        if (key == m_chosenResult) {
          qDebug().noquote() << QStringLiteral("Panel %1 result %2 unchosen: %3 changed")
                                    .arg(m_def.name, key, value.sets);
          m_chosenRowLeft = true;
        }
      }
    }
  };
  for (const Inspection::Value& value : result.values) {
    choosable(value.name, value);
  }
  for (std::size_t g = 0; g < result.groups.size(); ++g) {
    for (const Inspection::Value& value : result.groups[g].values) {
      choosable(QStringLiteral("%1 %2").arg(g + 1).arg(value.name), value);
    }
  }
  m_chosenResults.removeIf(
      [this](const QString& key) { return !m_resultEmphasis.contains(key) && !m_resultMarks.contains(key); });
  if (!m_chosenResults.contains(m_chosenResult)) {
    m_chosenResult = m_chosenResults.isEmpty() ? QString() : m_chosenResults.constLast();
  }
  // The rows that stand for another value can be chosen all the same
  // (mitcad#7238).
  const auto offerAgain = [this](const QString& key, const Inspection::Value& value) {
    if (!value.sets.isEmpty() && !value.emphasis.IsNull()) {
      m_resultEmphasis.insert(key, value.emphasis);
    }
    if (!value.sets.isEmpty() && !value.marks.isEmpty()) {
      m_resultMarks.insert(key, value.marks);
    }
  };
  for (const Inspection::Value& value : result.values) {
    offerAgain(value.name, value);
  }
  for (std::size_t g = 0; g < result.groups.size(); ++g) {
    for (const Inspection::Value& value : result.groups[g].values) {
      offerAgain(QStringLiteral("%1 %2").arg(g + 1).arg(value.name), value);
    }
  }
  if (std::exchange(m_chosenRowLeft, false)) {
    updateHighlights(); // its bodies are not marked any more
  }
  if (!m_chosenResult.isEmpty()) {
    m_presenter->setResultHighlighted(m_chosenResult);
    m_presenter->setResultsChosen(m_chosenResults);
  }
  m_resultActions = result.actions;
  updateResultEmphasis(true); // the new answer's shapes
  if (m_failed && m_sectionReleased && m_showsSection && result.section.isNull()) {
    // Where a drag ended, no plane (mitcad#7137): the panel says why, and
    // the section stays at the last one instead of the bodies whole.
    keepDraggedSection();
  } else {
    m_sectionReleased = false;
    m_showsSection = !result.section.isNull();
    if (m_sectionDrag && m_showsSection) {
      // Moved by a drag of the panel's handle (mitcad#3662).
      m_host.showDraggedSection(result.section);
    } else if (m_def.keepsSection || m_showsSection) {
      m_host.showSection(result.section);
    }
  }
  // Print Analysis' overhangs and thin walls (mitcad#620); an analysis
  // panel without them shows none while it is open.
  if (m_def.keepsSection || !result.printOverlay.isEmpty()) {
    m_host.showPrintAnalysis(result.printOverlay);
  }
  qDebug().noquote() << QStringLiteral("Inspect %1: %2")
                            .arg(m_def.name, m_failed           ? QStringLiteral("failed: ") + logname::text(result.error)
                                             : m_inspectionAsks ? QStringLiteral("asks: ") + logname::text(result.error)
                                                                : result.log);
  m_previewOk = true;
  m_shownKey = QByteArrayLiteral("inspection");
  // A finished measurement goes into the panel's history (mitcad#648).
  if (!m_failed && !result.record.picked.isEmpty()) {
    m_host.inspectionRecorded(m_def, m_state, result);
  }
  // Commands with their own model commands (mitcad#375): OK applies only
  // what the model would take.
  // A waiting one keeps OK off until its input is given (mitcad#2819), or
  // until what it waits for is made (mitcad#6519).
  const bool okEnabled = (!m_def.apply && !m_def.okNeedsAnswer) ||
                         (!m_failed && !m_inspectionAsks && m_inspectionWaits.isEmpty());
  m_presenter->setOkEnabled(okEnabled);
  if (m_inspectionAsks) {
    qDebug().noquote() << QStringLiteral("Inspect %1: OK %2 while it asks")
                              .arg(m_def.name, okEnabled ? QStringLiteral("on") : QStringLiteral("off"));
  } else if (!m_inspectionWaits.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Inspect %1: OK %2 while it waits: %3")
                              .arg(m_def.name, okEnabled ? QStringLiteral("on") : QStringLiteral("off"),
                                   m_inspectionWaits);
  }
  // Never while OK commits: what it applies is what was shown before.
  if (m_def.inspected && !m_committing && !m_finalizing && m_def.inspected(result)) {
    m_presenter->refresh(m_state);
    // What the rows offered now say (mitcad#7292: a limit's default).
    if (!m_host.modelBusy()) {
      refreshRowNotes();
    }
  }
  // Placeholders that follow the inputs and the answer (mitcad#7238:
  // Interference's From and To, the joint's limits).
  if (m_def.autoTextsFollowInputs && !m_committing && !m_finalizing) {
    refreshRowNotes();
  }
  // What the inspection points at (BUILD's auto-length target), and its
  // labelled points through previewMarkers (the junctions).
  m_previewHighlights = result.highlights;
  if (m_manipulators) {
    m_manipulators->setHint(result.viewHint); // over the view (mitcad#394)
  }
  m_shownReport = result.report;
  updateManipulators();
  updateCursorBox();
  updateHighlights();
  // The worked-out values an inspection's empty fields show (mitcad#7161:
  // Piping's depth), not while OK commits.
  if (m_def.autoTextsFollowInputs && !m_committing && !m_finalizing) {
    refreshRowNotes();
  }
  if (!m_failed && !result.laterQuery.isEmpty() && result.measured) {
    measureInspection(result);
  }
}

// The mark beside OK says what the inspection waits for, and an OK pressed
// meanwhile (applyCommand) goes on at the wait's end, in a turn of its own:
// a refusal shown then is OK's as well.
void CommandSession::setInspectionWaits(const QString& what) {
  if (what.isEmpty() && m_inspectionWaits.isEmpty()) {
    return;
  }
  m_inspectionWaits = what;
  if (m_presenter) {
    m_presenter->setBusy(what);
  }
  if (what.isEmpty()) {
    resumePendingCommit();
  }
}

void CommandSession::measureInspection(const Inspection& result) {
  const quint64 generation = m_generation;
  const quint64 measurement = ++m_measurements;
  Inspection shown = result;
  shown.laterQuery = QJsonObject();
  m_host.measureLater(result.laterQuery, this,
                      [this, generation, measurement, shown](const QJsonObject& answer, const QString& error) {
    if (m_done || !m_presenter || generation != m_generation || measurement != m_measurements) {
      return; // newer inputs measure again
    }
    if (!error.isEmpty()) {
      m_failed = true;
      m_presenter->setResult(QString());
      showPanelMessage(error, NoticeLevel::Error);
      m_presenter->setOkEnabled(!m_def.apply);
      qDebug().noquote() << QStringLiteral("Inspect %1: failed: %2").arg(m_def.name, logname::text(error));
      return;
    }
    Inspection measured = shown;
    measured.measured(answer, measured);
    m_presenter->setResult(measured.text);
    qDebug().noquote() << QStringLiteral("Inspect %1: %2").arg(m_def.name, measured.log);
  });
}

// The panel's preview, or an input it comes from, waits for the model to
// finish a job that is not the panel's own preview (mitcad#2118: a
// refinement, a visibility change): the busy mark beside OK and Cancel
// shows meanwhile, as while a preview computes (mitcad#1907), with what it
// waits for as its text. Its own preview computing already shows it.
void CommandSession::showWaitingMark() {
  if (!m_presenter || m_asyncPending || m_waitingMark) {
    return;
  }
  m_waitingMark = true;
  m_presenter->setBusy(tr("Waiting for the design to finish computing…"));
  qDebug().noquote() << QStringLiteral("Preview %1: waits for the model").arg(m_def.name);
}

// The wait has ended: the preview it held starts next (its own mark then,
// kept shown through BusyMark's grace).
void CommandSession::endWaitingMark() {
  if (!m_waitingMark) {
    return;
  }
  m_waitingMark = false;
  if (m_presenter && !m_asyncPending) {
    m_presenter->setBusy(QString());
  }
}

void CommandSession::runPreview(bool timed) {
  m_previewTimer.stop();
  m_previewPauses = false;
  if (m_agentHold.isActive()) {
    m_agentHold.start(); // the preview of an agent's change moves the panel's rows and buttons
  }
  if (m_done || !m_presenter || m_suspended) {
    return;
  }
  if (motionDeferred()) {
    return; // the drag's pause or its end asks again (mitcad#838)
  }
  // A grid's worked-out values read only the panel's values: on every
  // change, whatever the preview does.
  refreshGridPlaceholders();
  if (m_def.acceptPreview && m_host.modelBusy()) {
    // A panel whose own preview steps the model many times a second (Let It
    // Hang, mitcad#1952): the step in flight is waited for, its few
    // milliseconds; waiting for an idle model instead, the panel's change
    // met the next step each time.
    m_host.yieldModelJob();
  }
  // An application panel that reads nothing of the model gets its OK also
  // while a job computes it (CommandDef::okWhileBusy, mitcad#1121); OK then
  // waits for the job (commit).
  const bool readyWhileBusy = m_def.okWhileBusy && m_def.accept && !m_def.acceptPreview && !runsModelCommands() &&
                              !m_def.inspect && !m_def.sketchCommand;
  // The timer's preview also leaves the model to the calls that wait for
  // its idle point (inputAction: a click while the last preview computed):
  // a preview started ahead of them is of inputs about to change, and
  // while it computes they wait again (mitcad#2189: a double click's
  // second click, which cancelled the preview it came during, waited
  // behind the preview that cancel's completion scheduled next). Not when
  // called directly, as by OK (commitAsync), which needs it now.
  if ((m_host.modelBusy() || (timed && m_host.idleCallsWaiting())) && !readyWhileBusy) {
    dropLightPreview(); // the route under the pointer gives way (mitcad#1952)
    if (!m_previewWaiting) {
      m_previewWaiting = true;
      // What it waits for, in the log (mitcad#5649: a panel's first
      // preview that waited 0 ms, for a job or for the calls queued ahead).
      const QString job = m_host.modelJobName();
      qDebug().noquote() << QStringLiteral("Preview %1 waits for %2")
                                .arg(m_def.name,
                                     !m_host.modelBusy() ? QStringLiteral("the calls queued for the model's idle point")
                                     : job.isEmpty()     ? QStringLiteral("a job of the model")
                                                         : QStringLiteral("the model's job %1").arg(job));
      // Busy meanwhile, as while a preview computes (mitcad#2118).
      showWaitingMark();
      m_host.whenIdle(this, [this] {
        m_previewWaiting = false;
        endWaitingMark();
        schedulePreview(0);
      });
    }
    return;
  }
  // Picks applied at once (mitcad#3836: Project): nothing to preview, each
  // pick is in the sketch already; OK (Close) ends the command.
  if (m_def.appliesEachPick) {
    m_previewOk = true;
    m_failed = false;
    m_presenter->setOkEnabled(true);
    return;
  }
  if (m_def.inspect) {
    runInspection();
    return;
  }
  if (!evaluateUnanswered()) {
    m_presenter->setOkEnabled(false);
    m_host.whenIdle(this, [this] { schedulePreview(0); });
    return;
  }
  QString message;
  bool error = false;
  bool asks = false; // the build's message asks for a pick or a value
  Built built;
  const bool ready = previewReady(message, error);
  // The prompt of a selection input still to be picked, under the panel's
  // title where the command asks for it (CommandDef::pickPromptAbove,
  // mitcad#3467); gone once every input has its picks or a value needs
  // checking.
  const bool pickPrompt = m_def.pickPromptAbove && !ready && !error && !message.isEmpty();
  bool promptAbove = false;
  if (m_def.pickPromptAbove) {
    promptAbove = m_presenter->setPickPrompt(pickPrompt ? message : QString()) && pickPrompt;
  }
  // A value input that is empty or no value yet, as while it is typed
  // (mitcad#1860).
  const bool typing = !ready && error;
  // A row that waits for a pick leaves the others' preview (mitcad#1813):
  // the complete rows previewed, what the row needs said, OK waiting.
  std::optional<RowsLeftOut> partial;
  if (!ready && !error && !runsModelCommands() && !m_def.accept && !m_def.sketchCommand) {
    partial = rowsLeftOut();
    if (partial) {
      message.clear();
    }
  }
  if (ready && m_def.sketchCommand && m_appliedDepth >= 0) {
    // A sketch command's preview is applied to the sketch: the last one is
    // taken back before the next is built, so that the command reads the
    // sketch as it was before it, as OK's undo step and Cancel do
    // (mitcad#3146: Edit Text compared its Position with the anchor the
    // last preview had moved the text to). Asynchronously the preview runs
    // again when the undo has finished.
    if (m_host.asynchronousCommands()) {
      m_presenter->setOkEnabled(false);
      takeBackSketchPreview(true);
      return;
    }
    takeBackSketchPreview();
  }
  if (ready || partial) {
    built = buildDefinition(partial ? partial->state : m_state);
    if (isEditing() && built.previewMore && !built.more.isEmpty()) {
      // An edit changes its own feature, of one body (mitcad#3829): picks on
      // others would make features an edit does not add.
      built = Built::failure(tr("An edit changes the feature of one body: select edges and faces of that body only."),
                             built.input);
    }
    if (!built.edit.isEmpty()) {
      // The inputs ask for another feature's edit (P6).
      const QString field = built.editInput.section(QLatin1Char('.'), -1);
      qDebug().noquote() << QStringLiteral("%1 opened %2 for its %3")
                                .arg(m_def.name, m_host.featureName(built.edit), field);
      m_host.editInstead(built.edit, built.editInput);
      return;
    }
    if (!built.error.isEmpty()) {
      message = built.error;
      // What a command waits for next is a hint (mitcad#1713), and so is a
      // build's message about a shown selection row that has no picks yet
      // (mitcad#4890: a pick still to be made is no failure). A row with
      // picks of the wrong kind or body keeps its error.
      asks = builtAsks(m_def.inputs, partial ? partial->state : m_state, built);
      error = !asks;
      // What the inputs make no definition of, for UI tests.
      qDebug().noquote() << QStringLiteral("Preview %1: not built: %2").arg(m_def.name, logname::text(built.error));
    } else if (!partial && m_def.previewFocused) {
      // The value field with the keyboard previewed at its value
      // (mitcad#5096: a joint's Minimum), the preview alone: OK builds
      // again from the inputs.
      const QJsonObject shown = focusedPreview(built.def);
      if (shown != built.def) {
        built.def = shown;
        qDebug().noquote() << QStringLiteral("Preview %1: at the value of %2").arg(m_def.name, m_focusedValue);
      }
    }
  }
  // The name field follows what the inputs make (mitcad#6699), asked before
  // the preview takes the model.
  m_severalFeatures = !isEditing() && !built.more.isEmpty();
  refreshFeatureName(built.error.isEmpty() ? built.def : QJsonObject());
  if (!message.isEmpty()) {
    m_commitRequested = false;
    // The last good preview stays drawn while a value is typed, and in an
    // edit (mitcad#1860): the view moves nothing until the inputs make a
    // preview again.
    if (keepsDrawnPreview(typing)) {
      qDebug().noquote() << QStringLiteral("Preview %1: the last good preview kept").arg(m_def.name);
    } else {
      clearPreview();
    }
    m_shownKey.clear();
    m_previewOk = false;
    m_rowsLeftOut.clear();
    m_failed = error;
    // Not twice: the prompt shown under the title leaves the messages empty.
    showPanelMessage(promptAbove ? QString() : message, error ? NoticeLevel::Error : NoticeLevel::Hint);
    if (asks) {
      // The status line says the same (mitcad#1713: "Flex: select route."
      // beside a panel that asked for a click on a pipe's end).
      showPreviewHint(selectionHint(tr("%1: %2").arg(m_def.name, message)));
    }
    m_presenter->setOkEnabled(false);
    // No preview of these inputs: the Affected components list says why
    // in words, not that it is updating (mitcad#2118). An input still
    // needed is said by the message; a refusal of the inputs is the list's
    // failure too.
    m_presenter->setPreviewReport(
        error ? QJsonObject{{QStringLiteral("status"), QStringLiteral("error")},
                            {QStringLiteral("error"), message}}
              : QJsonObject{{QStringLiteral("status"), QStringLiteral("incomplete")}});
    if (runsModelCommands()) {
      // A model command's rows read the model, not a preview (mitcad#1059:
      // what the Material tool's bodies are made of, before a material is
      // chosen).
      refreshRowNotes();
    } else if (m_def.autoTextsFollowInputs) {
      // An application panel's placeholders that follow its inputs
      // (mitcad#2782).
      refreshRowNotes();
    } else if (m_def.accept) {
      // An application panel's Auto values from the model (mitcad#2792: a
      // CAM operation's Bottom back to plain Auto; mitcad#2813: its feeds
      // from the tool before anything is picked).
      refreshModelAutoValues();
    }
    updateHighlights();
    if (!typing) { // else the last good preview stays, with what is known of it
      tellPreviewSettled(m_shownKey, message);
    }
    return;
  }
  if (runsModelCommands() || m_def.accept) {
    // Nothing to show before it runs, unless the panel shows its own
    // preview (mitcad#1097), or why there is none.
    if (m_def.acceptPreview && !m_host.asynchronousCommands()) {
      const QString refused = m_def.acceptPreview(built.def);
      if (!refused.isEmpty()) {
        m_commitRequested = false;
        m_shownKey.clear();
        m_previewOk = false;
        m_failed = true;
        showPanelMessage(refused, NoticeLevel::Error);
        m_presenter->setOkEnabled(false);
        qDebug().noquote() << QStringLiteral("Preview %1: failed: %2").arg(m_def.name, logname::text(refused));
        updateHighlights();
        return;
      }
      qDebug().noquote() << QStringLiteral("Preview %1: ok").arg(m_def.name);
    }
    // The model commands' warnings (CommandDef::previewModelWarnings,
    // mitcad#5983), when they were previewed.
    QStringList modelWarnings;
    if (!m_def.acceptPreview && runsModelCommands() && m_def.previewModelCommands && !m_host.asynchronousCommands()) {
      // The model commands applied and taken back, what they make drawn
      // (mitcad#4606); a refusal in words, OK disabled.
      const QString refused = showModelCommandPreview(built);
      if (!refused.isEmpty()) {
        m_commitRequested = false;
        m_shownKey.clear();
        m_previewOk = false;
        m_failed = true;
        showPanelMessage(refused, NoticeLevel::Error);
        m_presenter->setOkEnabled(false);
        updateHighlights();
        return;
      }
      modelWarnings = m_modelPreviewWarnings;
    }
    m_shownKey = compactJson(built.def);
    m_previewOk = true;
    m_failed = false;
    // What OK keeps but cannot be used as it stands, said with OK enabled
    // (mitcad#2837); nothing otherwise. A previewed model command's
    // warnings (mitcad#5983) the same way, one a line.
    const QString warning =
        !modelWarnings.isEmpty() ? modelWarnings.join(QLatin1Char('\n'))
        : m_def.acceptPreview && m_def.acceptWarning && !m_host.asynchronousCommands() ? m_def.acceptWarning()
                                                                                       : QString();
    showPanelMessage(warning, warning.isEmpty() ? NoticeLevel::Hint : NoticeLevel::Warning);
    if (!warning.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Preview %1: warning: %2")
                                .arg(m_def.name, logname::text(QString(warning).replace(QLatin1Char('\n'), QStringLiteral("; "))));
    }
    m_presenter->setOkEnabled(true);
    // A model command's rows follow its inputs (mitcad#1059: what the
    // Material tool's bodies are made of now). Not an application panel's
    // (3D Print): its rows read the design, which its own jobs may be
    // computing (the export asserted "the document was read while a job
    // computes it"); only its Auto values that read the model while it is
    // idle (InputDef::autoFromModel, mitcad#2792: a CAM operation's Bottom),
    // or all of them where they read its own inputs only
    // (autoTextsFollowInputs, mitcad#2782).
    if (runsModelCommands() || m_def.autoTextsFollowInputs) {
      refreshRowNotes();
    } else {
      refreshModelAutoValues();
    }
    m_host.showHint(selectionHint(tr("%1: Enter to confirm, Esc to cancel.").arg(m_def.name)));
    updateHighlights();
    return;
  }
  if (m_def.sketchCommand) {
    if (m_host.asynchronousCommands()) {
      showSketchPreviewAsync(built);
    } else {
      showSketchPreview(built);
    }
    return;
  }

  // An edit previews as edit_feature: the feature is computed in its own
  // component, under its own uid, and the design policy sees that state
  // (mitcad#309); add_feature would put it in the active component.
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_feature")}, {QStringLiteral("def"), built.def}};
  if (m_def.previewedCommand) {
    command = built.def;
    command.insert(QStringLiteral("as_command"), true);
  } else if (isEditing()) {
    command = editPreviewCommand(built.def);
  } else if (m_def.addOptions) {
    // As OK sends it (mitcad#1632).
    m_def.addOptions(command, m_state);
  }
  if (!isEditing() && built.previewMore && !built.more.isEmpty()) {
    // Every feature of the batch, each after the one before (mitcad#3829).
    QJsonArray more;
    for (const QJsonObject& definition : built.more) {
      more.append(definition);
    }
    command.insert(QStringLiteral("more"), more);
  }
  // A direction flip asks for the model's suggestion too (mitcad#2216).
  observeToolDirection();
  addAutoOperation(command);
  if (showsCut(built.def.value(QStringLiteral("operation")).toString())) {
    // What it removes from each body, for the red (mitcad#6251): worked out
    // with the preview, off the window's thread.
    command.insert(QStringLiteral("removed_material"), true);
  }
  const QByteArray key = compactJson(command);
  const auto cached = m_cache.constFind(key);
  // The rows left out (mitcad#1813): when a row starts or stops waiting,
  // the same preview is shown again with its own message and OK (a failed
  // one says the same either way).
  const QString leftOut = partial ? partial->message : QString();
  const QString leftOutRows = partial ? partial->rows : QString();
  if (key == m_shownKey && !m_previewCancelled && cached != m_cache.cend() && (leftOut == m_rowsLeftOut || m_failed)) {
    // No-op input actions still marked the checklist stale. Restore its
    // metadata from the accepted result on this delayed preview turn.
    m_presenter->setPreviewReport(cached.value().report);
    m_presenter->setOkEnabled(m_previewOk);
    // An input only the note reads changes no definition (mitcad#562: a
    // pulley's catalogue belt lengths): the note again when it differs.
    const bool rowsChanged = m_previewOk && refreshRowNotes();
    if (m_previewOk && m_def.note && (rowsChanged || m_def.note(m_state, m_host) != m_shownNote)) {
      m_presenter->setMessage(okMessage(cached.value().report), okLevel(cached.value().report));
    }
    resumePendingCommit();
    // This turn stopped a refinement the preview shown had scheduled (a
    // release while its job ran, the release's preview turn after it):
    // schedule it again (mitcad#635, seen in mitcad#636's checks).
    if (m_previewOk) {
      scheduleRefinement();
    }
    followPreviewLooks();
    return; // already shown
  }
  m_previewCancelled = false;
  if (cached != m_cache.cend()) {
    acceptFeaturePreview(key, built, cached.value(), false, leftOut, leftOutRows);
    resumePendingCommit();
    return;
  }
  // The inputs the preview is computed from: a drag proxy's basis
  // (mitcad#636).
  // A provisional motion's, worked out now that the model is idle
  // (mitcad#838).
  std::optional<DragMotion> motion;
  if (m_def.dragMotion) {
    try {
      motion = m_def.dragMotion(m_state, m_host);
    } catch (const std::exception&) {
      motion.reset();
    }
  }
  const auto computedFrom = [requested = m_state, structure = m_structureGeneration, motion](Preview preview) {
    preview.state = requested;
    preview.structure = structure;
    preview.motion = motion;
    if (preview.motion && preview.motion->resolve) {
      // From what the model worked the motion out of (a Rotate's axis,
      // mitcad#838), so that a drag turns as the exact result does.
      preview.motion->of = preview.motion->resolve(preview.report.value(QStringLiteral("motion")).toObject());
      if (!preview.motion->of) {
        preview.motion.reset();
      }
    }
    return preview;
  };
  // An edit's first preview (mitcad#5492): its bodies meshed for display in
  // the final tier at once. Through the interactive tier's stand-ins the
  // view drew them twice, the stand-ins and then the refined bodies (on a
  // dense design 1 s each on the window's thread), and the final meshes
  // took the model about as long as the stand-ins'. Once a preview is
  // shown, the next ones (a value typed, a drag) keep the stand-ins, which
  // follow them quicker.
  const bool finalMeshes = isEditing() && !m_previewShown && !(m_manipulators && m_manipulators->isDragging());
  if (m_host.asynchronousPreviews()) {
    const quint64 generation = m_generation;
    const quint64 structure = m_structureGeneration;
    m_asyncPending = true;
    m_previewGaveWay = false;
    m_previewClock.start();
    // The panel's busy mark beside OK and Cancel, which changes no size,
    // instead of a message line that made the panel grow and shrink with
    // each preview (mitcad#1907, GitHub mitcad/Mitcad#361); the message
    // shown stays until the result replaces it. The log keeps its
    // "Computing preview started" line (the host's job).
    m_waitingMark = false; // the mark now says what computes
    m_facesAwaited = false; // this preview's takes the place of what was awaited
    m_presenter->setBusy(tr("Computing preview…"));
    // The Affected components list says it is updating only now
    // (mitcad#2118).
    m_presenter->setPreviewComputing(true);
    m_presenter->setOkEnabled(false);
    CommandHost::AsyncCompletion completion =
        [this, generation, structure, key, built, computedFrom, leftOut,
         leftOutRows](const CommandHost::AsyncResult& result) {
          m_previewClock.invalidate();
          if (!asyncPresenterAvailable()) { return; }
          m_asyncPending = false;
          // A newer preview that starts at once keeps the mark shown
          // (BusyMark's grace).
          m_presenter->setBusy(QString());
          m_presenter->setPreviewComputing(false);
          if (m_cancelRequested) {
            if (m_host.asynchronousCommands()) { finishAsyncCancel(); }
            else { cancel(); }
            return;
          }
          // Stopped for a click that is taken next (pickWaits): previewed
          // with it, once the picks pause. One that had just ended is shown.
          if (std::exchange(m_previewGaveWay, false) && result.cancelled) {
            schedulePreviewOnPause();
            m_presenter->setOkEnabled(true);
            resumePendingCommit();
            return;
          }
          if (generation != m_generation) {
            // Only numeric motion may present an older useful result.
            // Its report must not replace the latest operation, targets,
            // values or commit identity. Structural changes discard it.
            if (structure == m_structureGeneration && result.succeeded() &&
                result.answer.value(QStringLiteral("status")) == QStringLiteral("ok")) {
              // The model's suggestion only while it is followed (a flip's,
              // mitcad#2216, is not taken before its own preview).
              const QString asked = built.def.value(QStringLiteral("operation")).toString();
              const QString operation = m_autoOperation.active()
                  ? result.answer.value(QStringLiteral("auto_operation")).toObject()
                        .value(QStringLiteral("operation")).toString(asked)
                  : asked;
              // (One not drawn whole leaves the picture as it is, mitcad#8169.)
              if (!facesLeftOut(result.answer)) {
                showPreview(computedFrom(previewFromReport(result.answer)), operation);
                qDebug().noquote() << QStringLiteral("Preview %1: intermediate numeric result").arg(m_def.name);
              }
            }
            // A value that waits for the model (numericInputAction) is
            // taken first: its drain, queued for the idle model, previews
            // at once after it. A preview started here instead raced it
            // and, when the job ended first, computed the inputs before
            // the value again and kept the model busy, so the value waited
            // behind the very preview it dropped (mitcad#2189).
            if (m_pendingNumbers.isEmpty()) {
              schedulePreview(0);
            }
            return;
          }
          if (result.cancelled) {
            showCancelledPreview(key);
          } else {
            const QJsonObject report = result.error.isEmpty() ? result.answer
                : QJsonObject{{QStringLiteral("status"), QStringLiteral("error")},
                              {QStringLiteral("error"), result.error}};
            // A batch's failure names its body (mitcad#3829).
            acceptFeaturePreview(key, built, computedFrom(previewFromReport(namedBatchReport(report, built))), true,
                                 leftOut, leftOutRows);
          }
          resumePendingCommit();
        };
    const bool started = finalMeshes
                             ? m_host.modelFinalPreviewAsync(key, m_def.name, this, std::move(completion))
                             : m_host.modelPreviewAsync(key, m_def.name, this, std::move(completion));
    if (!started) {
      m_asyncPending = false;
      m_previewClock.invalidate();
      m_presenter->setBusy(QString());
      m_presenter->setPreviewComputing(false);
      schedulePreview();
    }
    return;
  }
  QJsonObject report;
  try {
    report = finalMeshes ? m_host.modelFinalPreview(key, m_def.name) : m_host.modelPreview(key, m_def.name);
  } catch (const ComputationCancelled&) {
    showCancelledPreview(key);
    return;
  } catch (const std::exception& failure) {
    report = {{QStringLiteral("status"), QStringLiteral("error")},
              {QStringLiteral("error"), errorText(failure)}};
  }
  acceptFeaturePreview(key, built, computedFrom(previewFromReport(namedBatchReport(report, built))), true, leftOut,
                       leftOutRows);
}

CommandSession::Preview CommandSession::previewFromReport(
    const QJsonObject& report, const std::function<std::shared_ptr<geometry::Shape>(const std::string&)>& shapeOf) {
  Preview preview;
  preview.report = report;
  if (preview.report.value(QStringLiteral("status")).toString() == QStringLiteral("ok")) {
    // The design as the view shows it, with the command's result, each body
    // where its occurrence places it (PreviewBodies.hpp, mitcad#266).
    const std::vector<BodyDisplay> displays = m_host.modelBodies();
    std::vector<ShownBody> shown;
    shown.reserve(displays.size());
    for (const BodyDisplay& display : displays) {
      QJsonArray rows;
      if (!display.placement.IsIdentity()) {
        const gp_Trsf trsf = display.placement.Transformation();
        for (int row = 1; row <= 3; ++row) {
          rows.append(QJsonArray{trsf.Value(row, 1), trsf.Value(row, 2), trsf.Value(row, 3), trsf.Value(row, 4)});
        }
      }
      shown.push_back({QString::fromStdString(display.uid), QString::fromStdString(display.occurrence), rows});
    }
    // The bodies drawn with the preview's shapes or placements, for their
    // clips while the view shows the bodies cut (mitcad#943), and what each
    // showed before.
    std::vector<PreviewClipTarget> clipTargets;
    QHash<QString, SectionedShape> before;
    // The face looks the preview gives the bodies it changes, logged as
    // the view logs the committed ones (`View face looks`, mitcad#5876).
    QStringList previewLooks;
    for (const PreviewBody& body : previewBodies(preview.report, shown)) {
      BodyDisplay display = body.shown >= 0 ? displays[static_cast<std::size_t>(body.shown)] : BodyDisplay();
      display.uid = body.uid.toStdString();
      display.occurrence = body.occurrence.toStdString();
      const bool anew = body.previewShape || body.placed;
      const QString key = previewBodyKey(display.uid, display.occurrence);
      if (anew) {
        if (body.shown >= 0) {
          before.insert(key, SectionedShape{display.shape, display.uncut, display.sectioned});
        }
        // Whole, as its clip at the marker cut it: clipped again below.
        if (display.sectioned && display.uncut) {
          display.shape = display.uncut;
        }
        display.sectioned = false;
        display.uncut = nullptr;
        display.caps = nullptr; // the clip at the marker's (mitcad#3086)
      }
      if (body.previewShape) {
        display.shape = shapeOf ? shapeOf(display.uid) : m_host.previewBodyShape(display.uid);
        // Its faces that keep the look of the body they came from
        // (mitcad#5759), on the new shape: as the result will show them.
        const QJsonArray faceAppearances = previewFaceAppearances(preview.report, body.uid);
        if (!faceAppearances.isEmpty() && display.shape) {
          display.faceLooks = previewFaceLooks(faceAppearances, *display.shape, displays, m_host);
          for (const BodyDisplay::FaceLook& look : display.faceLooks) {
            previewLooks << faceLookLog(display.uid, look);
          }
        }
      }
      if (body.placed) {
        display.placement = isIdentity(body.transform) ? TopLoc_Location() : TopLoc_Location(trsfOf(body.transform));
      }
      if (body.made) {
        display.style = BodyDisplay::Style::New;
      }
      if (anew && display.shape) {
        preview.previewed.insert(key);
        PreviewClipTarget target;
        target.key = key;
        target.uid = display.uid;
        target.preview = body.previewShape;
        target.placement = display.placement;
        clipTargets.push_back(std::move(target));
      }
      preview.bodies.push_back(std::move(display));
    }
    // When they change: `Preview face looks: F1.b0 wood_oak 6 textured`,
    // `none` once they are gone (not before the first).
    const QString looksLogged = previewLooks.isEmpty() ? QStringLiteral("none") : previewLooks.join(QStringLiteral(", "));
    if (looksLogged != m_loggedPreviewFaceLooks) {
      m_loggedPreviewFaceLooks = looksLogged;
      qDebug().noquote() << QStringLiteral("Preview face looks: %1").arg(looksLogged);
    }
    // The made bodies told apart (CommandDef::previewTone, mitcad#2691).
    if (m_def.previewTone) {
      const QString tones = assignPreviewTones(preview.bodies, m_def.previewTone).join(QStringLiteral(", "));
      if (tones != m_loggedPreviewTones) {
        m_loggedPreviewTones = tones;
        qDebug().noquote() << QStringLiteral("Preview %1 tones: %2").arg(m_def.name, tones);
      }
    }
    // Clipped from the model's preview, which is this one only without
    // `shapeOf` (a preview drawn again keeps its clips, redrawPreview).
    if (!shapeOf && !clipTargets.empty()) {
      startPreviewSection(preview, clipTargets, before);
    }
    // What it removes where the view shows it: a consumed tool's
    // occurrences, drawn as tool overlays while its input is active
    // (mitcad#561).
    for (const int index : removedShownBodies(preview.report, shown)) {
      preview.removed.push_back(displays[static_cast<std::size_t>(index)]);
    }
    preview.removedMaterial = removedMaterialOf(preview.report, displays);
    if (const auto tool = m_host.previewToolShape()) {
      preview.toolShape = tool;
      // In its feature's component: where that component's occurrences
      // place it (mitcad#636); unplaced from a model without the list.
      const QJsonValue instances = preview.report.value(QStringLiteral("tool_instances"));
      if (instances.isArray()) {
        for (const QJsonValue& value : instances.toArray()) {
          const QJsonObject instance = value.toObject();
          if (instance.value(QStringLiteral("visible")).toBool(true)) {
            const QJsonArray rows = instance.value(QStringLiteral("transform")).toArray();
            preview.toolPlacements.push_back(isIdentity(rows) ? gp_Trsf() : trsfOf(rows));
          }
        }
      } else {
        preview.toolPlacements.push_back(gp_Trsf());
      }
      // (A tool a cancel left without any mesh is drawn once it has one: the
      // view would mesh it here, on the UI thread, mitcad#7825.)
      if (drawsWithoutMeshing(*tool)) {
        preview.tool = placedTool(tool->occt(), preview.toolPlacements);
      }
      if (m_def.dragProxy) {
        // The tool's mesh, which its job made and nothing changes any more
        // (a stand-in, DisplayMeshes.hpp), copied now that the job is over:
        // a drag changes the copy (mitcad#636).
        preview.toolMesh = proxyMeshOf(tool->occt());
      }
    } else if (preview.report.contains(QStringLiteral("datum"))) {
      // A construction feature shows its plane, axis or point where the view
      // shows the finished datum: placed by the occurrence of the component
      // it is made in (mitcad#1029).
      preview.datum = placedDatum(preview.report.value(QStringLiteral("datum")).toObject(),
                                  m_host.datumPlacement(m_editUid));
      // As the view draws the finished one: the preview's `drawn`, fitted to
      // what it is made from or at its own display size (mitcad#1827); else
      // an edited plane's or axis's own display size when it has one
      // (mitcad#1748), else 100 mm (MainWindow::kDefaultDatumSize).
      double size = 100.0;
      if (!m_editUid.isEmpty()) {
        try {
          const double stored = m_host
                                    .queryObject({{QStringLiteral("query"), QStringLiteral("datum")},
                                                  {QStringLiteral("uid"), m_editUid}})
                                    .value(QStringLiteral("display_size"))
                                    .toDouble(0.0);
          if (stored > 0.0) {
            size = stored;
          }
        } catch (const std::exception&) {
          // Not at the marker now (rolled back for the edit): the default.
        }
      }
      preview.tool = drawnDatumShape(preview.datum, size);
    } else if (preview.report.contains(QStringLiteral("curve"))) {
      // An Intersection Curve's curve where the view draws the finished one
      // (MainWindow::showDatums): its polyline, in its component's
      // coordinates, placed by the occurrence of that component, as a
      // construction feature's datum is (mitcad#1496).
      // Curves apart (an Isoparametric Curve's, mitcad#2522) each drawn as
      // a polyline of its own, and counted in the logged text.
      const QJsonObject curve = preview.report.value(QStringLiteral("curve")).toObject();
      const QJsonArray points = curve.value(QStringLiteral("points")).toArray();
      const qsizetype runs = curve.value(QStringLiteral("polylines")).toArray().size();
      const gp_Trsf placement = m_host.datumPlacement(m_editUid);
      const TopoDS_Shape polyline = featureCurveShape(curve);
      if (!polyline.IsNull() && !points.isEmpty()) {
        preview.tool = polyline.Moved(TopLoc_Location(placement));
        const auto pointText = [&placement](const QJsonValue& value) {
          const gp_Pnt point = pointOf(value).Transformed(placement);
          QStringList parts;
          for (const double coordinate : {point.X(), point.Y(), point.Z()}) {
            // To the thousandth, never "-0.000".
            const double rounded = std::round(coordinate * 1000.0) / 1000.0;
            parts << QString::number(rounded == 0.0 ? 0.0 : rounded, 'f', 3);
          }
          return QStringLiteral("(%1)").arg(parts.join(QStringLiteral(", ")));
        };
        preview.curve = runs > 1 ? QStringLiteral("%1 point(s) in %2 curves from %3 to %4")
                                       .arg(points.size())
                                       .arg(runs)
                                       .arg(pointText(points.first()), pointText(points.last()))
                                 : QStringLiteral("%1 point(s) from %2 to %3")
                                       .arg(points.size())
                                       .arg(pointText(points.first()), pointText(points.last()));
      }
    }
  }
  return preview;
}

void CommandSession::startPreviewSection(Preview& preview, const std::vector<PreviewClipTarget>& targets,
                                         const QHash<QString, SectionedShape>& before) {
  // The callback finds the cut it belongs to once it is made.
  auto started = std::make_shared<std::weak_ptr<PreviewSection>>();
  preview.section = m_host.sectionPreview(targets, this, [this, started] { previewSectionReady(started->lock()); });
  if (!preview.section) {
    return; // the bodies whole
  }
  *started = preview.section;
  for (const PreviewClipTarget& target : targets) {
    const auto last = m_lastClips.constFind(target.key);
    const auto earlier = before.constFind(target.key);
    if (last != m_lastClips.cend()) {
      preview.section->meanwhile.insert(target.key, last.value());
    } else if (earlier != before.cend()) {
      preview.section->meanwhile.insert(target.key, earlier.value());
    }
  }
  // The clips of an older preview not ready yet were superseded by these:
  // such a preview is computed again when its inputs come back, not drawn
  // without its clips.
  for (auto entry = m_cache.begin(); entry != m_cache.end();) {
    const std::shared_ptr<PreviewSection>& cut = entry.value().section;
    if (cut && !cut->ready && cut != preview.section) {
      m_cacheOrder.removeAll(entry.key());
      entry = m_cache.erase(entry);
    } else {
      ++entry;
    }
  }
}

std::vector<BodyDisplay> CommandSession::sectionedBodies(const Preview& preview, bool& clipped) {
  clipped = false;
  const PreviewSection* cut = preview.section.get();
  if (cut == nullptr || preview.previewed.isEmpty() || cut->plane != m_host.sectionCutPlane()) {
    return preview.bodies; // whole, or cut at another plane since: as computed
  }
  std::vector<BodyDisplay> bodies;
  bodies.reserve(preview.bodies.size());
  for (const BodyDisplay& body : preview.bodies) {
    const QString key = previewBodyKey(body.uid, body.occurrence);
    if (!preview.previewed.contains(key) || !cut->keys.contains(key)) {
      bodies.push_back(body);
      continue;
    }
    SectionedShape shown;
    if (cut->ready) {
      shown = sectionedShape(body.shape, cut->uncut.value(key), cut->left.value(key));
      m_lastClips.insert(key, shown);
      clipped = true;
    } else {
      const auto meanwhile = cut->meanwhile.constFind(key);
      if (meanwhile == cut->meanwhile.cend()) {
        continue; // made by the preview: drawn once its clip is ready
      }
      shown = meanwhile.value();
    }
    BodyDisplay drawn = body;
    drawn.shape = shown.shape;
    drawn.uncut = shown.uncut;
    drawn.sectioned = shown.sectioned;
    drawn.caps = nullptr; // worked out as the caps are drawn (mitcad#3086)
    bodies.push_back(std::move(drawn));
  }
  return bodies;
}

bool CommandSession::sectionCovers(const Preview& preview) const {
  if (preview.previewed.isEmpty() || m_host.sectionCutPlane().isNull()) {
    return true;
  }
  const PreviewSection* cut = preview.section.get();
  if (cut == nullptr || cut->plane != m_host.sectionCutPlane()) {
    return false;
  }
  for (const QString& key : preview.previewed) {
    if (!cut->keys.contains(key)) {
      return false;
    }
  }
  return true;
}

void CommandSession::previewSectionReady(const std::shared_ptr<PreviewSection>& cut) {
  if (m_done || !cut || !m_previewOk || m_previewCancelled) {
    return;
  }
  const auto shown = m_cache.constFind(m_shownKey);
  if (shown == m_cache.cend() || shown.value().section != cut) {
    return; // another preview is shown now
  }
  showPreview(shown.value(), m_shownOperation);
}

void CommandSession::refreshHeadingSummaries() {
  if (!m_presenter || m_host.modelBusy()) {
    return; // read again with the row notes once the model is free
  }
  for (const InputDef& input : m_def.inputs) {
    if (!input.headingSummary) {
      continue;
    }
    // A folded section's line (mitcad#2691): what its inputs give, also
    // before anything is picked (the bed in use, the place columns).
    QString summary;
    try {
      summary = input.headingSummary(m_state, m_host);
    } catch (const std::exception&) {
      summary.clear();
    }
    const QString summaryKey = QStringLiteral("summary:") + input.id;
    if (!m_rowNotes.contains(summaryKey) || m_rowNotes.value(summaryKey) != summary) {
      m_rowNotes.insert(summaryKey, summary);
      m_presenter->setHeadingSummary(input.id, summary);
    }
  }
  if (m_def.tabStrip) {
    QStringList strip;
    try {
      strip = m_def.tabStrip(m_state, m_host);
    } catch (const std::exception&) {
      strip.clear();
    }
    m_presenter->setTabStrip(strip);
  }
}

void CommandSession::refreshGridPlaceholders() {
  if (!m_presenter) {
    return;
  }
  for (const InputDef& input : m_def.inputs) {
    if (input.type != InputDef::Type::List || !input.gridRows) {
      continue;
    }
    // A grid's empty fields (InputDef::gridRows): what each works out for
    // its row from the panel's own values, alone; the panel keeps a
    // placeholder it already shows.
    for (int i = 0; i < m_state.rows(input.id); ++i) {
      const CommandState row = m_state.row(input.id, i);
      for (const InputDef& child : input.children) {
        if (!child.autoText) {
          continue;
        }
        QString worked;
        try {
          worked = child.autoText(row, m_host);
        } catch (const std::exception&) {
          worked.clear();
        }
        m_presenter->setPlaceholder(CommandState::rowKey(input.id, i, child.id), worked);
      }
    }
  }
}

void CommandSession::refreshModelAutoValues() {
  if (!m_host.modelBusy()) {
    refreshRowNotes(true);
  }
}

void CommandSession::refreshRowPlaceholders(const InputDef& list) {
  if (!m_presenter) {
    return;
  }
  for (const InputDef& child : list.children) {
    if (!child.placeholderText) {
      continue;
    }
    for (int i = 0; i < m_state.rows(list.id); ++i) {
      QString text;
      try {
        text = child.placeholderText(m_state.row(list.id, i), m_host);
      } catch (const std::exception&) {
        text.clear();
      }
      // The panel keeps one it already shows; a row made again has none.
      m_presenter->setPlaceholder(CommandState::rowKey(list.id, i, child.id), text);
    }
  }
}

bool CommandSession::refreshRowNotes(bool modelAutoOnly) {
  refreshHeadingSummaries();
  bool changed = false;
  for (const InputDef& input : m_def.inputs) {
    if (input.type == InputDef::Type::List) {
      refreshRowPlaceholders(input);
    }
    if (modelAutoOnly && !input.autoFromModel) {
      continue;
    }
    if (input.placeholderText) {
      // The same as it is, without "Auto" (mitcad#6728).
      QString text;
      try {
        text = input.placeholderText(m_state, m_host);
      } catch (const std::exception&) {
        text.clear();
      }
      const QString textKey = QStringLiteral("placeholder:") + input.id;
      if (m_rowNotes.value(textKey) != text) {
        m_rowNotes.insert(textKey, text);
        if (m_presenter) {
          m_presenter->setPlaceholder(input.id, text);
        }
      }
    }
    if (input.autoText && input.placeholder.isEmpty()) {
      // An empty field's placeholder: what the model works out.
      QString worked;
      try {
        worked = input.autoText(m_state, m_host);
      } catch (const std::exception&) {
        worked.clear();
      }
      const QString placeholder = worked.isEmpty() ? tr("Auto") : tr("Auto (%1)").arg(worked);
      const QString autoKey = QStringLiteral("auto:") + input.id;
      if (m_rowNotes.value(autoKey) != placeholder) {
        m_rowNotes.insert(autoKey, placeholder);
        if (m_presenter) {
          m_presenter->setPlaceholder(input.id, placeholder);
        }
      }
      if (input.autoSource) {
        // Where that value comes from, as the field's tooltip (mitcad#2813).
        QString source;
        if (!worked.isEmpty()) {
          try {
            source = input.autoSource(m_state, m_host);
          } catch (const std::exception&) {
            source.clear();
          }
        }
        const QString sourceKey = QStringLiteral("source:") + input.id;
        if (m_rowNotes.value(sourceKey) != source) {
          m_rowNotes.insert(sourceKey, source);
          if (m_presenter) {
            m_presenter->setAutoSource(input.id, source);
          }
        }
      }
    }
    // A note with its fix that reads the model itself (mitcad#7221: a
    // thread that is not the model's): drawn again when what it says
    // changes while a field is typed in, as a row note is.
    const bool ownNote = input.type == InputDef::Type::Note && input.onNoteEdit && input.noteFor && input.autoFromModel;
    if (!input.rowNote && !ownNote) {
      continue;
    }
    QString text;
    if (!input.visible || input.visible(m_state)) {
      try {
        if (ownNote) {
          const InputNote note = input.noteFor(m_state);
          QStringList said{note.text, note.notice};
          if (!note.chart.isEmpty()) {
            said << chartLog(note.chart); // its curve may change under the same words (mitcad#8145)
          }
          text = (said + note.actions).join(QLatin1Char('\n')).trimmed();
        } else {
          text = input.rowNote(m_state, m_host);
        }
      } catch (const std::exception&) {
        text.clear();
      }
    }
    if (input.rowNoteTip) {
      // Also when the note stays the same: other bodies of the same material
      // (mitcad#7662).
      QString tip;
      if (!text.isEmpty()) {
        try {
          tip = input.rowNoteTip(m_state, m_host);
        } catch (const std::exception&) {
          tip.clear();
        }
      }
      const QString tipKey = QStringLiteral("tip:") + input.id;
      if (m_rowNotes.value(tipKey) != tip) {
        m_rowNotes.insert(tipKey, tip);
        if (m_presenter) {
          m_presenter->setNoteTip(input.id, tip);
        }
        qDebug().noquote() << QStringLiteral("Panel %1 %2 note tooltip: %3")
                                  .arg(m_def.name, input.id,
                                       tip.isEmpty() ? QStringLiteral("none")
                                                     : QString(tip).replace(QLatin1Char('\n'), QStringLiteral("; ")));
      }
    }
    if (m_rowNotes.value(input.id) == text) {
      continue;
    }
    m_rowNotes.insert(input.id, text);
    changed = true;
    if (m_presenter && !ownNote) {
      m_presenter->setValueHint(input.id, text);
    }
    if (!text.isEmpty()) {
      // As plain text: lines (or <br>) joined by "; ", no markup.
      static const QRegularExpression tags(QStringLiteral("<[^>]*>"));
      QString plain = text;
      plain.replace(QStringLiteral("<br>"), QStringLiteral("; ")).replace(QLatin1Char('\n'), QStringLiteral("; "));
      plain.remove(tags);
      plain.replace(QStringLiteral("&amp;"), QStringLiteral("&"))
          .replace(QStringLiteral("&lt;"), QStringLiteral("<"))
          .replace(QStringLiteral("&gt;"), QStringLiteral(">"))
          .replace(QStringLiteral("&quot;"), QStringLiteral("\""));
      qDebug().noquote() << QStringLiteral("Panel %1 %2 note: %3").arg(m_def.name, input.id, plain);
    }
  }
  // A note whose button fixes what a row note refuses (InputDef::onNoteEdit,
  // idea A1) reads what the model said for that row: shown again with it.
  if (changed && m_presenter &&
      std::any_of(m_def.inputs.begin(), m_def.inputs.end(), [](const InputDef& input) {
        return input.type == InputDef::Type::Note && input.onNoteEdit;
      })) {
    m_presenter->refresh(m_state);
  }
  return changed;
}

void CommandSession::showPanelMessage(const QString& message, NoticeLevel level) {
  // A message without a preview report names no places: those of the
  // preview shown before go (mitcad#1609), also from the view while the
  // pointer is over the message.
  if (!m_messagePlaces.isEmpty() || !m_messageBodies.empty()) {
    m_messagePlaces = QJsonArray();
    m_messageBodies.clear();
    if (m_messageHovered) {
      m_host.hoverNoticePlaces(QStringLiteral("panel"), QJsonArray(), std::vector<BodyDisplay>());
    }
  }
  if (m_presenter) {
    m_presenter->setMessage(message, level);
  }
}

void CommandSession::hoverNote(const QString& key, bool on, int line) {
  // Only the row or line the pointer is over now counts (mitcad#8087): what
  // waited for the model before is out of date.
  m_waitingNote.reset();
  if (on && m_done) {
    return;
  }
  // The note's callback may read the document (a feature's name, a bend
  // table), which a job has now: asked once it is idle, unless the pointer
  // left or the command ended by then, as a notice's places are (mitcad#1600).
  // Until then nothing is painted, nor what the row before painted.
  const bool waits = on && m_host.modelBusy();
  if (waits) {
    m_waitingNote = std::make_pair(key, line);
    qDebug().noquote() << QStringLiteral("Panel %1 note %2 waits for the model").arg(m_def.name, key);
    if (!m_noteHoverWaits) {
      m_noteHoverWaits = true;
      m_host.whenIdle(this, [this] {
        m_noteHoverWaits = false;
        const std::optional<std::pair<QString, int>> waited = std::exchange(m_waitingNote, std::nullopt);
        if (waited && !m_cancelRequested) {
          hoverNote(waited->first, true, waited->second);
        }
      });
    }
  }
  InputNote note;
  if (on && !waits) {
    if (const auto slot = slotOf(key); slot && slot->def->type == InputDef::Type::Note && slot->def->noteFor) {
      note = slot->def->noteFor(scopeOf(*slot));
      if (line >= 0) {
        note.places = QJsonArray();
        note.hover = note.lineHover.value(line);
      }
    }
  }
  const bool paints = !note.places.isEmpty() || !note.hover.isEmpty();
  if (!paints && m_hoveredNote.isEmpty()) {
    return; // nothing painted, nothing to take away
  }
  // For the UI tests: what the row paints, and when it stops.
  if (paints) {
    qDebug().noquote() << QStringLiteral("Panel %1 note %2 hovered: %3 places, %4 items")
                              .arg(m_def.name, key)
                              .arg(note.places.size())
                              .arg(note.hover.size());
  } else {
    qDebug().noquote() << QStringLiteral("Panel %1 note %2 left").arg(m_def.name, m_hoveredNote);
  }
  m_hoveredNote = paints ? key : QString();
  m_noteHighlights = note.hover;
  m_host.hoverNoticePlaces(QStringLiteral("panel note"), note.places, std::vector<BodyDisplay>());
  updateHighlights();
}

void CommandSession::hoverPick(const QString& key, int index) {
  const Selection& items = m_state.items(key);
  const bool on = !key.isEmpty() && index >= 0 && index < items.size();
  const SelectionItem item = on ? items.at(index) : SelectionItem();
  if ((on ? key : QString()) == m_hoveredPickKey && item == m_hoveredPick) {
    return;
  }
  m_hoveredPickKey = on ? key : QString();
  m_hoveredPick = item;
  updateHighlights();
}

Selection CommandSession::appliedPickHighlights() const {
  const InputDef* input = m_def.appliesEachPick ? m_def.primarySelection() : nullptr;
  if (input == nullptr || m_hoveredPickKey != input->id || !m_state.items(m_hoveredPickKey).contains(m_hoveredPick)) {
    return {};
  }
  const auto applied = std::find_if(m_appliedPicks.begin(), m_appliedPicks.end(),
                                    [this](const AppliedPick& each) { return each.item == m_hoveredPick; });
  if (applied == m_appliedPicks.end() || applied->sketch.isEmpty()) {
    return {};
  }
  // The ids its commands answered: made ("entities") or found there already
  // and used instead ("reused"); each once, in their order.
  QStringList curves;
  QStringList points;
  const QStringList fields = {QStringLiteral("entities"), QStringLiteral("reused")};
  for (const QJsonValue& answer : applied->answers) {
    for (const QString& field : fields) {
      for (const QJsonValue& value : answer.toObject().value(field).toArray()) {
        const QString id = value.toString();
        if (!id.startsWith(QLatin1Char('c')) && !id.startsWith(QLatin1Char('p'))) {
          continue; // a curve's or a point's id only
        }
        QStringList& ids = id.startsWith(QLatin1Char('c')) ? curves : points;
        if (!ids.contains(id)) {
          ids << id;
        }
      }
    }
  }
  // Points only where it made no curve (a vertex or a point projected): a
  // curve's end points go with the curve.
  const bool asCurves = !curves.isEmpty();
  const QString occurrence = m_host.profileOccurrence(applied->sketch);
  Selection items;
  for (const QString& id : asCurves ? curves : points) {
    items.append(SelectionItem{asCurves ? SelectKind::SketchCurve : SelectKind::SketchPoint, applied->sketch, id,
                               QString(), occurrence});
  }
  return items;
}

void CommandSession::hoverField(const QString& key, bool on) {
  // Another field's leaving after this one came changes nothing.
  const QString field = on ? key : (key == m_hoveredField ? QString() : m_hoveredField);
  if (field == m_hoveredField) {
    return;
  }
  m_hoveredField = field;
  updateHighlights();
}

void CommandSession::hoverChoice(const QString& key, const QString& value) {
  QJsonArray places;
  if (!value.isEmpty()) {
    if (const auto slot = slotOf(key);
        slot && slot->def->type == InputDef::Type::Choice && slot->def->choicePlaces) {
      places = slot->def->choicePlaces(scopeOf(*slot), value);
    }
  }
  const QString row = places.isEmpty() ? QString() : key + QLatin1Char('=') + value;
  if (row == m_hoveredChoice) {
    return;
  }
  // For the UI tests: what the row paints, and when it stops.
  if (row.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 choice %2 left").arg(m_def.name, m_hoveredChoice);
  } else {
    qDebug().noquote()
        << QStringLiteral("Panel %1 choice %2 hovered: %3 places").arg(m_def.name, row).arg(places.size());
  }
  m_hoveredChoice = row;
  // The panel's own source: the places go with the command (mitcad#1327).
  m_host.hoverNoticePlaces(QStringLiteral("panel"), places, std::vector<BodyDisplay>());
}

void CommandSession::makeParameter(const QString& key) {
  const auto found = m_resultParameters.constFind(key);
  if (m_done || found == m_resultParameters.constEnd() || m_host.commandSetAside()) {
    return;
  }
  QJsonObject definition = found.value();
  // Picks the active component's timeline cannot read (mitcad#4787: a
  // parent's or a sibling's while a sub-component is active): the reason,
  // no feature.
  if (const QString refused = definition.take(QStringLiteral("refused")).toString(); !refused.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Make Parameter: refused: %1").arg(logname::text(refused));
    m_host.showHint(refused);
    return;
  }
  const QString base = definition.take(QStringLiteral("name")).toString();
  const QString measured = definition.take(QStringLiteral("measured")).toString();
  if (base.isEmpty() || measured.isEmpty()) {
    return;
  }
  // The first free name of the value's kind: total_length1, distance1, …
  QSet<QString> taken;
  for (const QJsonValue& parameter : m_host.query({{QStringLiteral("query"), QStringLiteral("parameters")}}).toArray()) {
    taken.insert(parameter.toObject().value(QStringLiteral("name")).toString());
  }
  // Tables share the parameters' names.
  try {
    const QJsonObject help = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("formula_help")}});
    for (const SuggestedTable& table : suggestedTables(help.value(QStringLiteral("tables")).toArray())) {
      taken.insert(table.name);
    }
  } catch (const std::exception&) {
    // The model says so when the parameter is added.
  }
  int number = 1;
  while (taken.contains(base + QString::number(number))) {
    ++number;
  }
  const QString proposed = base + QString::number(number);
  // A name that cannot be used is refused in the dialog, with its reason
  // (mitcad#6560). `name = value` as typed in a value field gives the name;
  // the value is always what Measure measured, kept up to date by the model.
  ParameterNameDialog dialog(QObject::tr("Make Parameter"), proposed, taken, QApplication::activeWindow());
  const bool accepted = execDialog(&dialog) == QDialog::Accepted;
  // Measure may have closed meanwhile.
  if (!accepted || m_done) {
    qDebug().noquote() << QStringLiteral("Make Parameter: cancelled");
    return;
  }
  const QString name = dialog.name();
  definition.insert(QStringLiteral("parameter"), QStringLiteral("%1 = %2").arg(name, measured));
  QJsonObject added;
  if (!m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("add_feature")},
                          {QStringLiteral("def"), definition}},
                         &added)) {
    qDebug().noquote() << QStringLiteral("Make Parameter: %1 refused").arg(name);
    return;
  }
  qDebug().noquote() << QStringLiteral("Make Parameter: %1 = %2 added as %3")
                            .arg(name, measured, added.value(QStringLiteral("uid")).toString());
  // The timeline and the parameters show it; Measure stays open.
  m_host.refreshScene();
}

void CommandSession::hoverResult(const QString& key, bool on) {
  // Its line or callout row in Measure's readout drawn hovered too
  // (mitcad#3551); another row's leaving after this one came changes
  // nothing.
  if (on && key != m_hoveredReadout) {
    m_hoveredReadout = key;
    m_host.viewer().setMeasureReadoutHovered(key);
  } else if (!on && key == m_hoveredReadout) {
    m_hoveredReadout.clear();
    m_host.viewer().setMeasureReadoutHovered(QString());
  }
  const QJsonArray places = on ? m_resultPlaces.value(key) : QJsonArray();
  // A row whose part of the preview is drawn stronger (mitcad#5423).
  const bool emphasis = on && m_resultEmphasis.contains(key);
  const QString row = places.isEmpty() && !emphasis ? QString() : key;
  if (row == m_hoveredResult || (!on && key != m_hoveredResult)) {
    return; // nothing new, or another row's leaving after this one came
  }
  // For the UI tests: what the row paints, and when it stops.
  if (row.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 result %2 left").arg(m_def.name, m_hoveredResult);
  } else {
    qDebug().noquote() << QStringLiteral("Panel %1 result %2 hovered: %3 places%4")
                              .arg(m_def.name, row)
                              .arg(places.size())
                              .arg(emphasis ? QStringLiteral(", its emphasis") : QString());
  }
  const bool painted = !m_resultPlaces.value(m_hoveredResult).isEmpty() || !places.isEmpty();
  m_hoveredResult = row;
  // The panel's own source: the places go with the command (mitcad#1327).
  if (painted) {
    m_host.hoverNoticePlaces(QStringLiteral("panel"), places, std::vector<BodyDisplay>());
  }
  updateResultEmphasis();
}

void CommandSession::updateResultEmphasis(bool again) {
  if (m_done) {
    return;
  }
  // The hovered row's, else the chosen row's.
  const QString row = m_resultEmphasis.contains(m_hoveredResult)  ? m_hoveredResult
                      : m_resultEmphasis.contains(m_chosenResult) ? m_chosenResult
                                                                  : QString();
  if (row == m_emphasizedResult && !again) {
    return;
  }
  if (row.isEmpty() && m_emphasizedResult.isEmpty() && again) {
    return; // nothing drawn, nothing to draw (setPreview took the last one away)
  }
  m_emphasizedResult = row;
  m_host.viewer().setPreviewEmphasis(row.isEmpty() ? TopoDS_Shape() : m_resultEmphasis.value(row));
  qDebug().noquote() << QStringLiteral("Panel %1 result emphasis: %2")
                            .arg(m_def.name, row.isEmpty() ? QStringLiteral("none") : row);
}

void CommandSession::chooseResult(const QString& key, bool beside) {
  if (m_done || (!m_resultEmphasis.contains(key) && !m_resultMarks.contains(key))) {
    return;
  }
  // A second click on the chosen row unchooses it; Ctrl or Shift adds the
  // row to those chosen, or takes it away (mitcad#7242).
  const bool unchosen = beside ? m_chosenResults.contains(key) : m_chosenResults == QStringList{key};
  if (!beside) {
    m_chosenResults.clear();
  }
  if (unchosen) {
    m_chosenResults.removeAll(key);
  } else {
    m_chosenResults.append(key);
  }
  m_chosenResult = m_chosenResults.isEmpty() ? QString() : m_chosenResults.constLast();
  if (unchosen) {
    qDebug().noquote() << QStringLiteral("Panel %1 result %2 unchosen").arg(m_def.name, key);
  } else {
    QStringList marked;
    for (const SelectionItem& item : m_resultMarks.value(key)) {
      marked << item.logDescription();
    }
    qDebug().noquote() << QStringLiteral("Panel %1 result %2 chosen: %3")
                              .arg(m_def.name, key,
                                   marked.isEmpty() ? QStringLiteral("nothing marked") : marked.join(QStringLiteral(", ")));
  }
  // The row drawn so in the panel, its part of the preview stronger, its
  // marks as the selection is; the inputs keep their picks.
  if (m_presenter) {
    m_presenter->setResultHighlighted(m_chosenResult);
    m_presenter->setResultsChosen(m_chosenResults);
  }
  updateResultEmphasis();
  updateHighlights();
  // The value the row stands for, as if typed (mitcad#7238): the inspection
  // it asks for shows it. Unchosen, the field is empty again.
  if (const auto set = m_resultSets.constFind(key); set != m_resultSets.cend()) {
    const auto [input, text] = set.value();
    choose(input, m_chosenResult.isEmpty() ? QString() : text);
  }
}

void CommandSession::runResultCommand(const Inspection::Action& action) {
  if (m_host.modelBusy()) {
    return;
  }
  // The design as it is before it changes: what the inspection showed
  // elsewhere goes, and is shown again by the next one.
  setPreviewPose({});
  QJsonObject answer;
  if (!m_host.runCommand(action.command, &answer)) {
    qDebug().noquote() << QStringLiteral("Panel %1 result action %2 refused").arg(m_def.name, action.label);
    previewAgain();
    return;
  }
  qDebug().noquote() << QStringLiteral("Panel %1 result action %2 done").arg(m_def.name, action.label);
  if (action.ran) {
    action.ran(m_host);
  }
  m_host.refreshScene();
  if (!answer.value(QStringLiteral("contact")).toObject().isEmpty()) {
    // A contact set of the design holds the motion there (mitcad#454).
    m_host.showWarning(tr("The motion stopped before this position: the design's contact sets hold it there."));
  }
  previewAgain();
}

void CommandSession::runRowCommand(const QString& id, const QStringList& keys) {
  if (m_done || m_committing || m_commitRequested || m_cancelRequested || !m_def.rowCommand ||
      m_host.commandSetAside()) {
    return;
  }
  QJsonArray rows;
  for (const QString& key : keys) {
    if (const auto subject = m_resultSubjects.constFind(key); subject != m_resultSubjects.constEnd()) {
      rows.append(*subject);
    }
  }
  if (rows.isEmpty()) {
    return;
  }
  // It may ask in a dialog, and the panel close meanwhile: nothing of the
  // session is used after that without a look whether it is there.
  const QPointer<CommandSession> self(this);
  const auto run = [self](const QJsonArray& commands, const QString& label) {
    return self && !self->m_done &&
           self->runOutsideRange(commands, label, false, nullptr,
                                 tr("%1 is computing: try again when it is done.").arg(self->m_def.name));
  };
  const auto rowCommand = m_def.rowCommand;
  const CommandState state = m_state;
  CommandHost& host = m_host;
  if (rowCommand(id, rows, state, host, run) && self && !self->m_done) {
    self->previewAgain();
  }
}

void CommandSession::runResultAction(int index) {
  if (m_done || m_committing || m_commitRequested || m_cancelRequested || index < 0 ||
      static_cast<std::size_t>(index) >= m_resultActions.size()) {
    return;
  }
  // Not an input: the answer stays as it is (no new check of minutes,
  // mitcad#2577), the visibility change outside the command's undo range.
  const Inspection::Action action = m_resultActions[static_cast<std::size_t>(index)];
  if (!action.command.isEmpty()) {
    runResultCommand(action); // mitcad#7238
    return;
  }
  if (!m_host.isolateFromCommand(action.isolates)) {
    qDebug().noquote() << QStringLiteral("Panel %1 result action %2: nothing to isolate").arg(m_def.name, action.label);
  }
}

void CommandSession::hoverMessage(bool on) {
  if (on == m_messageHovered && !on) {
    return;
  }
  if (on != m_messageHovered) {
    // For the UI tests (mitcad#1609): how many places it paints.
    qDebug().noquote() << (on ? QStringLiteral("Panel %1 message hovered: %2 places")
                                    .arg(m_def.name)
                                    .arg(m_messagePlaces.size())
                              : QStringLiteral("Panel %1 message left").arg(m_def.name));
  }
  m_messageHovered = on;
  m_host.hoverNoticePlaces(QStringLiteral("panel"), on ? m_messagePlaces : QJsonArray(),
                           on ? m_messageBodies : std::vector<BodyDisplay>());
  // A sketch command's blocking constraints in the hover's colour
  // (mitcad#1566).
  if (!m_sketchConflict.isEmpty()) {
    m_host.sketchConflict(m_sketchConflict, on);
  }
}

QString CommandSession::sketchProblem(const QString& error) {
  const sketch::ConflictText conflict = sketch::splitConflict(error);
  setSketchConflict(conflict.items);
  return conflict.message;
}

void CommandSession::setSketchConflict(const QStringList& items) {
  if (items == m_sketchConflict) {
    return;
  }
  m_sketchConflict = items;
  m_host.sketchConflict(items, m_messageHovered && !items.isEmpty());
}

QString CommandSession::okMessage(const QJsonObject& report) {
  // A feature that succeeds with a caveat says so (P9), not in red: its
  // warning notices in plain words (mitcad#1327: no topological names; the
  // places they name are painted while the pointer is over the message).
  // Then what is worth knowing of how it was built (mitcad#1106: a fillet
  // built 0.1 % smaller than asked), information unless there are warnings,
  // in plain words too (mitcad#6159).
  // Then what the panel points out while it is open (mitcad#1914: a
  // fillet's tangent chain that stops where other sharp edges meet), also
  // information: the user accepts it with OK, and nothing marks the
  // feature for it afterwards. The pointer over the message paints its
  // places (the edges left sharp).
  QStringList message = previewMessages(report);
  const bool warns = okLevel(report) == NoticeLevel::Warning;
  m_shownNote.clear();
  refreshRowNotes();
  if (m_missingProfiles > 0) {
    // What the edit left out of the feature (mitcad#1264).
    message.prepend(
        tr("%n profile(s) deleted from %1 left out.", nullptr, m_missingProfiles).arg(m_missingSketches));
  }
  if (m_def.note) {
    // The command's own note first (mitcad#472: a gear's derived values),
    // after the warnings when there are any: the panel's "Warning:" heads
    // its first line (mitcad#1713: "Warning: Length: 84.3 mm" read as if
    // the length were what was wrong).
    m_shownNote = m_def.note(m_state, m_host);
    if (!m_shownNote.isEmpty() && warns) {
      message.append(m_shownNote);
      qDebug().noquote() << QStringLiteral("Panel %1 note: %2").arg(m_def.name, m_shownNote);
    } else if (!m_shownNote.isEmpty()) {
      message.prepend(m_shownNote);
      qDebug().noquote() << QStringLiteral("Panel %1 note: %2").arg(m_def.name, m_shownNote);
    }
  }
  if (!m_activationNotice.isEmpty()) {
    // The component the command activated for its picks first
    // (mitcad#1634): where the feature goes.
    message.prepend(m_activationNotice);
  }
  return message.join(QLatin1Char('\n'));
}

void CommandSession::acceptFeaturePreview(const QByteArray& key, const Built& built,
                                         const Preview& preview, bool cache, const QString& leftOutMessage,
                                         const QString& leftOutRows) {
  if (m_done || !m_presenter) { return; }
  if (cache) {
    if (m_cacheOrder.size() >= kCachedPreviews) {
      m_cache.remove(m_cacheOrder.takeFirst());
    }
    m_cache.insert(key, preview);
    m_cacheOrder.append(key);
  }
  if (takeAutoOperation(preview.report)) {
    // The model chose another operation (mitcad#289): its preview instead.
    runPreview();
    return;
  }
  QJsonObject report = preview.report;
  if (m_def.previewReported && m_def.previewReported(report, m_state)) {
    // The command changed its inputs for what the preview found (mitcad#475:
    // a new cut's hidden targets unchecked): their preview instead.
    if (m_presenter) {
      m_presenter->refresh(m_state);
    }
    // Their handles too: toggles shown without a preview may come from
    // what this report told the command (mitcad#3745: Split Body's dots
    // of the pieces a preview only listed, which is never shown).
    updateManipulators();
    runPreview();
    return;
  }
  if (retryFlippedOperation(preview.report)) {
    // A flip failed with the user's operation: the model's other one is
    // tried, or theirs comes back when that fails too (mitcad#2216).
    return;
  }
  if (turnMissedOperation(preview.report)) {
    // Cut or Join chosen by hand misses: the other direction is tried, or
    // the user's comes back when that fails too (mitcad#2283).
    return;
  }
  if (takeBackRouted(preview.report)) {
    return; // the click's item cannot be used: the inputs as before it (mitcad#8068)
  }
  m_shownKey = key;
  endFacesAwaited();
  const QString status = preview.report.value(QStringLiteral("status")).toString();
  QString failure; // what the panel says of a preview that is none
  bool drawable = status == QStringLiteral("ok");
  bool kept = false; // the last good preview left drawn (mitcad#1860)
  const QJsonObject targets = preview.report.value(QStringLiteral("cut_targets")).toObject();
  if (!targets.isEmpty()) { drawable = drawable && targets.value(QStringLiteral("can_commit")).toBool(); }
  // A preview of the complete rows only (mitcad#1813) is drawn, but OK
  // waits for the rows it leaves out.
  m_previewOk = drawable && leftOutMessage.isEmpty();
  m_rowsLeftOut = drawable ? leftOutMessage : QString();
  m_failed = !drawable;
  if (drawable) {
    // No pick is gone (mitcad#1780).
    if (clearMissingPicks()) {
      m_presenter->refresh(m_state);
    }
    const QString operation = built.def.value(QStringLiteral("operation")).toString();
    // The feature is right, only its picture is not whole yet: what is drawn
    // stays, without a warning, until the refinement has drawn the rest or
    // given it up (mitcad#8169).
    QJsonObject told = preview.report;
    if (m_previewOk && facesLeftOut(preview.report) && previewRefinable()) {
      m_shownOperation = operation;
      dropFacesLeftOut(told, {});
      awaitFaces();
    } else {
      showPreview(preview, operation);
    }
    scheduleRefinement();
    // A feature that succeeds with a caveat says so (P9), not in red.
    const QStringList warnings = preview.report.value(QStringLiteral("warnings")).toVariant().toStringList();
    if (leftOutMessage.isEmpty()) {
      m_presenter->setMessage(okMessage(told), okLevel(told));
      showPreviewHint(selectionHint(tr("%1: Enter to confirm, Esc to cancel.").arg(m_def.name)));
    } else {
      // What the rows left out need, as without the preview (mitcad#1813).
      showPanelMessage(leftOutMessage, NoticeLevel::Hint);
    }
    // (Then its infos, mitcad#1106, and its remarks, mitcad#1914. The log
    // keeps the model's own text, with its names.)
    const QStringList infos = preview.report.value(QStringLiteral("infos")).toVariant().toStringList();
    const QStringList remarks = preview.report.value(QStringLiteral("remarks")).toVariant().toStringList();
    // A preview of the complete rows only names the rows it leaves out and
    // what the panel says they need (mitcad#1813), for UI tests.
    const QString without =
        leftOutMessage.isEmpty()
            ? QString()
            : QStringLiteral(" without its incomplete rows (%1: %2)").arg(leftOutRows, leftOutMessage);
    qDebug().noquote() << QStringLiteral("Preview %1%2: ok%3%4%5")
                              .arg(m_def.name, without,
                                   warnings.isEmpty() ? QString()
                                                      : QStringLiteral(", warning: ") + logname::text(warnings.join(QStringLiteral("; "))),
                                   infos.isEmpty() ? QString()
                                                   : QStringLiteral(", info: ") + infos.join(QStringLiteral("; ")),
                                   remarks.isEmpty() ? QString()
                                                     : QStringLiteral(", remark: ") + remarks.join(QStringLiteral("; ")));
    // The occurrences it shows elsewhere (mitcad#55), for UI tests.
    QStringList moved;
    for (const QJsonValue& value : preview.report.value(QStringLiteral("placements")).toArray()) {
      moved << value.toObject().value(QStringLiteral("path")).toString();
    }
    if (!moved.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Preview %1 moves %2").arg(m_def.name, moved.join(QStringLiteral(", ")));
    }
    // A pattern's elements, the original's included (mitcad#1446), for UI
    // tests.
    const QJsonArray elements = preview.report.value(QStringLiteral("elements")).toArray();
    if (!elements.isEmpty()) {
      qDebug().noquote() << QStringLiteral("Preview %1 elements: %2").arg(m_def.name).arg(elements.size());
    }
  } else {
    // An edit's failed preview leaves the last good one that places
    // occurrences drawn (mitcad#1860).
    const bool keptGood = keepsDrawnPreview(false);
    kept = keptGood;
    if (!kept) {
      clearPreview();
      if (isEditing() && status == QStringLiteral("error") && preview.report.contains(QStringLiteral("placements"))) {
        // None drawn yet (the edited feature fails as the design has it):
        // the occurrences where the failed state places them, the joints
        // after it holding, not the rolled-back assembly drawn apart. It
        // stays drawn as the last good one would.
        QJsonObject placed = preview.report;
        placed.insert(QStringLiteral("status"), QStringLiteral("ok"));
        showPreview(previewFromReport(placed), QString());
        qDebug().noquote() << QStringLiteral("Preview %1: the failed state's placements drawn").arg(m_def.name);
        kept = true;
      }
    }
    const QString problem = preview.report.value(QStringLiteral("error")).toString();
    // In plain words where the model gave its notice (mitcad#1327); the
    // log keeps the model's own text.
    const QStringList shown = noticeMessages(preview.report, QStringLiteral("error"));
    // Without a notice, still only what a person reads (mitcad#1612).
    const QString said = shown.isEmpty() ? userText(problem) : shown.join(QLatin1Char('\n'));
    failure = said;
    // A pick the error names that is gone from the model (mitcad#1780):
    // the message names its input first ("A face of Faces is gone: pick
    // it again"), its chip and list mark it. That reads the model, so
    // while a job computes it the message follows once it is idle.
    const auto showGone = [this, said](const QJsonObject& failed) {
      const QString gone = markMissingPicks(failed);
      m_presenter->setMessage(gone.isEmpty() ? said : gone + QLatin1Char('\n') + said, NoticeLevel::Error);
    };
    if (!m_host.modelBusy()) {
      showGone(preview.report);
    } else {
      m_presenter->setMessage(said, NoticeLevel::Error);
      m_host.whenIdle(this, [this, showGone, key, failed = preview.report] {
        if (!m_done && m_presenter && m_failed && m_shownKey == key) {
          showGone(failed);
        }
      });
    }
    qDebug().noquote() << QStringLiteral("Preview %1: failed: %2").arg(m_def.name, logname::text(problem));
    if (keptGood) {
      qDebug().noquote() << QStringLiteral("Preview %1: the last good preview kept").arg(m_def.name);
    }
  }
  // The places the message's notices name, and the bodies they are on
  // (mitcad#1327): painted while the pointer is over the message.
  m_messagePlaces = noticePlaces(preview.report.value(QStringLiteral("notices")).toArray());
  m_messageBodies = drawable ? preview.bodies : std::vector<BodyDisplay>();
  // The picks its errors and warnings are about, marked in their lists
  // (mitcad#5895: which of 19 profiles a found-again warning is about).
  markNoticedPicks(preview.report);
  if (m_messageHovered) {
    m_host.hoverNoticePlaces(QStringLiteral("panel"), m_messagePlaces, m_messageBodies);
  }
  // Failed cuts still expose their candidates so a cleared or unavailable
  // target list can be corrected without restarting the command.
  m_presenter->setPreviewReport(report);
  m_presenter->setOkEnabled(m_previewOk);
  updateHighlights();
  // Toggles follow the shown preview (a pattern's instances, P9), the one
  // kept too.
  const QJsonObject shown = drawable ? preview.report : kept ? m_shownReport : QJsonObject();
  if (shown != m_shownReport) {
    m_shownReport = shown;
    updateManipulators();
  }
  tellPreviewSettled(m_shownKey, failure);
}

void CommandSession::tellPreviewSettled(const QByteArray& key, const QString& failure) {
  if (!m_def.previewSettled) {
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this, key, failure] {
      if (!m_done && m_presenter && m_shownKey == key) {
        tellPreviewSettled(key, failure);
      }
    });
    return;
  }
  const int rows = m_state.rowsRevision();
  if (m_def.previewSettled(m_state, m_host, failure)) {
    if (!rowsEdited(rows, false)) { // else another row's inputs are shown already
      m_presenter->refresh(m_state);
    }
    updateManipulators(); // the view's zones too
    followPreviewLooks();
  }
}

void CommandSession::followPreviewLooks() {
  if (!m_def.previewLooks || m_shownKey.isEmpty() || m_previewHidden || !m_drawnPreview ||
      m_def.previewLooks(m_state).name == m_shownLooks) {
    return;
  }
  const auto cached = m_cache.constFind(m_shownKey);
  if (cached != m_cache.cend() &&
      cached.value().report.value(QStringLiteral("status")).toString() == QStringLiteral("ok")) {
    const Preview preview = cached.value();
    const QString operation = m_shownOperation;
    showPreview(preview, operation);
  }
}

void CommandSession::applyPreviewLooks(std::vector<BodyDisplay>& bodies) {
  if (!m_def.previewLooks) {
    return;
  }
  const CommandDef::PreviewLooks looks = m_def.previewLooks(m_state);
  if (looks.of) {
    for (const CommandDef::PreviewBeside& hidden : looks.beside) {
      const std::string uid = hidden.uid.toStdString();
      const std::string occurrence = hidden.occurrence.toStdString();
      const bool drawn = std::any_of(bodies.begin(), bodies.end(), [&](const BodyDisplay& body) {
        return body.uid == uid && body.occurrence == occurrence;
      });
      if (drawn || !hidden.shape) {
        continue;
      }
      BodyDisplay body;
      body.uid = uid;
      body.occurrence = occurrence;
      body.shape = hidden.shape;
      body.placement = TopLoc_Location(hidden.at);
      bodies.push_back(std::move(body));
    }
    std::vector<BodyDisplay> shown;
    shown.reserve(bodies.size());
    for (BodyDisplay& body : bodies) {
      const CommandDef::PreviewLook look =
          looks.of(QString::fromStdString(body.uid), body.style == BodyDisplay::Style::New);
      if (look == CommandDef::PreviewLook::Hidden) {
        continue;
      }
      body.transparent = body.transparent || look == CommandDef::PreviewLook::SeeThrough;
      shown.push_back(std::move(body));
    }
    bodies = std::move(shown);
  }
  if (looks.name != m_shownLooks) {
    m_shownLooks = looks.name;
    qDebug().noquote() << QStringLiteral("Preview %1 shows: %2").arg(m_def.name, looks.name);
  }
}

void CommandSession::showPreview(const Preview& preview, const QString& operation) {
  if (m_facesAwaited) {
    return; // the refinement draws it whole
  }
  m_previewShown = true; // the next previews through stand-ins (mitcad#5492)
  // While Ctrl hides the preview it is kept, not drawn, and drawn once Ctrl
  // is released (mitcad#1421, CommandSessionHold.cpp).
  m_drawnPreview = DrawnPreview{preview, operation};
  m_previewOrigins.clear(); // worked out again for this preview's shapes (mitcad#1464)
  m_shownOperation = operation;
  if (m_previewHidden) {
    return;
  }
  OcctViewer& viewer = m_host.viewer();
  const InputDef* active = activeInput();
  m_toolOverlaysShown = active != nullptr && active->toolOverlays;
  // Cut at the view's plane with their clips, or until they are ready as
  // before (mitcad#943).
  bool clipped = false;
  std::vector<BodyDisplay> bodies = sectionedBodies(preview, clipped);
  applyPreviewLooks(bodies);
  for (BodyDisplay& overlay : toolOverlays(preview, operation)) {
    bodies.push_back(std::move(overlay));
  }
  // The first preview after the panel's Animate: its pose back, which
  // View › Turntable turns through (mitcad#3568).
  const bool poseBack = std::exchange(m_previewAfterPlayback, false);
  viewer.setBodies(bodies, poseBack ? OcctViewer::BodiesUpdate::PlaybackPose : OcctViewer::BodiesUpdate::Design);
  m_host.showSectionCapsOf(bodies, clipped);
  if (timingLogged()) {
    qDebug().noquote() << QStringLiteral("Preview installed: %1, dragging=%2")
        .arg(m_def.name).arg(m_manipulators && m_manipulators->isDragging());
  }
  logPreviewBodies(bodies);
  // Where the tool is drawn (its box's middle in the design), for UI tests:
  // placed where its component's occurrences put it (mitcad#636).
  QString toolAt = QStringLiteral("none");
  if (!preview.tool.IsNull() && !preview.report.contains(QStringLiteral("datum")) && preview.curve.isEmpty()) {
    Bnd_Box box;
    BRepBndLib::Add(preview.tool, box);
    if (!box.IsVoid()) {
      const gp_XYZ middle = (box.CornerMin().XYZ() + box.CornerMax().XYZ()) / 2.0;
      const auto coordinate = [](double value) {
        return QString::number(std::abs(value) < 1e-6 ? 0.0 : value, 'f', 3);
      };
      toolAt = QStringLiteral("%1,%2,%3").arg(coordinate(middle.X()), coordinate(middle.Y()), coordinate(middle.Z()));
      if (m_clearAfterPick) {
        // The part just placed, clear of the floating panels (mitcad#656).
        m_clearAfterPick = false;
        m_clearedOnce = true;
        if (m_host.viewer().bringClearOfPanels(box)) {
          // The picks' places again where the view put them once it rests.
          auto connection = std::make_shared<QMetaObject::Connection>();
          *connection = connect(&m_host.viewer(), &OcctViewer::cameraRested, this, [this, connection] {
            disconnect(*connection);
            if (const InputDef* current = activeInput(); current != nullptr && !m_done) {
              showActiveKinds(current);
            }
          });
        }
      }
    }
  }
  if (toolAt != m_loggedPreviewTool) {
    m_loggedPreviewTool = toolAt;
    qDebug().noquote() << QStringLiteral("Preview tool at %1").arg(toolAt);
  }
  // A construction feature's datum where it is drawn, in the design, for UI
  // tests (mitcad#1029): placed by its component's occurrence, as the
  // finished datum (the Construct commands' "Added …; in the design: …").
  const QString datumAt = preview.datum.isEmpty() ? QStringLiteral("none") : datumText(preview.datum);
  if (datumAt != m_loggedPreviewDatum) {
    m_loggedPreviewDatum = datumAt;
    qDebug().noquote() << QStringLiteral("Preview datum in the design: %1").arg(datumAt);
  }
  // An Intersection Curve's curve, for UI tests (mitcad#1496).
  logPreviewCurve(preview.curve.isEmpty() ? QStringLiteral("none") : preview.curve);
  // A split's or trim's extended tool (mitcad#712) shows see-through orange
  // over the result, where the cut runs; logged with its box for UI tests.
  QString extended = QStringLiteral("none");
  if (m_def.extendedToolPreview && !preview.tool.IsNull()) {
    Bnd_Box box;
    BRepBndLib::Add(preview.tool, box);
    if (!box.IsVoid()) {
      const auto coordinate = [](double value) {
        return QString::number(std::abs(value) < 1e-6 ? 0.0 : value, 'f', 1);
      };
      const gp_Pnt low = box.CornerMin();
      const gp_Pnt high = box.CornerMax();
      extended = QStringLiteral("%1,%2,%3 to %4,%5,%6")
                     .arg(coordinate(low.X()), coordinate(low.Y()), coordinate(low.Z()), coordinate(high.X()),
                          coordinate(high.Y()), coordinate(high.Z()));
    }
  }
  if (m_def.extendedToolPreview && extended != m_loggedExtendedTool) {
    m_loggedExtendedTool = extended;
    qDebug().noquote() << QStringLiteral("Preview extended tool: %1").arg(extended);
  }
  // New bodies show as see-through bodies; a tool that joins or intersects
  // shows over the result; a cut (a hole's always, CommandDef::cutPreview,
  // mitcad#1743) shows red what it removes, its tool as an outline
  // (mitcad#6251); so does a construction feature's datum.
  QString look;
  if (m_def.extendedToolPreview && !preview.tool.IsNull()) {
    viewer.setPreview(preview.tool, OcctViewer::PreviewStyle::ExtendedTool);
    look = QStringLiteral("extended tool");
  } else if (showsCut(operation)) {
    showCut(preview);
    look = QStringLiteral("cut");
  } else if (operation == QStringLiteral("new_body") || operation == QStringLiteral("new_component") ||
             operation == QStringLiteral("new_bodies") || operation == QStringLiteral("new_components")) {
    viewer.setPreview(TopoDS_Shape());
    look = QStringLiteral("new body");
  } else if (preview.report.contains(QStringLiteral("datum"))) {
    viewer.setPreview(preview.tool, OcctViewer::PreviewStyle::Datum);
    look = QStringLiteral("datum");
  } else if (!preview.curve.isEmpty()) {
    viewer.setPreview(preview.tool, OcctViewer::PreviewStyle::Curve);
    look = QStringLiteral("curve");
  } else {
    viewer.setPreview(preview.tool, OcctViewer::PreviewStyle::Add);
    look = QStringLiteral("add");
  }
  if (look != QStringLiteral("cut")) {
    clearCut();
  }
  // How the tool is drawn, for UI tests (mitcad#1743: a hole's as a
  // cut's): "none" without a tool.
  const QString toolLook = preview.tool.IsNull() ? QStringLiteral("none") : look;
  if (toolLook != m_loggedToolLook) {
    m_loggedToolLook = toolLook;
    qDebug().noquote() << QStringLiteral("Preview %1 tool drawn as: %2").arg(m_def.name, toolLook);
  }
  exactPreviewShown(preview, bodies);
  emit previewShown();
}

// The preview shown is drawn through stand-ins of the interactive tier
// (framework/DisplayMeshes, mitcad#635); once a drag has ended and no
// input changed for a moment, the bodies behind them are meshed in the
// final tier and drawn instead.
void CommandSession::scheduleRefinement() {
  // Not for a preview drawn without stand-ins (an edit's first one, meshed
  // in the final tier, mitcad#5492): the timer would only find nothing to
  // refine, and a UI test's sync waits for it meanwhile.
  if (!m_done && !(m_manipulators && m_manipulators->isDragging()) && previewRefinable()) {
    m_refineTimer.start();
  }
}

bool CommandSession::previewRefinable() const {
  const auto shown = m_cache.constFind(m_shownKey);
  if (shown == m_cache.cend()) {
    return false;
  }
  std::vector<std::shared_ptr<geometry::Shape>> drawn;
  for (const BodyDisplay& body : shown.value().bodies) {
    drawn.push_back(body.shape);
  }
  drawn.push_back(shown.value().toolShape);
  for (const Preview::Removed& removed : shown.value().removedMaterial) {
    drawn.push_back(removed.shape);
  }
  return !refinableShapes(drawn).empty();
}

void CommandSession::awaitFaces() {
  m_facesAwaited = true;
  m_presenter->setBusy(tr("Drawing the preview…"));
  qDebug().noquote() << QStringLiteral("Preview %1: the last complete result stays until its faces are drawn").arg(m_def.name);
}

void CommandSession::endFacesAwaited() {
  if (std::exchange(m_facesAwaited, false) && m_presenter) {
    m_presenter->setBusy(QString());
  }
}

void CommandSession::showAwaited(const Preview& preview) {
  endFacesAwaited();
  showPreview(preview, m_shownOperation);
  if (m_presenter && m_rowsLeftOut.isEmpty()) {
    m_presenter->setMessage(okMessage(preview.report), okLevel(preview.report));
  }
}

void CommandSession::refinePreview() {
  if (m_done || m_refining || !m_previewOk || m_previewTimer.isActive() || m_asyncPending || m_committing ||
      m_commitRequested || m_cancelRequested || (m_manipulators && m_manipulators->isDragging())) {
    return;
  }
  if (m_host.modelBusy()) {
    m_refineTimer.start();
    return;
  }
  const auto shown = m_cache.constFind(m_shownKey);
  if (shown == m_cache.cend()) {
    return;
  }
  std::vector<std::shared_ptr<geometry::Shape>> drawn;
  for (const BodyDisplay& body : shown.value().bodies) {
    drawn.push_back(body.shape);
  }
  drawn.push_back(shown.value().toolShape);
  for (const Preview::Removed& removed : shown.value().removedMaterial) {
    drawn.push_back(removed.shape);
  }
  const std::vector<std::shared_ptr<geometry::Shape>> bodies = refinableShapes(drawn);
  if (bodies.empty()) {
    return;
  }
  const QByteArray key = m_shownKey;
  qDebug().noquote() << QStringLiteral("Preview %1: refining the display meshes of %2 bodies")
                            .arg(m_def.name)
                            .arg(static_cast<qulonglong>(bodies.size()));
  m_refining = true;
  const bool started = m_host.refinePreviewDisplay(bodies, this, [this, key](bool refined) {
    m_refining = false;
    if (m_done || key != m_shownKey) {
      return;
    }
    const auto entry = m_cache.find(key);
    if (entry == m_cache.end()) {
      return;
    }
    Preview& preview = entry.value();
    if (!refined) {
      // Stopped by hand, not for a newer preview or for OK: what there is.
      if (m_facesAwaited && !m_previewTimer.isActive() && !m_asyncPending && !m_committing && !m_commitRequested &&
          !m_cancelRequested) {
        showAwaited(preview);
      }
      return;
    }
    const auto own = [](const std::shared_ptr<geometry::Shape>& shape) {
      std::shared_ptr<geometry::Shape> body = shape && shape->display_interactive() ? shape->stand_in_for() : nullptr;
      return body && body->display_meshed() ? body : nullptr;
    };
    bool changed = false;
    std::vector<std::shared_ptr<geometry::Shape>> previewed; // what the preview made, as drawn now
    const auto refine = [&own, &changed, &previewed](std::shared_ptr<geometry::Shape>& shape) {
      const auto meshed = own(shape);
      if (meshed) {
        shape = meshed;
        changed = true;
      }
      if (meshed || (shape && shape->display_interactive())) {
        previewed.push_back(shape);
      }
      return meshed != nullptr;
    };
    for (BodyDisplay& body : preview.bodies) {
      refine(body.shape);
    }
    for (Preview::Removed& removed : preview.removedMaterial) {
      refine(removed.shape);
    }
    if (refine(preview.toolShape)) {
      preview.tool = placedTool(preview.toolShape->occt(), preview.toolPlacements);
    }
    if (changed) {
      // The faces the preview gave up for their time are drawn now: its
      // warning goes (mitcad#7825). It stays where this gave one up too.
      const bool recovered = dropFacesLeftOut(preview.report, previewed);
      if (m_facesAwaited) {
        showAwaited(preview);
      } else {
        showPreview(preview, m_shownOperation);
      }
      if (recovered) {
        qDebug().noquote() << QStringLiteral("Preview %1: the faces left out are drawn").arg(m_def.name);
        if (m_presenter && m_rowsLeftOut.isEmpty()) {
          m_presenter->setMessage(okMessage(preview.report), okLevel(preview.report));
        }
      }
      qDebug().noquote() << QStringLiteral("Preview %1: display meshes refined").arg(m_def.name);
    } else if (m_facesAwaited) {
      showAwaited(preview);
    }
  });
  if (!started) {
    m_refining = false;
  }
}

std::vector<BodyDisplay> CommandSession::toolOverlays(const Preview& preview, const QString& operation) const {
  std::vector<BodyDisplay> overlays;
  const InputDef* input = activeInput();
  if (input == nullptr || !input->toolOverlays || preview.removed.empty()) {
    return overlays;
  }
  // A consumed tool leaves its own component (mitcad#104), so the preview
  // has it in none of the component's occurrences: where it is not picked,
  // it stays drawn and pickable, as the tool it would be there. Where it is
  // picked, its highlight shows it.
  const Selection& picked = m_state.items(m_active);
  for (const BodyDisplay& body : preview.removed) {
    const QString uid = QString::fromStdString(body.uid);
    const QString occurrence = QString::fromStdString(body.occurrence);
    bool tool = false;
    bool here = false;
    for (const SelectionItem& item : picked) {
      if (item.kind == SelectKind::Body && item.owner == uid) {
        tool = true;
        here = here || item.occurrence == occurrence;
      }
    }
    if (!tool || here) {
      continue;
    }
    BodyDisplay overlay = body;
    // (A cut's in the neutral look of a tool's reach, mitcad#6251: red is
    // what the cut removes.)
    overlay.style = showsCut(operation) ? BodyDisplay::Style::CutTool : BodyDisplay::Style::Tool;
    overlays.push_back(std::move(overlay));
  }
  return overlays;
}

void CommandSession::followToolOverlays() {
  if (m_done || !m_previewOk || m_previewCancelled) {
    return;
  }
  const InputDef* input = activeInput();
  if ((input != nullptr && input->toolOverlays) == m_toolOverlaysShown) {
    return;
  }
  const auto shown = m_cache.constFind(m_shownKey);
  if (shown != m_cache.cend()) {
    showPreview(shown.value(), m_shownOperation);
  }
}

void CommandSession::showCancelledPreview(const QByteArray& key) {
  if (m_done || !m_presenter) { return; }
  clearPreview();
  m_shownKey = key;
  m_previewCancelled = true;
  // OK computes it, with a progress and a cancel of its own; not while a
  // row the preview left out waits for a pick (mitcad#1813).
  m_previewOk = !rowsLeftOut().has_value();
  m_rowsLeftOut.clear();
  m_failed = false;
  const QString message = tr("Preview canceled; change an input to preview again.");
  showPanelMessage(message, NoticeLevel::Information);
  m_presenter->setOkEnabled(m_previewOk);
  updateHighlights();
  if (!m_shownReport.isEmpty()) {
    m_shownReport = QJsonObject();
    updateManipulators();
  }
  qDebug().noquote() << QStringLiteral("Preview %1: cancelled").arg(m_def.name);
  tellPreviewSettled(key, message);
}

int CommandSession::undoDepth() const {
  try {
    return m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
        .value(QStringLiteral("undo_depth"))
        .toInt();
  } catch (const std::exception&) {
    return 0;
  }
}

UndoSteps CommandSession::undoSteps(int start) {
  return UndoSteps(
      start, [this](const QJsonObject& command) { return m_host.runCommand(command); }, [this] { return undoDepth(); },
      [this] { return m_host.lastCancelled(); });
}

void CommandSession::takeBackPreviewSteps(int depth) {
  const UndoSteps steps(
      depth,
      [this](const QJsonObject& command) {
        try {
          m_host.modelCommand(command);
          return true;
        } catch (const std::exception&) {
          return false;
        }
      },
      [this] { return undoDepth(); });
  steps.rollBack();
}

void CommandSession::showSketchPreview(const Built& built, bool keep) {
  const QByteArray key = compactJson(built.def);
  if (key == m_shownKey && (m_appliedDepth >= 0 || (m_def.previewAsNew && !keep && m_previewOk))) {
    return;
  }
  takeBackSketchPreview();
  // The bodies there before, to tell the ones the commands make; an
  // earlier preview's drawn bodies gone.
  std::set<std::string> before;
  if (m_def.previewAsNew && !keep) {
    const std::vector<BodyDisplay> bodies = m_host.modelBodies();
    for (const BodyDisplay& body : bodies) {
      before.insert(body.uid + "@" + body.occurrence);
    }
    m_host.viewer().setBodies(bodies);
  }
  const QJsonArray commands = built.def.contains(QStringLiteral("commands"))
                                  ? built.def.value(QStringLiteral("commands")).toArray()
                                  : QJsonArray{built.def};
  noteSketchBeforePreview();
  QJsonObject answer; // the last command's
  const int depth = undoDepth();
  QString problem;
  bool cancelled = false;
  for (const QJsonValue& command : commands) {
    try {
      answer = m_host.modelCommand(command.toObject());
    } catch (const ComputationCancelled& e) {
      problem = errorText(e);
      cancelled = true;
      break;
    } catch (const std::exception& e) {
      problem = errorText(e);
      break;
    }
  }
  m_appliedDepth = depth;
  if (!problem.isEmpty()) {
    takeBackSketchPreview();
  }
  m_shownKey = key;
  m_previewCancelled = cancelled;
  if (cancelled) {
    // Not applied: OK applies it (commit).
    m_previewOk = true;
    m_failed = false;
    setSketchConflict({});
    m_host.refreshScene();
    showPanelMessage(tr("Preview canceled; change an input to preview again."), NoticeLevel::Information);
    m_presenter->setOkEnabled(true);
    updateHighlights();
    qDebug().noquote() << QStringLiteral("Preview %1: cancelled").arg(m_def.name);
    return;
  }
  m_previewOk = problem.isEmpty();
  m_failed = !m_previewOk;
  m_host.refreshScene();
  if (m_def.sketchPreviewShown) {
    m_def.sketchPreviewShown(m_previewOk ? answer : QJsonObject());
    // Note rows of what the preview found (mitcad#5917): they were made
    // from the answer before this one.
    if (m_presenter && hasNoteRows(m_def)) {
      m_presenter->refresh(m_state);
    }
  }
  if (m_def.previewAsNew && !keep && m_previewOk) {
    // The parts as a preview (mitcad#656): their bodies kept, the commands
    // taken back, the bodies drawn as new ones over the design as it is.
    std::vector<BodyDisplay> made;
    for (BodyDisplay& body : m_host.modelBodies()) {
      if (before.count(body.uid + "@" + body.occurrence) == 0) {
        body.style = BodyDisplay::Style::New;
        made.push_back(body);
      }
    }
    if (made.empty()) {
      // Nothing new to draw (a Form that joins, cuts or intersects
      // bodies, mitcad#1810): the bodies it changed are shown as the
      // commands left them, applied as a sketch command's preview is,
      // and OK keeps them as one undo step.
      qDebug().noquote() << QStringLiteral("Preview %1: no new bodies, shown applied").arg(m_def.name);
    } else {
      takeBackSketchPreview();
      m_shownKey = key;
      std::vector<BodyDisplay> shown = m_host.modelBodies();
      Bnd_Box box;
      for (const BodyDisplay& body : made) {
        shown.push_back(body);
        if (body.shape) {
          BRepBndLib::Add(body.shape->occt().Moved(body.placement), box);
        }
      }
      m_host.viewer().setBodies(shown);
      qDebug().noquote() << QStringLiteral("Preview %1: %2 new bodies shown as a preview")
                                .arg(m_def.name)
                                .arg(static_cast<qlonglong>(made.size()));
      if (!m_framedNew && !box.IsVoid()) {
        // Both parts in the view's free area, the first time.
        m_framedNew = true;
        m_host.viewer().bringClearOfPanels(box, true);
      }
    }
  }
  if (m_previewOk) {
    // What the command says the user is to know before keeping it
    // (Clean Up Projections, mitcad#232), not in red.
    const QStringList warnings = answerWarnings(m_def.messageAnswer ? m_def.messageAnswer(answer) : answer);
    // Then the model's notes (mitcad#1234: what of an offset vanishes).
    const QStringList notes = answerNotes(answer);
    QStringList shown = warnings + notes;
    // The command's own values first, as a feature's (mitcad#656: Belt
    // Drive's belt).
    if (m_def.note) {
      if (const QString note = m_def.note(m_state, m_host); !note.isEmpty()) {
        shown.prepend(note);
        qDebug().noquote() << QStringLiteral("Panel %1 note: %2").arg(m_def.name, note);
      }
    }
    refreshRowNotes(); // the rows under the inputs (Belt Drive's belt, mitcad#656)
    // With warnings: a warning in its box (mitcad#1040); a note alone is
    // information.
    showPanelMessage(shown.join(QLatin1Char('\n')),
                            warnings.isEmpty() ? NoticeLevel::Information : NoticeLevel::Warning);
    setSketchConflict({});
    m_host.showHint(selectionHint(tr("%1: Enter to confirm, Esc to cancel.").arg(m_def.name)));
    qDebug().noquote() << QStringLiteral("Preview %1: ok%2%3")
                              .arg(m_def.name, logname::text(warningsLog(warnings)), logname::text(notesLog(notes)));
  } else {
    // A conflict in words, what blocks it painted; the log keeps the
    // model's ids (mitcad#1566).
    showPanelMessage(sketchProblem(problem), NoticeLevel::Error);
    qDebug().noquote() << QStringLiteral("Preview %1: failed: %2")
                              .arg(m_def.name,
                                   logname::text(QString(problem).replace(QLatin1Char('\n'), QLatin1Char(' '))));
  }
  m_presenter->setOkEnabled(m_previewOk);
  updateHighlights();
}

QString CommandSession::sketchStepLabel() const {
  if (m_def.undoLabel) {
    if (const QString label = m_def.undoLabel(m_state, m_host); !label.isEmpty()) {
      return label;
    }
  }
  const Built built = m_def.build(m_state, m_host);
  const QString sketch = built.def.value(QStringLiteral("sketch")).toString(
      built.def.value(QStringLiteral("commands")).toArray().first().toObject().value(QStringLiteral("sketch")).toString());
  if (sketch.isEmpty()) {
    return m_def.name; // a drawing sketch's, no feature of the timeline (mitcad#6318)
  }
  return QStringLiteral("%1 in %2").arg(m_def.name, m_host.featureName(sketch));
}

void CommandSession::takeBackPreviewForRead() {
  if (m_done || !m_def.sketchCommand || m_appliedDepth < 0 || m_host.asynchronousCommands()) {
    return;
  }
  // Nothing of it in the model (an empty preview): nothing to take back.
  if (undoDepth() <= m_appliedDepth) {
    return;
  }
  takeBackSketchPreview();
  qDebug().noquote() << QStringLiteral("Preview %1: taken back to read the design").arg(m_def.name);
  schedulePreview(0);
}

void CommandSession::takeBackSketchPreview(bool previewAfter) {
  if (m_appliedDepth >= 0 && m_def.sketchPreviewShown) {
    m_def.sketchPreviewShown(QJsonObject());
  }
  if (m_host.asynchronousCommands() && m_appliedDepth >= 0) {
    const int depth = m_appliedDepth;
    m_appliedDepth = -1;
    m_shownKey.clear();
    m_asyncPending = true;
    undoToDepthAsync(depth, [this, depth, previewAfter](const CommandHost::AsyncResult& result) {
      m_asyncPending = false;
      // The sketch read again: as it was before the preview.
      m_host.refreshScene();
      if (!result.succeeded()) {
        m_appliedDepth = depth;
        m_previewOk = false;
        showPanelMessage(result.error, NoticeLevel::Error);
      }
      if (m_cancelRequested) {
        finishAsyncCancel();
      } else if (previewAfter && result.succeeded()) {
        if (!asyncPresenterAvailable()) { return; }
        // The next preview, built now that the last one is taken back
        // (mitcad#3146); its end resumes a commit that waits.
        runPreview();
        resumePendingCommit();
      } else {
        resumePendingCommit();
      }
    });
    return;
  }
  if (m_appliedDepth < 0) {
    return;
  }
  const int depth = m_appliedDepth;
  m_appliedDepth = -1;
  m_shownKey.clear();
  takeBackPreviewSteps(depth);
  m_host.refreshScene();
}

void CommandSession::clearPreview() {
  if (m_def.sketchCommand) {
    takeBackSketchPreview();
    if (m_def.previewAsNew) {
      m_host.viewer().setBodies(m_host.modelBodies()); // the parts drawn as a preview gone
    }
    return;
  }
  // A model command's preview (mitcad#4606): applied again next time, its
  // bodies no longer drawn.
  m_modelPreviewKey.clear();
  m_modelPreviewRefusal.clear();
  m_modelPreviewWarnings.clear();
  m_modelPreviewBodies.clear();
  if (m_modelPreviewDrawn) {
    m_modelPreviewDrawn = false;
    m_host.viewer().setBodies(m_host.modelBodies());
  }
  if (runsModelCommands() || m_def.accept) {
    // An application panel's own preview goes (mitcad#1097).
    if (m_def.acceptPreview) {
      m_def.acceptPreview(QJsonObject());
    }
    return;
  }
  endFacesAwaited();
  m_proxyBasis.reset();
  m_drawnPreview.reset(); // none to draw again when Ctrl is released (mitcad#1421)
  hideDragProxy(QStringLiteral("no exact preview is shown"), true);
  m_host.clearModelPreview();
  const std::vector<BodyDisplay> modelShown = m_host.modelBodies();
  m_host.viewer().setBodies(modelShown);
  m_host.showSectionCapsOf(modelShown, false); // the caps of the bodies at the marker again (mitcad#943)
  m_host.viewer().setPreview(TopoDS_Shape());
  clearCut();
  logPreviewCurve(QStringLiteral("none"));
  if (!m_shownReport.isEmpty()) {
    m_shownReport = {};
    updateManipulators();
  }
}

bool CommandSession::runsModelCommands() const {
  return m_def.modelCommand || (m_def.modelCommandWhen && m_def.modelCommandWhen(m_state));
}

QString CommandSession::showModelCommandPreview(const Built& built) {
  const QByteArray key = compactJson(built.def);
  const auto draw = [this] {
    std::vector<BodyDisplay> shown = m_host.modelBodies();
    shown.insert(shown.end(), m_modelPreviewBodies.begin(), m_modelPreviewBodies.end());
    m_host.viewer().setBodies(shown);
    m_modelPreviewDrawn = !m_modelPreviewBodies.empty();
  };
  if (key == m_modelPreviewKey) {
    // Not applied twice (its refresh of the scene asks for the preview
    // again): what it made drawn again, or its refusal.
    if (m_modelPreviewRefusal.isEmpty()) {
      draw();
    }
    return m_modelPreviewRefusal;
  }
  // Known before it applies them: a refresh of the scene meanwhile that
  // asks for the preview again does not apply them a second time.
  m_modelPreviewKey = key;
  m_modelPreviewRefusal.clear();
  m_modelPreviewWarnings.clear();
  m_modelPreviewBodies.clear();
  // The bodies there before, to tell the ones the commands make.
  std::set<std::string> before;
  for (const BodyDisplay& body : m_host.modelBodies()) {
    before.insert(body.uid + "@" + body.occurrence);
  }
  const QJsonArray commands = built.def.value(QStringLiteral("commands")).toArray();
  const int depth = undoDepth();
  QString problem;
  bool cancelled = false;
  QStringList warnings;
  for (const QJsonValue& command : commands) {
    try {
      const QJsonObject answer = m_host.modelCommand(command.toObject());
      // What the model says it could not make as asked (mitcad#5983).
      if (m_def.previewModelWarnings) {
        warnings << (m_def.modelAnswerWarnings ? m_def.modelAnswerWarnings(answer) : answerWarnings(answer));
      }
    } catch (const ComputationCancelled&) {
      cancelled = true; // nothing drawn, OK runs them (as a cancelled preview)
      break;
    } catch (const std::exception& e) {
      problem = errorText(e);
      break;
    }
  }
  std::vector<BodyDisplay> made;
  if (problem.isEmpty() && !cancelled) {
    m_host.refreshScene();
    // The bodies the commands change where they are, by occurrence
    // (mitcad#5579), drawn as the preview too.
    const QStringList changed =
        m_def.previewModelOccurrences ? m_def.previewModelOccurrences(m_state) : QStringList();
    for (BodyDisplay& body : m_host.modelBodies()) {
      if (before.count(body.uid + "@" + body.occurrence) == 0 ||
          changed.contains(QString::fromStdString(body.occurrence))) {
        body.style = BodyDisplay::Style::New;
        made.push_back(body);
      }
    }
  }
  // Taken back at once: the design as it was, OK applies them again.
  takeBackPreviewSteps(depth);
  m_host.refreshScene();
  if (cancelled) {
    m_modelPreviewKey.clear(); // previewed again on the next change
    qDebug().noquote() << QStringLiteral("Preview %1: cancelled").arg(m_def.name);
    return QString();
  }
  m_modelPreviewRefusal = problem;
  m_modelPreviewBodies = made;
  if (problem.isEmpty()) {
    m_modelPreviewWarnings = warnings;
  }
  if (!problem.isEmpty()) {
    if (m_modelPreviewDrawn) {
      m_modelPreviewDrawn = false;
      m_host.viewer().setBodies(m_host.modelBodies()); // the last preview's bodies gone
    }
    qDebug().noquote() << QStringLiteral("Preview %1: failed: %2")
                              .arg(m_def.name,
                                   logname::text(QString(problem).replace(QLatin1Char('\n'), QLatin1Char(' '))));
    return problem;
  }
  draw();
  qDebug().noquote() << QStringLiteral("Preview %1: %2 new bodies shown as a preview")
                            .arg(m_def.name)
                            .arg(static_cast<qlonglong>(made.size()));
  return QString();
}

bool CommandSession::keepsDrawnPreview(bool typing) const {
  if (m_def.sketchCommand || runsModelCommands() || m_def.accept || !m_drawnPreview) {
    return false;
  }
  // An edit's preview that places occurrences: without it the view would
  // draw them where the rolled-back timeline has them.
  return typing || (isEditing() && m_drawnPreview->preview.report.contains(QStringLiteral("placements")));
}

QJsonObject CommandSession::editPreviewCommand(const QJsonObject& def) const {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_feature")},
                      {QStringLiteral("uid"), m_editUid},
                      {QStringLiteral("def"), def}};
  // The model computes the features right after the edited one that only
  // place occurrences up to the marker the edit rolled back from
  // (reference/core.md, "Preview"); later geometry stays rolled back.
  if (m_originalMarker > m_markerPosition) {
    command.insert(QStringLiteral("through"), m_originalMarker);
  }
  // As OK sends it (mitcad#4634: a plane's or axis's display_size).
  if (m_def.editOptions) {
    m_def.editOptions(command, m_state);
  }
  return command;
}

void CommandSession::logPreviewCurve(const QString& curve) {
  if (curve != m_loggedPreviewCurve) {
    m_loggedPreviewCurve = curve;
    qDebug().noquote() << QStringLiteral("Preview curve: %1").arg(curve);
  }
}

// ---------------------------------------------------------------------------
// OK and Cancel

QJsonObject CommandSession::bodyVolumes() const {
  QJsonObject volumes;
  if (!volumesLogged()) {
    return volumes;
  }
  try {
    for (const QJsonValue& value :
         m_host.query({{QStringLiteral("query"), QStringLiteral("bodies")},
                       {QStringLiteral("volumes"), true}})
             .toArray()) {
      const QJsonObject body = value.toObject();
      volumes.insert(body.value(QStringLiteral("uid")).toString(), body);
    }
  } catch (const std::exception&) {
    // Volumes are only logged.
  }
  return volumes;
}

void CommandSession::logCreatedParameters(const QJsonObject& result) const {
  const QJsonArray created = result.value(QStringLiteral("parameters")).toArray();
  if (created.isEmpty()) { return; }
  for (const QJsonValue& value : m_host.queryArray(QStringLiteral("parameters"))) {
    const QJsonObject parameter = value.toObject();
    const QString name = parameter.value(QStringLiteral("name")).toString();
    if (parameter.value(QStringLiteral("kind")).toString() == QStringLiteral("user") && created.contains(name)) {
      qDebug().noquote() << QStringLiteral("Created user parameter %1 = %2 (%3)")
          .arg(name, parameter.value(QStringLiteral("text")).toString(),
               parameter.value(QStringLiteral("comment")).toString());
    }
  }
}

void CommandSession::logVolumes(const QJsonObject& before) const {
  if (!volumesLogged()) {
    return;
  }
  const QJsonObject after = bodyVolumes();
  const auto volume = [](const QJsonValue& body) {
    return body.toObject().value(QStringLiteral("volume")).toDouble();
  };
  const auto name = [](const QJsonValue& body) {
    return body.toObject().value(QStringLiteral("name")).toString();
  };
  for (auto it = after.begin(); it != after.end(); ++it) {
    const double now = volume(it.value());
    if (!before.contains(it.key())) {
      qDebug().noquote() << QStringLiteral("New body %1 (%2): volume %3 mm3")
                                .arg(name(it.value()), it.key())
                                .arg(now, 0, 'f', 3);
      continue;
    }
    const double was = volume(before.value(it.key()));
    if (std::abs(now - was) > 1e-9 * std::max(1.0, std::abs(was))) {
      qDebug().noquote() << QStringLiteral("Body %1 (%2): volume %3 -> %4 mm3")
                                .arg(name(it.value()), it.key())
                                .arg(was, 0, 'f', 3)
                                .arg(now, 0, 'f', 3);
    }
  }
  for (auto it = before.begin(); it != before.end(); ++it) {
    if (!after.contains(it.key())) {
      qDebug().noquote() << QStringLiteral("Removed body %1 (%2)").arg(name(it.value()), it.key());
    }
  }
}

void CommandSession::inputAction(std::function<void()> action, bool invalidatesPreview,
                                 std::function<void()> rejected) {
  // A commit requested while the model computes is the last input taken
  // (resumePendingCommit): what comes after it would not be taken once the
  // command had closed, and must not cancel the preview the commit waits
  // for (mitcad#1713: the events a double click sends after its second
  // click).
  if (m_done || m_cancelRequested || m_committing || m_commitRequested) {
    if (rejected) { rejected(); }
    return;
  }
  if (invalidatesPreview) {
    ++m_generation;
    ++m_structureGeneration;
    hideDragProxy(QStringLiteral("an input changed the command's structure"), true);
    // Preserve ordering across a structural edit: earlier numeric slots
    // still drain first, later edits get new slots after this barrier.
    m_pendingNumbers.clear();
    m_commitRequested = false;
  }
  // Held too while a read in the background is giving way (mitcad#6519).
  if (m_host.modelBusy() || m_host.modelHeld()) {
    dropLightPreview(); // the input comes first (mitcad#1952)
    if (invalidatesPreview && m_host.asynchronousPreviews() && (m_asyncPending || m_refining)) {
      m_host.cancelModelJob();
    }
    // Busy until the model is idle (mitcad#2118).
    if (invalidatesPreview) {
      showWaitingMark();
    }
    ++m_inputsWaiting; // OK pressed meanwhile waits for it (mitcad#7012)
    m_host.whenIdle(this, [this, action = std::move(action), rejected = std::move(rejected)] {
      --m_inputsWaiting;
      endWaitingMark();
      if (!m_done && !m_cancelRequested && !m_committing) {
        ++m_takingInputs;
        const auto taken = qScopeGuard([this] { inputTaken(); });
        action();
      } else if (rejected) {
        rejected();
      }
    });
    return;
  }
  action();
}

void CommandSession::numericInputAction(const QString& key, std::function<void()> action, bool typed) {
  if (m_done || m_cancelRequested || m_committing) { return; }
  ++m_generation;
  if (m_presenter) {
    m_presenter->setOkEnabled(false);
    m_presenter->setPreviewReport({});
  }
  // Not while a read in the background is giving way (mitcad#6519: the
  // character after the one it stops for): evaluated then, the value was
  // refused as the model still busy.
  if (!m_host.modelBusy() && !m_host.modelHeld()) {
    supersedePendingNumbers(key);
    action();
    return;
  }
  dropLightPreview(); // the value comes first (mitcad#1952)
  if (m_refining) {
    // A refinement would only hold the new value's preview back; the faces
    // it meshed are kept for the next one (mitcad#635).
    m_host.cancelModelJob();
  } else if (typed && m_asyncPending && m_previewClock.isValid() &&
             m_previewClock.elapsed() >= dropPreviewAfterMs() && m_host.asynchronousPreviews()) {
    // (mitcad#1788) A slow preview of the value before: dropped, so that
    // the typed one is previewed without waiting for it (a Pipe along a
    // helix computed minutes with the default size after the path was
    // picked). Its completion sees the newer generation; the typed value's
    // drain below previews it (mitcad#2189).
    dropSlowPreview();
  }
  // Which kind of value waits for the input: a drag's replaces a typed
  // one, and drops no preview (mitcad#636).
  if (typed) {
    m_typedNumbers.insert(key);
  } else {
    m_typedNumbers.remove(key);
  }
  // A value typed before the preview has computed kDropPreviewAfterMs
  // waits for it only until then (mitcad#5452: Fillet on a gear's end face
  // previewed the remembered radius for 300 s, and the radius typed 1.75 s
  // after it started waited for all of it). A preview that ends sooner is
  // kept, as values stepped faster than it computes want (mitcad#1407).
  if (typed && !m_refining && m_asyncPending && m_previewClock.isValid() && m_host.asynchronousPreviews()) {
    startDropTimer();
  }
  if (const auto pending = m_pendingNumbers.value(key)) {
    *pending = std::move(action);
    if (timingLogged()) { qDebug() << "Preview numeric replaced:" << key << "pending=" << m_pendingNumbers.size(); }
    return;
  }
  auto pending = std::make_shared<std::function<void()>>(std::move(action));
  m_pendingNumbers.insert(key, pending);
  m_scheduledNumbers[key].push_back(pending);
  if (timingLogged()) { qDebug() << "Preview numeric queued:" << key << "pending=" << m_pendingNumbers.size(); }
  // Busy until the model is idle and the value previews (mitcad#2118).
  showWaitingMark();
  m_host.whenIdle(this, [this, key, pending] {
    endWaitingMark();
    if (m_pendingNumbers.value(key) == pending) { m_pendingNumbers.remove(key); }
    auto& scheduled = m_scheduledNumbers[key];
    scheduled.erase(std::remove(scheduled.begin(), scheduled.end(), pending), scheduled.end());
    if (m_done || m_cancelRequested || m_committing) { return; }
    if (*pending) {
      if (timingLogged()) { qDebug() << "Preview numeric drained:" << key; }
      // Not newer than the values still waiting after it (a structural
      // barrier between them): they stay.
      const bool draining = m_drainingNumber;
      m_drainingNumber = true;
      (*pending)();
      m_drainingNumber = draining;
    } else if (timingLogged()) {
      qDebug() << "Preview numeric superseded:" << key;
    }
    // A drag released while its last value waited: its field now has it
    // and takes the keyboard (mitcad#3828).
    handOffDragFocus();
    schedulePreview(0);
  });
}

// A value taken at once (the model idle) is newer than any value of the
// same input still waiting for the model: those must not run after it and
// put an older value back (mitcad#636: a drag's last move came between a
// job's end and the drain of its pending move, which then set the value
// before it again).
void CommandSession::dropSlowPreview() {
  qDebug().noquote() << QStringLiteral("Preview %1: dropped after %2 ms for a typed value")
                            .arg(m_def.name)
                            .arg(m_previewClock.elapsed());
  m_previewClock.invalidate(); // once
  if (m_dropTimer) {
    m_dropTimer->stop();
  }
  m_host.cancelModelJob();
}

void CommandSession::startDropTimer() {
  if (!m_dropTimer) {
    m_dropTimer = new QTimer(this);
    m_dropTimer->setSingleShot(true);
    // Not before the threshold: the log says how long it computed.
    m_dropTimer->setTimerType(Qt::PreciseTimer);
    connect(m_dropTimer, &QTimer::timeout, this, [this] { dropTimerEnded(); });
  }
  const qint64 left = std::max<qint64>(dropPreviewAfterMs() - m_previewClock.elapsed(), 0);
  if (!m_dropTimer->isActive()) {
    // Once per wait: what a UI test reads while the preview is held, when
    // the steps that check the log for absent lines wait for the model.
    qDebug().noquote() << QStringLiteral("Preview %1: a typed value waits, the preview is dropped at %2 ms")
                              .arg(m_def.name)
                              .arg(dropPreviewAfterMs());
  }
  m_dropTimer->start(static_cast<int>(left));
}

void CommandSession::dropTimerEnded() {
  if (m_done || m_cancelRequested || m_committing || m_commitRequested || m_refining || !m_asyncPending ||
      !m_previewClock.isValid() || !m_host.asynchronousPreviews() || !m_host.modelBusy()) {
    return;
  }
  // A typed value still waits (not drained, not replaced by a drag's).
  bool typedWaits = false;
  for (const QString& key : std::as_const(m_typedNumbers)) {
    if (m_pendingNumbers.contains(key)) {
      typedWaits = true;
      break;
    }
  }
  if (!typedWaits) {
    return;
  }
  if (m_previewClock.elapsed() < dropPreviewAfterMs()) {
    // A newer preview than the one the timer was started for.
    startDropTimer();
    return;
  }
  // As a value typed after the threshold drops it (numericInputAction):
  // the dropped job's completion sees the newer generation, the waiting
  // value's drain previews it (mitcad#2189).
  dropSlowPreview();
}

void CommandSession::supersedePendingNumbers(const QString& key) {
  if (m_drainingNumber) {
    return;
  }
  m_pendingNumbers.remove(key);
  const auto scheduled = m_scheduledNumbers.find(key);
  if (scheduled == m_scheduledNumbers.end()) {
    return;
  }
  for (const auto& pending : scheduled.value()) {
    *pending = {};
  }
  m_scheduledNumbers.erase(scheduled);
}

void CommandSession::structuralInputAction(const QString& key, std::function<void()> action) {
  const auto applied = [this, key] {
    if (m_presenter) { m_presenter->inputActionApplied(key); }
  };
  inputAction([action = std::move(action), applied] {
    action();
    applied();
  }, true, applied);
}

void CommandSession::presenterDetached() {
  if (m_panel && m_presenter == static_cast<CommandPresenter*>(m_panel)) {
    m_panel = nullptr;
  }
  m_presenter = nullptr;
  m_previewTimer.stop();
  m_lightRestTimer.stop();
  ++m_generation;
  if (!m_done && m_host.asynchronousPreviews()) {
    // A frontend may disappear while its worker still owns the document.
    // Keep the session alive until cancellation restores its checkpoint.
    cancel();
  }
}

bool CommandSession::asyncPresenterAvailable() {
  if (m_done || m_finalizing) { return false; }
  if (m_presenter) { return true; }
  m_asyncPending = false;
  m_cancelRequested = true;
  m_commitRequested = false;
  if (m_host.asynchronousCommands()) { finishAsyncCancel(); }
  else { cancel(); }
  return false;
}

// A commit requested while a job ran (Enter, OK or a click that confirms
// while a preview computes, mitcad#1713: a double click's second click)
// runs once the model is idle. It stays requested until it runs: inputs
// that come meanwhile are not taken (inputAction), as they would not be
// once the command had closed, and the job's end (the preview's own, a
// refinement's, a pointer preview's) never drops it. Not by the generation:
// the view's empty pick after a double click came between the preview's
// end and this turn, and the item was never made.
// The picks and the inputs made before OK go first (mitcad#7012): a pick
// still on its way from the view ends the wait itself (picksTaken), and so
// does the one being taken now, whose question may run an event loop
// (inputTaken); the others wait for the idle point ahead of this.
void CommandSession::resumePendingCommit() {
  if (!m_commitRequested || m_done || m_cancelRequested) {
    return;
  }
  if (m_takingInputs > 0 || m_host.picksWaiting()) {
    return;
  }
  if (m_asyncPending || m_host.modelBusy() || inputsWaiting()) {
    if (!m_commitWaitsForIdle) {
      m_commitWaitsForIdle = true;
      m_host.whenIdle(this, [this] {
        m_commitWaitsForIdle = false;
        resumePendingCommit();
      });
    }
    return;
  }
  if (m_commitResumePosted) {
    return;
  }
  m_commitResumePosted = true;
  TestSync::singleShot(0, this, [this] {
    m_commitResumePosted = false;
    if (!m_commitRequested || m_done || m_cancelRequested) {
      return;
    }
    if (m_asyncPending || m_host.modelBusy() || m_takingInputs > 0 || m_host.picksWaiting() || inputsWaiting()) {
      resumePendingCommit();
      return;
    }
    m_commitRequested = false;
    const QScopedValueRollback<bool> resuming(m_commitResuming, true);
    if (!commitPress(std::exchange(m_okThen, false))) {
      m_okAgain = false; // a Shift + click on OK that waited and was refused (mitcad#2670)
    }
  });
}

bool CommandSession::inputsWaiting() const {
  return m_inputsWaiting > 0 || !m_pendingNumbers.isEmpty();
}

void CommandSession::picksTaken() {
  resumePendingCommit();
}

void CommandSession::inputTaken() {
  --m_takingInputs;
  if (m_takingInputs == 0) {
    resumePendingCommit();
  }
}

bool CommandSession::commitCameBefore(quint64 click) const {
  return commitPending() && (click == 0 || click > m_commitClick);
}

// OK is the last input taken (mitcad#7012): what was clicked before it is in
// first, and what is clicked from now on is not the command's
// (commitCameBefore). A click that itself confirms (Shift + click, a double
// click at a route's end) waits for no later one.
bool CommandSession::commitWaitsForInputs(bool then) {
  if (m_commitResuming) {
    return false; // it has waited
  }
  if (m_commitRequested) {
    // Pressed again while the first one waits: that one, with what was
    // clicked before it, as the button pressed last (mitcad#7113).
    m_okThen = then;
    resumePendingCommit();
    return true;
  }
  if (m_takingInputs > 0) {
    m_commitClick = m_clickTaken;
    return false;
  }
  m_commitClick = m_host.settleClicks();
  const bool picks = m_host.picksWaiting();
  if (!picks && !inputsWaiting()) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("%1: OK waits for %2 made before it")
                            .arg(m_def.name, picks ? QStringLiteral("the picks") : QStringLiteral("the inputs"));
  dropLightPreview(); // OK adds nothing of the pointer's (mitcad#1952)
  waitToCommit(then);
  resumePendingCommit();
  return true;
}

void CommandSession::commandSequenceAsync(const QJsonArray& commands,
                                          CommandHost::AsyncCompletion completion, int index,
                                          std::function<bool()> aborted) {
  if (aborted && aborted()) {
    completion({{}, QString(), true});
    return;
  }
  if (index >= commands.size()) {
    completion({});
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this, commands, completion = std::move(completion), index, aborted] {
      commandSequenceAsync(commands, completion, index, aborted);
    });
    return;
  }
  const bool started = m_host.modelCommandAsync(commands[index].toObject(), this,
      [this, commands, completion, index, aborted](const CommandHost::AsyncResult& result) {
        if (!result.succeeded()) {
          completion(result);
        } else if (aborted && aborted()) {
          completion({{}, QString(), true});
        } else if (index + 1 >= commands.size()) {
          completion(result);
        } else {
          commandSequenceAsync(commands, completion, index + 1, aborted);
        }
      });
  if (!started) {
    completion({{}, tr("Could not start the model command."), false});
  }
}

void CommandSession::undoToDepthAsync(int depth, CommandHost::AsyncCompletion completion, int guard) {
  if (m_done || m_finalizing) {
    completion({{}, QString(), true});
    return;
  }
  if (m_host.modelBusy()) {
    m_host.whenIdle(this, [this, depth, completion = std::move(completion), guard] {
      undoToDepthAsync(depth, completion, guard);
    });
    return;
  }
  const int currentDepth = undoDepth();
  if (currentDepth <= depth) {
    completion({});
    return;
  }
  if (guard < 0) {
    // A batch can contain more than 64 selections. Allow one undo per
    // accepted command, with room to retry a cancelled recovery job.
    guard = currentDepth - depth + 8;
  }
  if (guard <= 0) {
    completion({{}, tr("Could not restore the command's undo state."), false});
    return;
  }
  // Dropped, as UndoSteps drops them (mitcad#6469).
  commandSequenceAsync(QJsonArray{UndoSteps::dropCommand()},
      [this, depth, completion, guard](const CommandHost::AsyncResult& result) {
        if (!result.succeeded() && !result.cancelled) {
          completion(result);
        } else {
          undoToDepthAsync(depth, completion, guard - 1);
        }
      });
}

void CommandSession::restoreCheckpointAsync(CommandHost::AsyncCompletion completion) {
  if (!m_checkpoint.isString()) {
    completion({});
    return;
  }
  commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("restore_command")},
                                              {QStringLiteral("token"), m_checkpoint}}},
      [this, completion](const CommandHost::AsyncResult& result) {
        if (result.cancelled) {
          restoreCheckpointAsync(completion);
          return;
        }
        if (result.succeeded()) {
          m_markerMoved = false;
          m_appliedDepth = -1;
          m_shownKey.clear();
          if (!m_visibility.isEmpty()) {
            // The light bulbs as the user set them meanwhile (mitcad#295).
            reapplyVisibilityAsync(0, [completion, result](const CommandHost::AsyncResult&) { completion(result); });
            return;
          }
        }
        completion(result);
      });
}

void CommandSession::rollForwardAsync(CommandHost::AsyncCompletion completion) {
  if (m_done || m_finalizing) {
    completion({{}, QString(), true});
    return;
  }
  if (!m_markerMoved) {
    completion({});
    return;
  }
  const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_marker")},
                           {QStringLiteral("position"), m_originalMarker},
                           {QStringLiteral("temporary"), true}};
  commandSequenceAsync(QJsonArray{command}, [this, completion](const CommandHost::AsyncResult& result) {
    if (result.cancelled) {
      // Restoring the editor's marker must finish before releasing its
      // session, including a late cancellation of the restoration job.
      rollForwardAsync(completion);
      return;
    }
    m_markerMoved = !result.succeeded();
    completion(result);
  });
}

void CommandSession::showSketchPreviewAsync(const Built& built) {
  if (m_appliedDepth >= 0) {
    // Built while the last preview was applied: that one is taken back
    // first and the preview built again against the sketch as it was
    // before it (mitcad#3146), not undone only after this build.
    m_presenter->setOkEnabled(false);
    takeBackSketchPreview(true);
    return;
  }
  const QByteArray key = compactJson(built.def);
  const quint64 generation = m_generation;
  m_asyncPending = true;
  m_presenter->setOkEnabled(false);
  const QJsonArray commands = built.def.contains(QStringLiteral("commands"))
      ? built.def.value(QStringLiteral("commands")).toArray() : QJsonArray{built.def};
  noteSketchBeforePreview();
  const int depth = undoDepth();
  commandSequenceAsync(commands, [this, generation, key, depth](const CommandHost::AsyncResult& result) {
    if (!asyncPresenterAvailable()) { return; }
    m_appliedDepth = depth;
    const auto show = [this, generation, key, result, depth](const CommandHost::AsyncResult& undone) {
      if (!asyncPresenterAvailable()) { return; }
      m_asyncPending = false;
      if (!undone.succeeded()) {
        const bool cancelling = m_cancelRequested;
        m_appliedDepth = depth;
        m_cancelRequested = false;
        m_previewOk = false;
        showPanelMessage(undone.error, NoticeLevel::Error);
        if (cancelling) { emit cancelFinished(false); }
        return;
      }
      if (m_cancelRequested) {
        finishAsyncCancel();
        return;
      }
      if (generation != m_generation) {
        schedulePreview();
        return;
      }
      m_shownKey = key;
      m_previewCancelled = result.cancelled;
      m_previewOk = result.succeeded() || result.cancelled;
      m_failed = !m_previewOk;
      m_host.refreshScene();
      if (m_def.sketchPreviewShown) {
        m_def.sketchPreviewShown(result.succeeded() ? result.answer : QJsonObject());
        // Note rows of what the preview found (mitcad#5917).
        if (m_presenter && hasNoteRows(m_def)) {
          m_presenter->refresh(m_state);
        }
      }
      // A sketch command's warnings (mitcad#232): warnings, amber with
      // their icon (mitcad#1040), not in red.
      const QStringList warnings =
          result.succeeded()
              ? answerWarnings(m_def.messageAnswer ? m_def.messageAnswer(result.answer) : result.answer)
              : QStringList();
      // Its notes as information (mitcad#1234: what of an offset vanishes).
      const QStringList notes = result.succeeded() ? answerNotes(result.answer) : QStringList();
      const NoticeLevel level = result.cancelled ? NoticeLevel::Information
                                : !m_previewOk   ? NoticeLevel::Error
                                : !warnings.isEmpty() ? NoticeLevel::Warning
                                : notes.isEmpty()     ? NoticeLevel::Hint
                                                      : NoticeLevel::Information;
      // A conflict in words, what blocks it painted; the log keeps the
      // model's ids (mitcad#1566).
      const QString problem = m_previewOk ? QString() : sketchProblem(result.error);
      if (m_previewOk) {
        setSketchConflict({});
      }
      showPanelMessage(result.cancelled ? tr("Preview canceled; change an input to preview again.")
                                               : (m_previewOk ? (warnings + notes).join(QLatin1Char('\n'))
                                                              : problem),
                              level);
      m_presenter->setOkEnabled(m_previewOk);
      updateHighlights();
      qDebug().noquote() << QStringLiteral("Preview %1: %2").arg(m_def.name,
          result.cancelled ? QStringLiteral("cancelled")
                           : (m_previewOk ? QStringLiteral("ok") + logname::text(warningsLog(warnings) + notesLog(notes))
                                          : QStringLiteral("failed: ") +
                                                logname::text(QString(result.error).replace(QLatin1Char('\n'), QLatin1Char(' ')))));
      resumePendingCommit();
    };
    if (!result.succeeded() || generation != m_generation || m_cancelRequested) {
      m_appliedDepth = -1;
      undoToDepthAsync(depth, show);
    } else {
      show({});
    }
  }, 0, [this, generation] { return m_cancelRequested || generation != m_generation; });
}

void CommandSession::recoverFailedCommit(const CommandHost::AsyncResult& result) {
  m_okAgain = false; // the picks stay for a correction; the next OK says again (mitcad#2670)
  if (!asyncPresenterAvailable()) { return; }
  if (m_cancelRequested) {
    m_committing = false;
    finishAsyncCancel();
    return;
  }
  const auto show = [this, result](const CommandHost::AsyncResult& recovered) {
    if (!asyncPresenterAvailable()) { return; }
    m_asyncPending = false;
    m_committing = false;
    if (m_cancelRequested) {
      finishAsyncCancel();
      return;
    }
    if (recovered.cancelled) {
      recoverFailedCommit(result);
      return;
    }
    if (!recovered.succeeded()) {
      m_previewOk = false;
      showPanelMessage(recovered.error, NoticeLevel::Error);
      return;
    }
    m_host.refreshScene();
    if (m_presenter) { m_presenter->refresh(m_state); }
    // A sketch command's conflict in words, what blocks it painted
    // (mitcad#1566).
    showPanelMessage(result.cancelled ? tr("Computation canceled.") : sketchProblem(result.error),
                            result.cancelled ? NoticeLevel::Information : NoticeLevel::Error);
    m_presenter->setOkEnabled(true);
    qDebug().noquote() << QStringLiteral("%1: OK %2").arg(m_def.name,
        result.cancelled ? QStringLiteral("cancelled") : QStringLiteral("not done"));
    schedulePreview();
  };
  if (!m_checkpoint.isString()) { show({}); return; }
  m_asyncPending = true;
  m_committing = true;
  restoreCheckpointAsync([this, show](const CommandHost::AsyncResult& restored) {
    if (!restored.succeeded() || m_cancelRequested || !isEditing() ||
        m_originalMarker <= m_markerPosition) {
      show(restored);
      return;
    }
    commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_marker")},
        {QStringLiteral("position"), m_markerPosition}, {QStringLiteral("temporary"), true}}},
        [this, show](const CommandHost::AsyncResult& rolled) {
          m_markerMoved = rolled.succeeded();
          show(rolled);
        });
  });
}

bool CommandSession::commitAsync(bool then) {
  if (m_done || m_cancelRequested || m_committing) {
    return false;
  }
  if (m_asyncPending || m_host.modelBusy()) {
    waitToCommit(then);
    resumePendingCommit();
    return true;
  }
  // What only followed the pointer is dropped before OK, as commit() does
  // (mitcad#1713: a route's node under the mouse).
  if (m_def.confirming && m_def.confirming(m_state, m_host)) {
    if (m_presenter) {
      m_presenter->refresh(m_state);
    }
    m_shownKey.clear();
  }
  if (m_previewTimer.isActive() || m_previewWaiting || m_shownKey.isEmpty()) {
    waitToCommit(then);
    runPreview();
    if (m_asyncPending || m_host.modelBusy()) {
      resumePendingCommit(); // at the preview's end, whatever it ends with
      return true;
    }
    m_commitRequested = false;
  }
  if (!m_def.inspect && !m_previewOk) {
    qDebug().noquote() << QStringLiteral("%1: OK refused").arg(m_def.name);
    return false;
  }
  // A component in a root with modelled bodies (mitcad#171).
  bool doneByMove = false;
  if (!m_def.inspect && !askBeforeComponent(buildDefinition(m_state), doneByMove)) {
    qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
    return false;
  }
  if (doneByMove) {
    m_host.refreshScene();
    qDebug().noquote() << QStringLiteral("Done %1").arg(m_def.name);
    finish(true);
    return true;
  }
  if (m_def.apply) {
    return applyCommand(); // mitcad#375
  }
  if (m_def.accept) {
    return acceptCommand();
  }
  if (answerMissing()) {
    qDebug().noquote() << QStringLiteral("%1: OK refused: not complete").arg(m_def.name);
    return false;
  }
  m_committing = true;
  m_presenter->setOkEnabled(false);
  const auto failed = [this](const CommandHost::AsyncResult& result) {
    recoverFailedCommit(result);
  };
  if (m_def.inspect) {
    // An analysis kept not drawn (mitcad#2664) as one kept shown.
    const bool keeps = m_def.keepsSection || m_def.keepsAnalysis;
    if (!keeps || !m_def.build) {
      if (!m_def.keepsSection) {
        m_host.showSection(m_sectionBefore);
      }
      qDebug().noquote() << QStringLiteral("Closed %1").arg(m_def.name);
      finish(true);
      return true;
    }
    const Built built = buildDefinition(m_state);
    if (!built.error.isEmpty()) {
      m_host.showSection(m_sectionBefore);
      finish(true);
      return true;
    }
    const QString name = m_analysis.value(QStringLiteral("name")).toString();
    QJsonObject command = name.isEmpty()
        ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_analysis")},
                      {QStringLiteral("def"), built.def}}
        : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_analysis")},
                      {QStringLiteral("name"), name}, {QStringLiteral("def"), built.def}};
    // Edited, it is shown; an analysis not drawn is never shown.
    if (!name.isEmpty() && m_def.keepsSection) {
      command.insert(QStringLiteral("visible"), true);
    }
    const int depth = undoDepth();
    commandSequenceAsync(QJsonArray{command}, [this, failed, name, depth](const CommandHost::AsyncResult& result) {
      if (result.succeeded() && m_cancelRequested) {
        undoToDepthAsync(depth, [failed](const CommandHost::AsyncResult&) { failed({{}, QString(), true}); });
        return;
      }
      if (!result.succeeded()) { failed(result); return; }
      m_analysisKept = true;
      qDebug().noquote() << (name.isEmpty() ? QStringLiteral("Kept %1 as %2")
          .arg(m_def.name, result.answer.value(QStringLiteral("name")).toString())
          : QStringLiteral("Edited analysis %1").arg(name));
      finish(true);
    });
    return true;
  }
  if (runsModelCommands()) {
    const Built built = buildDefinition(m_state);
    const int depth = undoDepth();
    const QString label = built.def.value(QStringLiteral("label")).toString(m_def.name);
    commandSequenceAsync(built.def.value(QStringLiteral("commands")).toArray(),
        [this, failed, depth, label, built, then](const CommandHost::AsyncResult& result) {
          if (!result.succeeded() || m_cancelRequested) {
            const CommandHost::AsyncResult stopped = m_cancelRequested && result.succeeded()
                ? CommandHost::AsyncResult{{}, QString(), true} : result;
            undoToDepthAsync(depth, [failed, stopped](const CommandHost::AsyncResult&) { failed(stopped); });
            return;
          }
          // The last command's warnings, on the status line once done
          // (CommandDef::previewModelWarnings, mitcad#5983).
          const QStringList warnings =
              !m_def.previewModelWarnings ? QStringList()
              : m_def.modelAnswerWarnings ? m_def.modelAnswerWarnings(result.answer)
                                          : answerWarnings(result.answer);
          const QJsonObject answer = result.answer;
          const auto done = [this, failed, depth, warnings, built, then,
                             answer](const CommandHost::AsyncResult& merged) {
            if (!merged.succeeded() || m_cancelRequested) {
              const CommandHost::AsyncResult stopped = m_cancelRequested && merged.succeeded()
                  ? CommandHost::AsyncResult{{}, QString(), true} : merged;
              undoToDepthAsync(depth, [failed, stopped](const CommandHost::AsyncResult& undone) {
                failed(undone.succeeded() ? stopped : undone);
              });
              return;
            }
            if (m_def.describe) { qDebug().noquote() << m_def.describe(m_state, m_host); }
            qDebug().noquote() << QStringLiteral("Done %1").arg(m_def.name);
            m_host.refreshScene();
            if (then) { finishOkThen(built, answer); }
            finish(true);
            if (!warnings.isEmpty()) {
              m_host.showWarning(warnings.join(QLatin1Char(' ')));
            }
          };
          const auto merge = [this, done, depth, label](const CommandHost::AsyncResult& named) {
            if (named.succeeded() && undoDepth() > depth + 1) {
              commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                  {QStringLiteral("depth"), depth}, {QStringLiteral("label"), label}}}, done);
            } else {
              done(named);
            }
          };
          // The feature named in the panel (mitcad#6699), in the same step.
          if (const QJsonObject rename = renameCommand(); !rename.isEmpty()) {
            commandSequenceAsync(QJsonArray{rename}, merge);
          } else {
            merge({});
          }
        }, 0, [this] { return m_cancelRequested; });
    return true;
  }
  if (m_def.sketchCommand) {
    if (m_appliedDepth < 0) {
      m_committing = false;
      waitToCommit(false); // a sketch command has no third button
      showSketchPreviewAsync(buildDefinition(m_state));
      return true;
    }
    const int depth = m_appliedDepth;
    const auto done = [this, failed](const CommandHost::AsyncResult& result) {
      if (!result.succeeded() || m_cancelRequested) {
        failed(m_cancelRequested && result.succeeded()
            ? CommandHost::AsyncResult{{}, QString(), true} : result);
        return;
      }
      m_appliedDepth = -1;
      if (m_def.describe) { qDebug().noquote() << m_def.describe(m_state, m_host); }
      qDebug().noquote() << QStringLiteral("Added %1").arg(m_def.name);
      finish(true);
    };
    const auto merge = [this, done, depth](const CommandHost::AsyncResult& named) {
      if (named.succeeded() && undoDepth() > depth + 1) {
        commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
            {QStringLiteral("depth"), depth},
            {QStringLiteral("label"), sketchStepLabel()}}}, done);
      } else {
        done(named);
      }
    };
    // The feature named in the panel (mitcad#6699), in the same step.
    if (const QJsonObject rename = renameCommand(); !rename.isEmpty()) {
      commandSequenceAsync(QJsonArray{rename}, merge);
    } else {
      merge({});
    }
    return true;
  }
  const Built built = buildDefinition(m_state);
  const QString description = m_def.describe && m_def.describeBefore && !isEditing()
      ? m_def.describe(m_state, m_host) : QString();
  rollForwardAsync([this, failed, built, description](const CommandHost::AsyncResult& restored) {
    if (!restored.succeeded() || m_cancelRequested) {
      failed(m_cancelRequested && restored.succeeded()
          ? CommandHost::AsyncResult{{}, QString(), true} : restored);
      return;
    }
    const QJsonObject before = m_def.previewedCommand ? QJsonObject() : bodyVolumes();
    const int depth = undoDepth();
    QJsonObject command = isEditing()
        ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_feature")},
                      {QStringLiteral("uid"), m_editUid}, {QStringLiteral("def"), built.def}}
        : addFeatureCommand(built);
    if (isEditing() && m_def.editOptions) {
      // The edit's own options (mitcad#4634: a plane's or axis's display_size).
      m_def.editOptions(command, m_state);
    }
    if (built.more.isEmpty() || isEditing()) {
      addName(command); // the panel's name field (mitcad#6699)
    }
    commandSequenceAsync(QJsonArray{command}, [this, failed, before, description, depth, built](const CommandHost::AsyncResult& result) {
      if (result.succeeded() && m_cancelRequested) {
        undoToDepthAsync(depth, [this, failed](const CommandHost::AsyncResult&) {
          if (isEditing()) {
            commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_marker")},
                {QStringLiteral("position"), m_markerPosition}, {QStringLiteral("temporary"), true}}},
                [this, failed](const CommandHost::AsyncResult& rolled) {
                  m_markerMoved = rolled.succeeded();
                  failed({{}, QString(), true});
                });
          } else {
            failed({{}, QString(), true});
          }
        });
        return;
      }
      if (!result.succeeded()) {
        if (isEditing()) {
          commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_marker")},
              {QStringLiteral("position"), m_markerPosition}, {QStringLiteral("temporary"), true}}},
              [this, failed, result](const CommandHost::AsyncResult& rolled) {
                m_markerMoved = rolled.succeeded();
                failed(result);
              });
        } else {
          failed(result);
        }
        return;
      }
      if (m_def.describe && !isEditing()) {
        qDebug().noquote() << (m_def.describeBefore ? description : m_def.describe(m_state, m_host));
      }
      if (m_def.previewedCommand) {
        qDebug().noquote() << QStringLiteral("Added %1").arg(m_def.name);
        finish(true);
        return;
      }
      qDebug().noquote() << (isEditing() ? QStringLiteral("Edited %1").arg(m_editUid)
          : QStringLiteral("Added %1 as %2").arg(m_def.name, result.answer.value(QStringLiteral("uid")).toString()));
      logCreatedParameters(result.answer);
      logVolumes(before);
      if (isEditing() || built.more.isEmpty()) {
        finish(true);
        return;
      }
      // The rest of a batch (mitcad#2670: an axis through each round
      // face), one undo step with the first; a refusal or Cancel takes the
      // whole batch back.
      QString label = m_def.name;
      try {
        label = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
                    .value(QStringLiteral("undo"))
                    .toString(m_def.name);
      } catch (const std::exception&) {
        // The command's name then.
      }
      QJsonArray further;
      for (const QJsonObject& definition : built.more) {
        further.append(addFeatureCommand(Built::of(definition)));
      }
      const qsizetype count = built.more.size() + 1;
      commandSequenceAsync(further, [this, failed, depth, label, count, built](const CommandHost::AsyncResult& added) {
        const auto takenBack = [this, failed, depth](const CommandHost::AsyncResult& why) {
          const CommandHost::AsyncResult stopped =
              m_cancelRequested && why.succeeded() ? CommandHost::AsyncResult{{}, QString(), true} : why;
          undoToDepthAsync(depth, [failed, stopped](const CommandHost::AsyncResult& undone) {
            failed(undone.succeeded() ? stopped : undone);
          });
        };
        if (!added.succeeded() || m_cancelRequested) {
          qDebug().noquote() << QStringLiteral("%1: the batch taken back").arg(m_def.name);
          // The refusal named by the body it is about (mitcad#3829): each
          // feature added before it is one undo step after the first's.
          CommandHost::AsyncResult named = added;
          named.error = namedFailure(built, undoDepth() - depth, added.error);
          takenBack(named);
          return;
        }
        const auto done = [this, takenBack, count](const CommandHost::AsyncResult& merged) {
          if (!merged.succeeded() || m_cancelRequested) {
            takenBack(merged);
            return;
          }
          qDebug().noquote() << QStringLiteral("%1: %2 features added as one undo step").arg(m_def.name).arg(count);
          m_host.refreshScene();
          finish(true);
        };
        if (undoDepth() > depth + 1) {
          commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
              {QStringLiteral("depth"), depth}, {QStringLiteral("label"), label}}}, done);
        } else {
          done({});
        }
      }, 0, [this] { return m_cancelRequested; });
    });
  });
  return true;
}

void CommandSession::cancelAsync() {
  m_okAgain = false;
  if (m_done || m_cancelRequested || m_finalizing) {
    return;
  }
  m_cancelRequested = true;
  m_commitRequested = false;
  ++m_generation;
  m_previewTimer.stop();
  if (m_presenter) { m_presenter->setOkEnabled(false); }
  if (m_host.modelBusy()) {
    m_host.viewer().dropSuspendedClicks(); // as cancel() (mitcad#7012)
    m_host.cancelModelJob();
    // Each active operation performs its own compensation before closing.
    if (!m_asyncPending && !m_committing) {
      m_host.whenIdle(this, [this] { finishAsyncCancel(); });
    }
    return;
  }
  finishAsyncCancel();
}

void CommandSession::finishAsyncCancel() {
  if (m_done || m_host.modelBusy()) {
    return;
  }
  if (m_checkpoint.isString()) {
    if (m_applied > 0) {
      // What a command that repeats applied stays (mitcad#375).
      qDebug().noquote() << QStringLiteral("Closed %1 after %2").arg(m_def.name).arg(m_applied);
      finish(true);
      return;
    }
    qDebug().noquote() << QStringLiteral("Command %1 cancelled").arg(m_def.name);
    finish(false);
    return;
  }
  m_committing = false;
  const int depth = m_appliedDepth;
  m_appliedDepth = -1;
  const auto restored = [this, depth](const CommandHost::AsyncResult& undone) {
    if (!undone.succeeded()) {
      // Keep ownership of an applied preview when recovery fails. The
      // user can retry Cancel rather than closing with uncommitted changes.
      m_appliedDepth = depth;
      m_cancelRequested = false;
      m_previewOk = false;
      if (m_presenter) { showPanelMessage(undone.error, NoticeLevel::Error); }
      emit cancelFinished(false);
      return;
    }
    rollForwardAsync([this](const CommandHost::AsyncResult& result) {
      if (!result.succeeded()) {
        qDebug().noquote() << QStringLiteral("Command %1: the timeline stays rolled back").arg(m_def.name);
      }
      if (m_def.inspect) { m_host.showSection(m_sectionBefore); }
      qDebug().noquote() << QStringLiteral("Command %1 cancelled").arg(m_def.name);
      finish(m_applied > 0);
    });
  };
  if (depth >= 0) {
    undoToDepthAsync(depth, restored);
  } else {
    restored({});
  }
}

bool CommandSession::commit() { return commitPress(false); }

bool CommandSession::commitThen() {
  if (!m_def.hasOkThen(isEditing())) {
    return false;
  }
  if (m_agentHold.isActive()) {
    // Just after an agent changed the panel: nothing is added or approved.
    qInfo().noquote() << QStringLiteral("%1: %2 not taken, an agent just changed the panel")
                             .arg(m_def.name, m_def.okThen.label);
    m_host.showHint(m_def.okThen.changedHint);
    return false;
  }
  m_okAgain = false;
  qDebug().noquote() << QStringLiteral("%1: %2 pressed").arg(m_def.name, m_def.okThen.label);
  return commitPress(true);
}

void CommandSession::noteAgentChange() {
  if (m_done || !m_def.hasOkThen(isEditing())) {
    return;
  }
  m_okThen = false;
  m_agentHold.start();
}

void CommandSession::waitToCommit(bool then) {
  m_commitRequested = true;
  m_okThen = then;
}

void CommandSession::finishOkThen(const Built& built, const QJsonObject& answer) {
  const QJsonArray commands = built.def.value(QStringLiteral("commands")).toArray();
  if (!m_def.okThen.done || commands.isEmpty()) {
    return;
  }
  m_afterFinish = [done = m_def.okThen.done, command = commands.last().toObject(), answer] { done(command, answer); };
}

bool CommandSession::commitPress(bool then) {
  if (m_cancelRequested && !m_done && !m_host.asynchronousCommands()) {
    // OK or Close after an Esc that waits for the model (mitcad#8175): the
    // command ends as Esc asked, now if the model is idle.
    cancel();
    return false;
  }
  m_okThen = false; // this press takes the place of one that waited
  if (!m_committing) {
    m_afterFinish = nullptr; // of a commit whose end failed
  }
  // A tutorial step holds OK (mitcad#3862): nothing is made, nothing waits
  // to be made after a preview or a value still being taken; the panel
  // stays as it is. A panel that only shows something closes as Cancel.
  if (!m_done && !m_cancelRequested && !m_committing && !m_def.closeOnly && m_host.commitHeld(*this)) {
    qDebug().noquote() << QStringLiteral("%1: OK held by the tutorial step").arg(m_def.name);
    m_okAgain = false;
    return false;
  }
  if (!m_done && !m_cancelRequested && !m_committing && commitWaitsForInputs(then)) {
    return true;
  }
  if (m_okAgain && isEditing()) {
    // A copy of what is edited (mitcad#7314): nothing is applied, but what
    // still computes is waited for as OK does.
    if (m_done) {
      return false;
    }
    if (m_asyncPending || m_host.modelBusy()) {
      waitToCommit(then);
      resumePendingCommit();
      return true;
    }
    return copyEdited();
  }
  if (m_host.asynchronousCommands()) {
    return commitAsync(then);
  }
  if (m_done) {
    return false;
  }
  if (m_asyncPending || m_host.modelBusy()) {
    dropLightPreview(); // OK adds nothing of the pointer's (mitcad#1952)
    waitToCommit(then);
    resumePendingCommit();
    return true;
  }
  // Picks applied at once (mitcad#3836: Project): OK (Close) ends it, what
  // was applied staying as its own undo steps.
  if (m_def.appliesEachPick) {
    qDebug().noquote() << QStringLiteral("Closed %1 after %2").arg(m_def.name).arg(m_applied);
    finish(m_applied > 0);
    return true;
  }
  // What only followed the pointer is dropped before OK (mitcad#1713: a
  // route's node under the mouse); the preview is then of what OK adds.
  if (m_def.confirming && m_def.confirming(m_state, m_host)) {
    if (m_presenter) {
      m_presenter->refresh(m_state);
    }
    m_shownKey.clear();
  }
  // (m_previewWaiting: the preview of the last pick gave way to other calls
  // for the idle model, its timer no longer runs, mitcad#7012.)
  if (m_previewTimer.isActive() || m_previewWaiting || m_shownKey.isEmpty()) {
    runPreview();
    if (m_asyncPending || m_host.modelBusy()) {
      waitToCommit(then);
      resumePendingCommit();
      return true;
    }
  }
  if (m_def.apply) {
    return applyCommand(); // mitcad#375
  }
  if (answerMissing()) {
    qDebug().noquote() << QStringLiteral("%1: OK refused: not complete").arg(m_def.name);
    return false;
  }
  if (m_def.inspect) {
    // An analysis kept not drawn too (mitcad#2664).
    if ((m_def.keepsSection || m_def.keepsAnalysis) && m_def.build) {
      if (!keepAnalysis()) {
        return false;
      }
    } else if (!m_def.keepsSection) {
      m_host.showSection(m_sectionBefore);
    }
    qDebug().noquote() << QStringLiteral("Closed %1").arg(m_def.name);
    finish(true);
    return true;
  }
  if (!m_previewOk) {
    qDebug().noquote() << QStringLiteral("%1: OK refused").arg(m_def.name);
    return false;
  }
  // A model command whose OK the host does for these inputs (mitcad#6002:
  // New Component in Its Own File); the host said why when it did nothing.
  if (runsModelCommands() && m_def.okBy) {
    if (const std::optional<bool> done = m_def.okBy(m_state, m_host)) {
      if (!*done) {
        qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
        return false;
      }
      if (m_def.describe) {
        qDebug().noquote() << m_def.describe(m_state, m_host);
      }
      qDebug().noquote() << QStringLiteral("Done %1").arg(m_def.name);
      finish(true);
      return true;
    }
  }
  // A component in a root with modelled bodies (mitcad#171).
  bool doneByMove = false;
  if (!askBeforeComponent(buildDefinition(m_state), doneByMove)) {
    qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
    return false;
  }
  if (doneByMove) {
    m_host.refreshScene();
    qDebug().noquote() << QStringLiteral("Done %1").arg(m_def.name);
    finish(true);
    return true;
  }
  if (m_def.accept) {
    return acceptCommand();
  }
  if (runsModelCommands()) {
    const Built built = buildDefinition(m_state);
    const QString label = built.def.value(QStringLiteral("label")).toString(m_def.name);
    const int commandsDepth = undoDepth();
    const QJsonArray commands = built.def.value(QStringLiteral("commands")).toArray();
    QJsonObject answer;
    if (!(then ? m_host.runCommandsAnswered(commands, label, answer) : m_host.runCommands(commands, label))) {
      // The model's refusal in words in the panel's own message area, as
      // its own checks are; the panel stays open (mitcad#2285).
      if (m_host.lastCancelled()) {
        qDebug().noquote() << QStringLiteral("%1: OK cancelled").arg(m_def.name);
      } else if (const QString refusal = m_host.lastError(); !refusal.isEmpty()) {
        showPanelMessage(refusal, NoticeLevel::Error);
        qDebug().noquote() << QStringLiteral("%1: OK refused by the model: %2")
                                  .arg(m_def.name, logname::text(QString(refusal).replace(QLatin1Char('\n'), QLatin1Char(' '))));
      }
      return false;
    }
    giveName(commandsDepth); // the panel's name field (mitcad#6699)
    // A model command that edits a feature (mitcad#1939: Flat Pack,
    // Standard Box): the timeline rolled forward again, and its roll-back,
    // the change and the roll-forward one undo step, as a feature's edit.
    if (m_markerMoved && !m_editUid.isEmpty() && m_startDepth >= 0) {
      rollForward();
      if (undoDepth() > m_startDepth + 1) {
        m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                           {QStringLiteral("depth"), m_startDepth},
                           {QStringLiteral("label"), label}});
      }
    }
    if (m_def.describe) {
      qDebug().noquote() << m_def.describe(m_state, m_host);
    }
    // The warnings its preview of the same commands gave, on the status
    // line (mitcad#5983: as a placing's).
    const QStringList warnings = m_def.previewModelWarnings && m_modelPreviewKey == compactJson(built.def)
                                     ? m_modelPreviewWarnings
                                     : QStringList();
    qDebug().noquote() << QStringLiteral("Done %1").arg(m_def.name);
    if (then) {
      finishOkThen(built, answer);
    }
    finish(true);
    if (!warnings.isEmpty()) {
      m_host.showWarning(warnings.join(QLatin1Char(' ')));
      qDebug().noquote() << QStringLiteral("Done %1 with warnings: %2")
                                .arg(m_def.name, logname::text(warnings.join(QStringLiteral("; "))));
    }
    return true;
  }
  if (m_def.sketchCommand) {
    if (m_appliedDepth < 0) {
      // Its preview was cancelled, or shown as a preview only
      // (previewAsNew): OK applies it now.
      m_shownKey.clear();
      showSketchPreview(buildDefinition(m_state), true);
      if (m_appliedDepth < 0) {
        qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
        return false;
      }
    }
    // The preview made it already: one undo step for all of it.
    const int depth = m_appliedDepth;
    m_appliedDepth = -1;
    if (undoDepth() > depth + 1) {
      m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                         {QStringLiteral("depth"), depth},
                         {QStringLiteral("label"), sketchStepLabel()}});
    }
    giveName(depth); // the panel's name field (mitcad#6699)
    if (m_def.describe) {
      qDebug().noquote() << m_def.describe(m_state, m_host);
    }
    qDebug().noquote() << QStringLiteral("Added %1").arg(m_def.name);
    finish(true);
    return true;
  }
  const Built built = buildDefinition(m_state);
  const QString description =
      m_def.describe && m_def.describeBefore && !isEditing() ? m_def.describe(m_state, m_host) : QString();
  settleVisibility(); // the edit stays one undo step after them (mitcad#295)
  if (!rollForward(true)) {
    qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
    return false;
  }
  // (A command of its own changes no body: Drive Joint, mitcad#7018.)
  const QJsonObject before = m_def.previewedCommand ? QJsonObject() : bodyVolumes();
  QJsonObject command = addFeatureCommand(built);
  if (isEditing()) {
    command = {{QStringLiteral("cmd"), QStringLiteral("edit_feature")},
               {QStringLiteral("uid"), m_editUid},
               {QStringLiteral("def"), built.def}};
    // The edit's own options (mitcad#4634: a plane's or axis's display_size).
    if (m_def.editOptions) {
      m_def.editOptions(command, m_state);
    }
  }
  if (built.more.isEmpty() || isEditing()) {
    addName(command); // the panel's name field (mitcad#6699)
  }
  const int addDepth = undoDepth();
  QJsonObject result;
  // The first of a batch is followed by its others (addFurther).
  const bool batch = !isEditing() && !built.more.isEmpty();
  if (!(batch ? m_host.runCommandStep(command, &result) : m_host.runCommand(command, &result))) {
    if (m_host.lastCancelled()) {
      qDebug().noquote() << QStringLiteral("%1: OK cancelled").arg(m_def.name);
    }
    if (isEditing() && m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("set_marker")},
                                          {QStringLiteral("position"), m_markerPosition}})) {
      m_markerMoved = true;
    }
    return false;
  }
  if (m_def.describe && !isEditing()) {
    qDebug().noquote() << (m_def.describeBefore ? description : m_def.describe(m_state, m_host));
  }
  if (m_def.previewedCommand) {
    qDebug().noquote() << QStringLiteral("Added %1").arg(m_def.name);
    finish(true);
    return true;
  }
  qDebug().noquote() << (isEditing()
                             ? QStringLiteral("Edited %1").arg(m_editUid)
                             : QStringLiteral("Added %1 as %2")
                                   .arg(m_def.name, result.value(QStringLiteral("uid")).toString()));
  logCreatedParameters(result);
  logVolumes(before);
  // Its Suppress in the same undo step (mitcad#2293).
  followSuppressInput(isEditing() ? m_editUid : result.value(QStringLiteral("uid")).toString(), addDepth);
  runAlsoOnOk(addDepth);
  // The rest of a batch (mitcad#2670: an axis through each round face),
  // one undo step with the first; a refusal takes the whole batch back.
  if (!isEditing() && !addFurther(built, addDepth)) {
    m_okAgain = false;
    qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
    return false;
  }
  finish(true);
  return true;
}

bool CommandSession::addFurther(const Built& built, int depth) {
  if (built.more.isEmpty()) {
    return true;
  }
  // The undo step's name as the first feature's add gave it.
  QString label;
  try {
    label = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
                .value(QStringLiteral("undo"))
                .toString();
  } catch (const std::exception&) {
    label = m_def.name;
  }
  for (qsizetype index = 0; index < built.more.size(); ++index) {
    const QJsonObject& definition = built.more.at(index);
    QJsonObject result;
    if (!m_host.runCommandStep(addFeatureCommand(Built::of(definition)), &result)) { // merge_undo follows
      const bool cancelled = m_host.lastCancelled();
      // Named by the body it is about (mitcad#3829).
      const QString refusal = namedFailure(built, static_cast<int>(index) + 1, m_host.lastError());
      // Nothing of the batch stays: the design as it was before OK.
      undoSteps(depth).rollBack();
      m_host.refreshScene();
      if (cancelled) {
        qDebug().noquote() << QStringLiteral("%1: OK cancelled; the batch taken back").arg(m_def.name);
      } else {
        if (!refusal.isEmpty()) {
          showPanelMessage(refusal, NoticeLevel::Error);
        }
        qDebug().noquote() << QStringLiteral("%1: OK refused by the model, the batch taken back: %2")
                                  .arg(m_def.name, logname::text(QString(refusal).replace(QLatin1Char('\n'), QLatin1Char(' '))));
      }
      // The picks stay for a correction; the preview is shown again.
      m_shownKey.clear();
      schedulePreview(0);
      return false;
    }
    if (m_def.describe && !m_def.describeBefore) {
      qDebug().noquote() << m_def.describe(m_state, m_host);
    }
    qDebug().noquote() << QStringLiteral("Added %1 as %2")
                              .arg(m_def.name, result.value(QStringLiteral("uid")).toString());
  }
  if (undoDepth() > depth + 1) {
    m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                       {QStringLiteral("depth"), depth},
                       {QStringLiteral("label"), label}});
  }
  qDebug().noquote() << QStringLiteral("%1: %2 features added as one undo step")
                            .arg(m_def.name)
                            .arg(built.more.size() + 1);
  return true;
}

bool CommandSession::commitAgain() {
  m_okAgain = takesOkAgain();
  if (m_okAgain && isEditing()) {
    qDebug().noquote() << QStringLiteral("%1: Shift+click on OK in the edit, a copy after it").arg(m_def.name);
  } else if (m_okAgain) {
    qDebug().noquote() << QStringLiteral("%1: Shift+click on OK, the next one after it").arg(m_def.name);
  }
  const bool done = commit();
  if (!done) {
    m_okAgain = false;
  }
  return done;
}

bool CommandSession::copyEdited() {
  m_okAgain = false;
  if (m_done || m_cancelRequested || m_committing || !m_def.copiesEdit(m_state)) {
    return false;
  }
  const QString edited = std::exchange(m_editUid, QString());
  // An edit in place rolled nothing back and applied nothing: there is
  // nothing to take back. A name typed for the edited feature goes with it.
  m_editedType.clear();
  m_name = FeatureName();
  m_nameKey.clear();
  m_state.setStartsNewFeature(true);
  m_def.editCopy.begin(m_state, m_host);
  qDebug().noquote() << QStringLiteral("%1: the edit of %2 left as it was, a copy of it next").arg(m_def.name, edited);
  emit editBecameNew(edited);
  // What the edit's preview left out stands where it is again.
  setPreviewHides({});
  m_presenter->editBecameNew();
  startNext();
  refreshFeatureName(QJsonObject());
  return true;
}

void CommandSession::followSuppressInput(const QString& uid, int depth) {
  if (m_def.suppressInput.isEmpty() || uid.isEmpty()) {
    return;
  }
  const bool wanted = m_state.checked(m_def.suppressInput);
  QString label;
  try {
    const bool now = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("feature")},
                                         {QStringLiteral("uid"), uid}})
                         .value(QStringLiteral("suppressed"))
                         .toBool();
    if (now == wanted) {
      return;
    }
    label = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
                .value(QStringLiteral("undo"))
                .toString();
  } catch (const std::exception&) {
    return; // the feature is there as added; its light stays as it was
  }
  if (!m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("suppress_feature")},
                          {QStringLiteral("uid"), uid},
                          {QStringLiteral("suppressed"), wanted}})) {
    return;
  }
  if (undoDepth() > depth + 1 && !label.isEmpty()) {
    m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                       {QStringLiteral("depth"), depth},
                       {QStringLiteral("label"), label}});
  }
  qDebug().noquote() << QStringLiteral("%1: %2 %3").arg(m_def.name, uid,
                                                        wanted ? QStringLiteral("suppressed")
                                                               : QStringLiteral("no longer suppressed"));
}

void CommandSession::runAlsoOnOk(int depth) {
  const QJsonArray commands = m_def.alsoOnOk ? m_def.alsoOnOk(m_state, m_host) : QJsonArray();
  if (commands.isEmpty()) {
    return;
  }
  // The step's name as the feature's own command gave it.
  QString label;
  if (undoDepth() > depth) {
    try {
      label = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("document")}})
                  .value(QStringLiteral("undo"))
                  .toString();
    } catch (const std::exception&) {
      // The command's name then.
    }
  }
  if (label.isEmpty()) {
    label = m_def.name;
  }
  if (!m_host.runCommands(commands, label)) {
    return; // the host said why; the feature is there as added
  }
  if (undoDepth() > depth + 1) {
    m_host.runCommand({{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                       {QStringLiteral("depth"), depth},
                       {QStringLiteral("label"), label}});
  }
}

bool CommandSession::askBeforeComponent(const Built& built, bool& done) {
  done = false;
  m_addTo.clear();
  if (isEditing() || m_def.sketchCommand || m_def.inspect || m_def.accept || !built.error.isEmpty()) {
    return true;
  }
  ComponentRequest request;
  bool makes = false;
  if (runsModelCommands()) {
    for (const QJsonValue& value : built.def.value(QStringLiteral("commands")).toArray()) {
      const QJsonObject command = value.toObject();
      const QString name = command.value(QStringLiteral("cmd")).toString();
      if (name == QStringLiteral("create_component")) {
        makes = true;
        request.kind = ComponentRequest::Kind::NewComponent;
      } else if (name == QStringLiteral("components_from_bodies")) {
        makes = true;
        request.kind = ComponentRequest::Kind::FromBodies;
        request.bodies = command.value(QStringLiteral("bodies")).toArray();
      } else if (name == QStringLiteral("clone_body")) {
        // Clone Body (mitcad#3834) makes a component in the active one,
        // where its body is: asked as New Component is, so that Continue
        // as Is keeps the source's features where they are.
        makes = true;
        request.kind = ComponentRequest::Kind::NewComponent;
      }
    }
  } else {
    // (New Components asks once for all it makes, mitcad#7513.)
    const QString operation = built.def.value(QStringLiteral("operation")).toString();
    makes = operation == QStringLiteral("new_component") || operation == QStringLiteral("new_components") ||
            built.def.value(QStringLiteral("new_component")).toBool();
    request.kind = ComponentRequest::Kind::Feature;
  }
  if (!makes) {
    return true;
  }
  try {
    request.parent = m_host.queryObject({{QStringLiteral("query"), QStringLiteral("components")}})
                         .value(QStringLiteral("active"))
                         .toString();
  } catch (const std::exception&) {
    return true;
  }
  HybridModel model;
  model.query = [this](const QJsonObject& query) { return m_host.queryObject(query); };
  model.run = [this](const QJsonObject& command, QJsonObject* result) { return m_host.runCommand(command, result); };
  const ComponentAnswer answer = askHybridAssembly(m_host.viewer().window(), model, request);
  switch (answer.outcome) {
  case ComponentAnswer::Outcome::Cancel:
    return false;
  case ComponentAnswer::Outcome::Done:
    done = true;
    return true;
  case ComponentAnswer::Outcome::Proceed:
    break;
  }
  if (!answer.moved.isEmpty() && request.kind == ComponentRequest::Kind::Feature) {
    // What the feature uses went into the new component: it goes there too.
    try {
      const QJsonArray components =
          m_host.queryObject({{QStringLiteral("query"), QStringLiteral("feature_references")},
                              {QStringLiteral("def"), built.def}})
              .value(QStringLiteral("components"))
              .toArray();
      if (components.contains(answer.moved)) {
        m_addTo = answer.moved;
        qDebug().noquote() << QStringLiteral("%1 goes into %2 with what it uses").arg(m_def.name, m_addTo);
      }
    } catch (const std::exception&) {
      // Added where the user is, the model says what it misses.
    }
  }
  m_host.refreshScene();
  return true;
}

QJsonObject CommandSession::addFeatureCommand(const Built& built) const {
  if (m_def.previewedCommand) {
    return built.def; // a command of its own (mitcad#7018: Drive Joint)
  }
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("add_feature")}, {QStringLiteral("def"), built.def}};
  if (!m_addTo.isEmpty()) {
    command.insert(QStringLiteral("component"), m_addTo);
  }
  // The command's own options (mitcad#1632: Thread's fit_faces).
  if (m_def.addOptions) {
    m_def.addOptions(command, m_state);
  }
  return command;
}

bool CommandSession::acceptCommand() {
  // Asked of the model only where a feature may be named: an application
  // panel's OK may run while a job computes the design (okWhileBusy).
  const bool names = !m_name.toGive().isEmpty();
  const int depth = names ? undoDepth() : 0;
  if (!m_def.accept(m_state, m_host)) {
    qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
    return false;
  }
  if (names) {
    giveName(depth); // the panel's name field (mitcad#6699)
  }
  qDebug().noquote() << QStringLiteral("Done %1").arg(m_def.name);
  finish(true);
  return true;
}

bool CommandSession::applyCommand() {
  QString message;
  bool error = false;
  if (!previewReady(message, error)) {
    showPanelMessage(message, error ? NoticeLevel::Error : NoticeLevel::Hint);
    qDebug().noquote() << QStringLiteral("%1: OK refused: %2").arg(m_def.name, logname::text(message));
    return false;
  }
  if (m_failed) {
    // The inspection showed what the model would refuse.
    qDebug().noquote() << QStringLiteral("%1: OK refused").arg(m_def.name);
    return false;
  }
  if (m_inspectionAsks) {
    // The inspection still waits for an input (mitcad#2819).
    qDebug().noquote() << QStringLiteral("%1: OK refused: it asks for an input").arg(m_def.name);
    return false;
  }
  if (!m_inspectionWaits.isEmpty()) {
    // Enter while what it applies is still being made (mitcad#6519): done
    // once it is there (setInspectionWaits), as during a preview.
    waitToCommit(false); // no third button on a panel that applies
    qDebug().noquote() << QStringLiteral("%1: OK waits: %2").arg(m_def.name, m_inspectionWaits);
    return true;
  }
  // What the preview left out is shown again before the model changes
  // (mitcad#4533: Mount Component's component, drawn where Mount puts it
  // by the change's own redraw); a refused OK keeps the preview as it was.
  const QStringList hides = m_previewHides;
  const QStringList unhighlighted = m_previewUnhighlighted;
  setPreviewHides({});
  const bool names = !m_name.toGive().isEmpty(); // mitcad#6699
  const int depth = names ? undoDepth() : 0;
  if (!m_def.apply(m_state, m_host)) {
    qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
    if (!m_done && m_presenter) {
      setPreviewHides(hides, unhighlighted);
    }
    if (m_presenter) {
      m_presenter->refresh(m_state);
    }
    return false;
  }
  if (names) {
    giveName(depth); // the panel's name field
  }
  if (m_def.describe) {
    qDebug().noquote() << m_def.describe(m_state, m_host);
  }
  // A Shift + click on OK of a panel that keeps itself for the next one
  // (CommandDef::okAgainKeepsPanel, mitcad#4533).
  const bool keep = m_def.staysOpen() || (m_okAgain && m_def.okAgainKeepsPanel);
  if (!keep) {
    qDebug().noquote() << QStringLiteral("Done %1").arg(m_def.name);
    finish(true);
    return true;
  }
  m_okAgain = false;
  ScopedTiming next("command ready for the next"); // (mitcad#6088)
  // The next one, with the inputs as `apply` left them.
  ++m_applied;
  qDebug().noquote() << QStringLiteral("Applied %1 (%2)").arg(m_def.name).arg(m_applied);
  startNext();
  return true;
}

void CommandSession::startNext() {
  ++m_generation;
  m_shownKey.clear();
  m_failed = false;
  m_inspectionAsks = false;
  m_host.viewer().setPreview(TopoDS_Shape());
  clearCut(); // what it cut is applied (mitcad#6251)
  if (!isEditing()) {
    takeShownTargets(m_state, m_def, m_host); // with the body just made (mitcad#8054)
  }
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type == InputDef::Type::Value && std::isnan(m_state.value(slot.key))) {
      evaluate(slot.key);
    }
  }
  activateFirstNeeded();
  inputsChanged();
}

bool CommandSession::cycleChoice(bool inView, bool repeated) {
  if (m_done || m_presenter == nullptr || !m_presenter->actions().choiceChanged) {
    return false;
  }
  for (const Slot& slot : slotsOf(true)) {
    const InputDef& input = *slot.def;
    // The active selection's next pick (InputDef::tabPicks, mitcad#857):
    // shown in its colour, taken by Enter.
    if (input.type == InputDef::Type::Selection && input.tabPicks && slot.key == m_active &&
        m_presenter->inputEnabled(slot.key)) {
      const Selection picks = input.tabPicks(scopeOf(slot));
      if (picks.isEmpty()) {
        continue;
      }
      if (m_host.modelBusy()) {
        // As a pick from the view: once the job is done, not reading the
        // document from the key's handling now (mitcad#1360).
        inputAction([this] { cycleChoice(); });
        return true;
      }
      const Selection& now = m_state.items(slot.key);
      const qsizetype at = now.isEmpty() ? -1 : picks.indexOf(now.first());
      const SelectionItem next = picks.at((at + 1) % picks.size());
      m_state.setItems(slot.key, {next});
      qDebug().noquote() << QStringLiteral("%1: Tab steps %2: %3").arg(m_def.name, input.label, next.logDescription());
      selectionChanged(slot.key);
      return true;
    }
    if (input.type != InputDef::Type::Choice || !m_presenter->inputEnabled(slot.key)) {
      continue;
    }
    // A cycle that follows the other inputs (mitcad#3654), else the fixed one.
    const QStringList cycle = input.tabCycleFor ? input.tabCycleFor(scopeOf(slot)) : input.tabCycle;
    if (cycle.isEmpty() || (input.tabInView && !inView)) {
      continue;
    }
    if (input.tabInView) {
      if (repeated) {
        return true; // held down: neither another step nor the next widget
      }
      if (m_host.modelBusy() || m_host.modelHeld()) {
        // Each press its own step, from the value the one before gives.
        inputAction([this] { cycleChoice(true); });
        return true;
      }
    }
    const qsizetype at = cycle.indexOf(m_state.choice(slot.key));
    const QString next = cycle.at((at + 1) % cycle.size());
    qDebug().noquote() << QStringLiteral("%1: Tab steps %2").arg(m_def.name, input.label);
    m_presenter->actions().choiceChanged(slot.key, next);
    return true;
  }
  return false;
}

bool CommandSession::reverseByKey(int key, bool probe, bool byPosition) {
  if (m_done || m_presenter == nullptr || !m_presenter->actions().checkChanged) {
    return false;
  }
  for (const Slot& slot : slotsOf(true)) {
    const InputDef& input = *slot.def;
    if (input.viewKey != 0 && input.viewKey == key && input.type == InputDef::Type::Choice) {
      // A choice: its next option, the first after the last (mitcad#7161).
      if (!m_presenter->inputEnabled(slot.key) || !m_presenter->actions().choiceChanged) {
        continue;
      }
      const CommandState scope = scopeOf(slot);
      const auto options = input.choicesFor ? input.choicesFor(scope) : input.choices;
      if (options.size() < 2) {
        continue;
      }
      if (!probe) {
        const QString now = m_state.choice(slot.key);
        qsizetype at = -1;
        for (qsizetype i = 0; i < options.size(); ++i) {
          if (options.at(i).first == now) {
            at = i;
          }
        }
        const QString next = options.at((at + 1) % options.size()).first;
        qDebug().noquote() << QStringLiteral("%1: %2 steps %3 to %4%5")
                                  .arg(m_def.name, QKeySequence(key).toString(QKeySequence::PortableText), input.label,
                                       next, byPosition ? QStringLiteral(" (by the key's position)") : QString());
        m_presenter->actions().choiceChanged(slot.key, next);
      }
      return true;
    }
    if (input.viewKey == 0 || input.viewKey != key ||
        (input.type != InputDef::Type::Check && input.type != InputDef::Type::Flip) ||
        !m_presenter->inputEnabled(slot.key)) {
      continue;
    }
    if (!probe) {
      qDebug().noquote() << QStringLiteral("%1: %2 reverses %3%4")
                                .arg(m_def.name, QKeySequence(key).toString(QKeySequence::PortableText), input.label,
                                     byPosition ? QStringLiteral(" (by the key's position)") : QString());
      m_presenter->actions().checkChanged(slot.key, !m_state.checked(slot.key));
    }
    return true;
  }
  return false;
}

bool CommandSession::eventFilter(QObject* watched, QEvent* event) {
  if (m_done || m_suspended) {
    return QObject::eventFilter(watched, event);
  }
  if (m_valueBox && m_typedFrom && watched == m_typedFrom.data() &&
      (event->type() == QEvent::KeyPress || event->type() == QEvent::KeyRelease)) {
    // Typed into the panel's field before the view's window took the
    // keyboard (typeAtHandle, mitcad#4142): the value editor's.
    QCoreApplication::sendEvent(m_valueBox, event);
    return true;
  }
  if (m_valueBox && watched == m_valueBox) {
    // A handle's value box (mitcad#656): Enter keeps what was typed, Esc
    // puts the value back; neither reaches the window's OK or Cancel.
    const auto* key = event->type() == QEvent::KeyPress || event->type() == QEvent::ShortcutOverride
                          ? static_cast<const QKeyEvent*>(event)
                          : nullptr;
    // The open list of the box's parameter tools has the keys first: Enter
    // takes its row, Esc closes it. Attached after the box's own filter it is
    // asked before that one, but not before the application's, which the
    // session is too for some commands (setPresenter).
    if (const ParameterField* tools = key != nullptr ? ParameterField::of(m_valueBox) : nullptr;
        tools != nullptr && tools->isOpen()) {
      return QObject::eventFilter(watched, event);
    }
    const bool closing = key != nullptr && (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter ||
                                            key->key() == Qt::Key_Escape);
    // Tab and Shift+Tab: the next or the previous field in the panel's
    // order, its box in the view if it has one (stepValueBox, mitcad#5623).
    const bool stepping = key != nullptr && (key->key() == Qt::Key_Tab || key->key() == Qt::Key_Backtab);
    if ((closing || stepping) && event->type() == QEvent::ShortcutOverride) {
      event->accept();
      return true;
    }
    if ((closing || stepping) && key->key() != Qt::Key_Escape && valueBoxRefuses()) {
      // Not a value (mitcad#1181): the box stays, in the error colour, and
      // nothing changes; Esc puts the value back.
      qDebug().noquote() << QStringLiteral("Value box %1 %2 refused: %3")
                                .arg(m_def.name, m_valueBoxKey, logname::text(m_valueBox->text()));
      return true;
    }
    if (closing) {
      // The panel's field goes on with the keyboard (mitcad#3828).
      closeValueBox(key->key() != Qt::Key_Escape, true);
      return true;
    }
    if (stepping) {
      stepValueBox(key->key() == Qt::Key_Backtab || key->modifiers().testFlag(Qt::ShiftModifier));
      return true;
    }
    // Up and Down step a plain value as the panel's field does
    // (mitcad#2327, ParameterField's rules): the box keeps the keys, so the
    // view's arrow keys (mitcad#1211) and other shortcuts do not fire.
    if (key != nullptr) {
      QString how;
      if (const double by = ParameterField::keyStep(key->key(), key->modifiers(), &how); by != 0.0) {
        if (event->type() == QEvent::ShortcutOverride) {
          event->accept();
        } else {
          stepBoxValue(by, how);
        }
        return true;
      }
    }
    // The wheel over the box steps it while it has the keyboard, a notch a
    // step; the view under it does not zoom meanwhile.
    if (event->type() == QEvent::Wheel) {
      auto* wheel = static_cast<QWheelEvent*>(event);
      if (m_valueBox->hasFocus()) {
        const QPoint turned = wheel->angleDelta();
        // Shift with a mouse wheel comes sideways on some systems (macOS).
        const std::optional<double> by = ParameterField::wheelStep(turned.y() != 0 ? turned.y() : turned.x(),
                                                                   wheel->modifiers(), m_valueBoxWheel);
        if (by && *by != 0.0) {
          stepBoxValue(*by, QStringLiteral("wheel"));
        }
      }
      wheel->accept();
      return true;
    }
    if (event->type() == QEvent::FocusOut) {
      // Kept open while its own parameter tools have the keyboard: the
      // list, Add User Parameter… or Edit Formula (mitcad#3828), a menu,
      // or another window; the box has it back when they close.
      const auto reason = static_cast<const QFocusEvent*>(event)->reason();
      QTimer::singleShot(0, this, [this, reason, box = QPointer<QLineEdit>(m_valueBox)] {
        if (!box || box != m_valueBox || box->hasFocus()) {
          return;
        }
        // Its own handle pressed and dragged: the view took the keyboard
        // with the press; the box has it back after the release
        // (mitcad#4638).
        if (m_valueBoxHeld) {
          qDebug().noquote() << QStringLiteral("Value box %1 %2 kept open through the drag")
                                    .arg(m_def.name, m_valueBoxKey);
          return;
        }
        const ParameterField* tools = ParameterField::of(box);
        if ((tools != nullptr && tools->isOpen()) || reason == Qt::PopupFocusReason ||
            reason == Qt::ActiveWindowFocusReason || QApplication::activeModalWidget() != nullptr ||
            QApplication::activePopupWidget() != nullptr) {
          qDebug().noquote() << QStringLiteral("Value box %1 %2 kept open").arg(m_def.name, m_valueBoxKey);
          return;
        }
        closeValueBox(true);
      });
    }
    return QObject::eventFilter(watched, event);
  }
  QWidget* viewer = &m_host.viewer();
  // The value box open (mitcad#3828): a press in the view outside it keeps
  // what was typed and does nothing else, its release with it.
  if (watched == viewer && (event->type() == QEvent::MouseButtonPress || event->type() == QEvent::MouseButtonDblClick) &&
      m_valueBox && static_cast<const QMouseEvent*>(event)->button() == Qt::LeftButton) {
    if (valueBoxViewPress(*static_cast<const QMouseEvent*>(event))) {
      return true;
    }
  }
  if (watched == viewer && event->type() == QEvent::MouseButtonRelease && m_valueBoxSwallowRelease &&
      static_cast<const QMouseEvent*>(event)->button() == Qt::LeftButton) {
    m_valueBoxSwallowRelease = false;
    if (!m_valueBox) {
      m_valueBoxViewFilter.remove();
    }
    return true;
  }
  // What a click on the item under the pointer does (InputDef::routed).
  if (event->type() == QEvent::ToolTip && watched == viewer) {
    const auto* help = static_cast<const QHelpEvent*>(event);
    if (showRoutedTip(help->pos(), help->globalPos())) {
      return true;
    }
  }
  if (event->type() == QEvent::MouseMove && m_cursorBox && watched == viewer) {
    // The value box follows the cursor over the view (mitcad#375).
    moveCursorBox(static_cast<const QMouseEvent*>(event)->position().toPoint());
  }
  if (auto* over = qobject_cast<QWidget*>(watched); over != nullptr && (over == viewer || viewer->isAncestorOf(over))) {
    if (event->type() == QEvent::MouseMove || event->type() == QEvent::MouseButtonPress) {
      m_pointerOverView = true;
    } else if (event->type() == QEvent::Leave && over == viewer) {
      m_pointerOverView = false;
    }
  }
  if (m_def.undo && (event->type() == QEvent::KeyPress || event->type() == QEvent::ShortcutOverride)) {
    // The Undo key takes the session's last change back (mitcad#1713, as in
    // sketch editing) anywhere in the window, unless a field is being typed
    // in (its own undo).
    const auto* key = static_cast<const QKeyEvent*>(event);
    auto* widget = qobject_cast<QWidget*>(watched);
    const auto* field = qobject_cast<const QLineEdit*>(widget);
    // A non-Latin layout's key at the Undo key's place too (mitcad#5001).
    if (matchesByPosition(*key, QKeySequence::Undo) && widget != nullptr && widget->window() == viewer->window() &&
        (field == nullptr || !field->isModified()) && !widget->inherits("QTextEdit") &&
        !widget->inherits("QPlainTextEdit") &&
        QApplication::activePopupWidget() == nullptr && QApplication::activeModalWidget() == nullptr) {
      if (event->type() == QEvent::ShortcutOverride) {
        event->accept(); // the window's Undo does not take it
        return true;
      }
      undo();
      return true;
    }
  }
  if (m_def.backspace && (event->type() == QEvent::KeyPress || event->type() == QEvent::ShortcutOverride)) {
    // Backspace takes the command's last click back (mitcad#1713) while
    // the pointer is over the view, unless a field is being typed in: a
    // value field that only got the keyboard by itself is none.
    const auto* key = static_cast<const QKeyEvent*>(event);
    auto* widget = qobject_cast<QWidget*>(watched);
    const auto* field = qobject_cast<const QLineEdit*>(widget);
    if (key->key() == Qt::Key_Backspace &&
        (key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers() &&
        widget != nullptr && widget->window() == viewer->window() && (viewer->underMouse() || m_pointerOverView) &&
        (field == nullptr || !field->isModified()) && !widget->inherits("QTextEdit") &&
        !widget->inherits("QPlainTextEdit") && QApplication::activePopupWidget() == nullptr &&
        QApplication::activeModalWidget() == nullptr) {
      if (event->type() == QEvent::ShortcutOverride) {
        event->accept(); // no shortcut takes it (Delete's Backspace on macOS)
        return true;
      }
      if (backspace()) {
        return true;
      }
    }
  }
  if (event->type() == QEvent::KeyPress || event->type() == QEvent::ShortcutOverride) {
    // A check's own key (InputDef::viewKey, mitcad#3654: Connector's F
    // flips it) while the pointer is over the view, unless a field is
    // being typed in, before the window's shortcut of that key.
    const auto* key = static_cast<const QKeyEvent*>(event);
    auto* widget = qobject_cast<QWidget*>(watched);
    const auto* field = qobject_cast<const QLineEdit*>(widget);
    if ((key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers() &&
        !key->isAutoRepeat() && widget != nullptr && widget->window() == viewer->window() &&
        (viewer->underMouse() || m_pointerOverView) && (field == nullptr || !field->isModified()) &&
        !widget->inherits("QTextEdit") && !widget->inherits("QPlainTextEdit") &&
        QApplication::activePopupWidget() == nullptr && QApplication::activeModalWidget() == nullptr &&
        (reverseByKey(key->key(), event->type() == QEvent::ShortcutOverride) ||
         // A key of a non-Latin layout: the Latin key at its place
         // (mitcad#5001, KeyPosition).
         (keyAtPosition(*key) != 0 &&
          reverseByKey(keyAtPosition(*key), event->type() == QEvent::ShortcutOverride, true)))) {
      if (event->type() == QEvent::ShortcutOverride) {
        event->accept(); // the window's shortcut of the key does not take it
      }
      return true;
    }
  }
  if (event->type() == QEvent::KeyPress || event->type() == QEvent::ShortcutOverride) {
    // Delete is OK while the input taking the picks says so (mitcad#3366:
    // Remove Region's picked triangles), unless a field is being typed in;
    // otherwise it goes on as before (InputDef::deleteApplies).
    const auto* key = static_cast<const QKeyEvent*>(event);
    if (key->key() == Qt::Key_Delete &&
        (key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::KeyboardModifiers()) {
      auto* widget = qobject_cast<QWidget*>(watched);
      const auto* field = qobject_cast<const QLineEdit*>(widget);
      const InputDef* input = m_done ? nullptr : activeInput();
      if (input != nullptr && input->deleteApplies && input->deleteApplies(m_state) && widget != nullptr &&
          widget->window() == viewer->window() && field == nullptr && !widget->inherits("QTextEdit") &&
          !widget->inherits("QPlainTextEdit") && !widget->inherits("QAbstractSpinBox") &&
          QApplication::activePopupWidget() == nullptr && QApplication::activeModalWidget() == nullptr) {
        if (event->type() == QEvent::ShortcutOverride) {
          event->accept(); // no shortcut takes it
          return true;
        }
        qDebug().noquote() << QStringLiteral("%1 %2: Delete applies").arg(m_def.name, input->label);
        commit();
        return true;
      }
    }
  }
  if (event->type() == QEvent::KeyPress) {
    const auto* key = static_cast<const QKeyEvent*>(event);
    auto* widget = qobject_cast<QWidget*>(watched);
    const Qt::KeyboardModifiers modifiers = key->modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier);
    if (key->key() == Qt::Key_Tab && modifiers == Qt::KeyboardModifiers() &&
        widget != nullptr && widget->window() == viewer->window() &&
        QApplication::activePopupWidget() == nullptr && QApplication::activeModalWidget() == nullptr &&
        cycleChoice(watched == viewer && viewer->hasFocus(), key->isAutoRepeat())) {
      return true;
    }
    // A number typed while the view has the keyboard goes into the box at
    // the cursor, as a sketch tool's value boxes take it.
    const QString typed = key->text();
    if (m_cursorBox && m_cursorBox->isVisible() && watched == viewer && typed.size() == 1 &&
        (typed.at(0).isDigit() || typed == QStringLiteral(".") || typed == QStringLiteral(",") ||
         typed == QStringLiteral("-")) &&
        m_presenter != nullptr && m_presenter->actions().textEdited) {
      m_cursorBox->setFocus();
      m_cursorBox->setText(typed);
      m_presenter->actions().textEdited(m_cursorKey, typed);
      return true;
    }
  }
  return QObject::eventFilter(watched, event);
}

void CommandSession::createCursorBox() {
  if (m_host.asynchronousCommands()) {
    return; // the AppKit frontend: its own controls only
  }
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type == InputDef::Type::Value && slot.def->cursorBox) {
      m_cursorKey = slot.key;
      break;
    }
  }
  if (m_cursorKey.isEmpty()) {
    return;
  }
  auto* box = new QLineEdit(&m_host.viewer());
  box->setObjectName(QStringLiteral("cursorValueBox"));
  box->setFixedWidth(120);
  // It takes no mouse input: it follows the cursor only while the view gets
  // the moves, so a move that lands on it (a jump down and to the right)
  // went to the box instead, which then stayed, and a click there picked
  // nothing in the view (mitcad#740). The keyboard reaches it as before:
  // typing over the view focuses it (eventFilter).
  box->setAttribute(Qt::WA_TransparentForMouseEvents);
  box->hide();
  connect(box, &QLineEdit::textEdited, this, [this](const QString& text) {
    if (!m_done && m_presenter != nullptr && m_presenter->actions().textEdited) {
      m_presenter->actions().textEdited(m_cursorKey, text);
    }
  });
  m_cursorBox = box;
  setCursorKey(m_cursorKey);
}

void CommandSession::setCursorKey(const QString& key) {
  m_cursorKey = key;
  if (!m_cursorBox) {
    return;
  }
  if (const auto slot = slotOf(key)) {
    //: %1 a field's label, %2 a key's name: "Distance: type a value; Enter confirms, Esc closes".
    m_cursorBox->setToolTip(tr("%1: type a value; Enter confirms, %2 closes")
                                .arg(slot->def->label, QKeySequence(Qt::Key_Escape).toString(QKeySequence::NativeText)));
  }
  if (!m_cursorBox->hasFocus()) {
    m_cursorBox->setText(m_state.text(key));
  }
  qDebug().noquote() << QStringLiteral("Cursor box %1 shows %2").arg(m_def.name, key);
}

void CommandSession::moveCursorBox(const QPoint& at) {
  if (!m_cursorBox) {
    return;
  }
  const QWidget* viewer = &m_host.viewer();
  const QSize size = m_cursorBox->sizeHint().expandedTo(QSize(m_cursorBox->width(), 0));
  const int x = std::clamp(at.x() + 18, 0, std::max(0, viewer->width() - size.width()));
  const int y = std::clamp(at.y() + 18, 0, std::max(0, viewer->height() - size.height()));
  m_cursorBox->move(x, y);
  m_cursorBox->setProperty("placed", true);
  updateCursorBox();
}

void CommandSession::updateCursorBox() {
  if (!m_cursorBox || m_done) {
    return;
  }
  // A hidden input's box goes to the first shown one that has a box.
  if (const auto now = slotOf(m_cursorKey); !now || !isShown(*now)) {
    for (const Slot& other : slotsOf(false)) {
      if (other.def->type == InputDef::Type::Value && other.def->cursorBox && other.key != m_cursorKey &&
          isShown(other)) {
        setCursorKey(other.key);
        break;
      }
    }
  }
  const auto slot = slotOf(m_cursorKey);
  const bool shown = slot && isShown(*slot) && m_cursorBox->property("placed").toBool();
  QString text = m_state.text(m_cursorKey);
  const QString reported =
      m_shownReport.value(QStringLiteral("cursor")).toObject().value(m_cursorKey).toString();
  if (!reported.isEmpty()) {
    text = reported;
  }
  if (!m_cursorBox->hasFocus() && m_cursorBox->text() != text) {
    m_cursorBox->setText(text);
  }
  if (m_cursorBox->isVisible() != shown) {
    m_cursorBox->setVisible(shown);
    if (shown) {
      m_cursorBox->raise();
    }
  }
  const QString logged = shown ? m_cursorBox->text() : QString();
  if (shown && logged != m_loggedCursorBox) {
    const QPoint at = m_cursorBox->mapTo(m_cursorBox->window(), m_cursorBox->rect().center());
    qDebug().noquote() << QStringLiteral("Cursor box %1 %2: %3 at %4,%5")
                              .arg(m_def.name, m_cursorKey, logged)
                              .arg(at.x())
                              .arg(at.y());
  }
  m_loggedCursorBox = logged;
}

bool CommandSession::answerMissing() const {
  if (!m_def.okNeedsAnswer) {
    return false;
  }
  QString message;
  bool error = false;
  return !previewReady(message, error) || m_failed || m_inspectionAsks;
}

bool CommandSession::keepAnalysis() {
  const Built built = m_def.build(m_state, m_host);
  if (!built.error.isEmpty()) {
    // Nothing to keep (no plane picked): OK closes the panel all the same.
    m_host.showSection(m_sectionBefore);
    return true;
  }
  const QString name = m_analysis.value(QStringLiteral("name")).toString();
  QJsonObject command =
      name.isEmpty() ? QJsonObject{{QStringLiteral("cmd"), QStringLiteral("add_analysis")},
                                   {QStringLiteral("def"), built.def}}
                     : QJsonObject{{QStringLiteral("cmd"), QStringLiteral("edit_analysis")},
                                   {QStringLiteral("name"), name},
                                   {QStringLiteral("def"), built.def}};
  // Edited, it is shown; an analysis not drawn (Interference, mitcad#2664)
  // is never shown.
  if (!name.isEmpty() && m_def.keepsSection) {
    command.insert(QStringLiteral("visible"), true);
  }
  QJsonObject result;
  if (!m_host.runCommand(command, &result)) {
    qDebug().noquote() << QStringLiteral("%1: OK not done").arg(m_def.name);
    return false;
  }
  m_analysisKept = true;
  qDebug().noquote() << (name.isEmpty() ? QStringLiteral("Kept %1 as %2")
                                              .arg(m_def.name, result.value(QStringLiteral("name")).toString())
                                        : QStringLiteral("Edited analysis %1").arg(name));
  return true;
}

void CommandSession::cancel() {
  m_okAgain = false; // Cancel never opens the command again (mitcad#2670)
  if (m_host.asynchronousCommands()) {
    cancelAsync();
    return;
  }
  if (m_done) {
    return;
  }
  if (m_host.modelBusy()) {
    if (!m_cancelRequested) {
      // The clicks the view keeps for the job's end were this command's
      // (mitcad#7012): taken then, they would select after it.
      m_host.viewer().dropSuspendedClicks();
      m_cancelRequested = true;
      m_commitRequested = false;
      ++m_generation;
      ++m_structureGeneration;
      m_pendingNumbers.clear();
      m_previewTimer.stop();
      m_host.cancelModelJob();
      m_host.whenIdle(this, [this] { cancel(); });
    }
    return;
  }
  m_cancelRequested = true;
  // Each step also when one before it failed (mitcad#8175): the panel closes.
  const auto step = [this](const char* what, const auto& run) {
    return endingStep(QStringLiteral("%1 cancelled, %2").arg(m_def.name, QLatin1String(what)), run);
  };
  step("the light bulbs", [this] { settleVisibility(); }); // they stay as the user set them (mitcad#295)
  step("what it inserted", [this] { takeBackInserted(); });
  bool forward = false;
  step("the timeline", [this, &forward] { forward = rollForward(); });
  if (!forward && m_host.modelBusy()) {
    // A job began meanwhile: the roll-back is not left behind, but taken away
    // once the model is idle.
    m_host.whenIdle(this, [this] { cancel(); });
    return;
  }
  if (!forward) {
    // Its computation was cancelled (or failed): the panel closes all the
    // same, and the roll-back is the last undo step.
    qDebug().noquote() << QStringLiteral("Command %1: the timeline stays rolled back").arg(m_def.name);
  }
  step("the sketch preview", [this] { takeBackSketchPreview(); });
  if (m_def.inspect) {
    step("the section", [this] { m_host.showSection(m_sectionBefore); });
  }
  if (m_applied > 0) {
    // Close of a command that repeats (mitcad#375): what it applied stays.
    qDebug().noquote() << QStringLiteral("Closed %1 after %2").arg(m_def.name).arg(m_applied);
    finish(true);
    return;
  }
  qDebug().noquote() << QStringLiteral("Command %1 cancelled").arg(m_def.name);
  finish(false);
}

void CommandSession::discard() {
  if (m_host.modelBusy()) {
    m_host.cancelModelJob();
    m_host.whenIdle(this, [this] { discard(); });
    return;
  }
  if (m_done) {
    return;
  }
  // resetCommandState discards the whole old document immediately after
  // this call; its checkpoint must not launch a job on that dying owner.
  m_checkpoint = QJsonValue();
  m_markerMoved = false;
  m_appliedDepth = -1;
  qDebug().noquote() << QStringLiteral("Command %1 cancelled").arg(m_def.name);
  finish(false);
}

bool CommandSession::focusValue(const QString& key) { return m_presenter != nullptr && m_presenter->focusValue(key); }

bool CommandSession::focusFirstValueOnOpen() {
  if (m_presenter == nullptr) {
    return false;
  }
  // The field may take the keyboard only once the panel is shown, after
  // this returns: its first focus counts as the session's too.
  m_openFocusPending = true;
  m_autoFocusing = true;
  const bool focused = m_presenter->focusFirstValue();
  m_autoFocusing = false;
  if (!focused) {
    m_openFocusPending = false;
  }
  return focused;
}

bool CommandSession::choose(const QString& key, const QString& value) {
  if (m_done || m_presenter == nullptr) {
    return false;
  }
  const auto slot = slotOf(key);
  if (slot && (slot->def->type == InputDef::Type::Text || slot->def->type == InputDef::Type::Value) &&
      m_presenter->actions().textEdited) {
    // A text written by a window beside the panel (mitcad#519: BUILD's
    // Openings window), as if typed; the panel shows it at its refresh. A
    // value worked out beside it likewise (mitcad#6169: Print Appearance's
    // Depth from the appearance's image).
    m_presenter->actions().textEdited(key, value);
    return true;
  }
  if (slot && slot->def->type == InputDef::Type::Check && m_presenter->actions().checkChanged) {
    // A check a saved setting shows (mitcad#4700: Project's box follows
    // Preferences › Sketch), "true" or "false", as if clicked; nothing when
    // it is so already.
    const bool on = value == QStringLiteral("true");
    if (std::as_const(m_state).checked(key) != on) {
      m_presenter->actions().checkChanged(key, on);
    }
    return true;
  }
  if (!m_presenter->actions().choiceChanged || !slot || slot->def->type != InputDef::Type::Choice) {
    return false;
  }
  // As the panel's drop-down does: queued while the model computes.
  m_presenter->actions().choiceChanged(key, value);
  return true;
}

// Takes an edit's roll-back away: with undo while it is the last step, so
// that the edit stays one undo step, else by moving the marker back.
bool CommandSession::rollForward(bool stepFollows) {
  if (!m_markerMoved) {
    return true;
  }
  const QJsonObject forward = rollForwardCommand(m_host, m_originalMarker);
  const bool done = stepFollows ? m_host.runCommandStep(forward) : m_host.runCommand(forward);
  m_markerMoved = !done;
  return done;
}

void CommandSession::finish(bool committed) {
  if (m_done) { return; }
  // Each step also when one before it failed (mitcad#8175): `finished` always
  // follows, on which the window takes the panel away.
  endingStep(QStringLiteral("%1 ending, its preview").arg(m_def.name), [this, committed] {
    // What the preview left out, shown again before the checkpoint is
    // released or restored (mitcad#4533), and what a motion had elsewhere
    // back where the design has it (mitcad#7238).
    setPreviewHides({});
    setPreviewPose({});
    // A refused sketch command's blocking items no longer painted
    // (mitcad#1566).
    setSketchConflict({});
    // Before the checkpoint is restored or released: nothing provisional
    // stays drawn over what the command leaves (mitcad#636).
    hideDragProxy(committed ? QStringLiteral("the command was committed") : QStringLiteral("the command was cancelled"),
                  true);
    m_proxyBasis.reset();
    // An application panel's own preview (mitcad#1097): what OK added is
    // drawn now in its place, or Cancel left nothing.
    if (m_def.acceptPreview) {
      m_def.acceptPreview(QJsonObject());
    }
  });
  // A Shift + click on OK that added its feature: the host opens the
  // command again (mitcad#2670). Not after Cancel, an edit or a discard.
  m_startsAgain = committed && m_okAgain && !isEditing() && m_def.okAgain && !m_cancelRequested;
  m_okAgain = false;
  if (m_host.asynchronousCommands() && m_checkpoint.isString()) {
    if (m_finalizing) { return; }
    m_finalizing = true;
    m_asyncPending = true;
    m_committing = true;
    const auto release = [this, committed](const CommandHost::AsyncResult& restored) {
      if (!restored.succeeded()) {
        const bool cancelling = m_cancelRequested;
        m_finalizing = false;
        m_asyncPending = false;
        m_committing = false;
        m_cancelRequested = false;
        if (m_presenter) { showPanelMessage(restored.error, NoticeLevel::Error); }
        else { m_host.showHint(restored.error); }
        if (cancelling) { emit cancelFinished(false); }
        return;
      }
      commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("discard_command")},
                                                  {QStringLiteral("token"), m_checkpoint}}},
          [this, committed](const CommandHost::AsyncResult& result) {
            if (!result.succeeded()) {
              const bool cancelling = m_cancelRequested;
              m_finalizing = false;
              m_asyncPending = false;
              m_committing = false;
              m_cancelRequested = false;
              if (m_presenter) { showPanelMessage(result.error, NoticeLevel::Error); }
              else { m_host.showHint(result.error); }
              if (cancelling) { emit cancelFinished(false); }
              return;
            }
            m_checkpoint = QJsonValue();
            m_finalizing = false;
            m_asyncPending = false;
            m_committing = false;
            if (!committed && m_def.inspect) { m_host.showSection(m_sectionBefore); }
            finish(committed);
          });
    };
    // An application panel has no model preview. Its companion editors
    // and choices commit independent undo steps while it is open (3D
    // Print's profiles); cancelling that panel must keep those changes,
    // as the synchronous path does, while releasing its checkpoint.
    if (committed || m_def.accept) { release({}); }
    else { restoreCheckpointAsync(release); }
    return;
  }
  m_done = true;
  endingStep(QStringLiteral("%1 ending, what it keeps").arg(m_def.name), [this, committed] { keepSettings(committed); });
  const auto view = [this] { leaveView(); };
  if (!endingStep(QStringLiteral("%1 ending, the view").arg(m_def.name), view)) {
    // Once more, for what a job that has ended meanwhile kept from it: every
    // part of it may run twice.
    endingStep(QStringLiteral("%1 ending, the view again").arg(m_def.name), view);
  }
  if (m_def.ended) { // what the command opened beside its panel (mitcad#418)
    endingStep(QStringLiteral("%1 ending, what is beside it").arg(m_def.name), [this, committed] { m_def.ended(committed); });
  }
  if (m_cancelRequested) { emit cancelFinished(true); }
  // The third button's own part (mitcad#7113), after the host's "Done.".
  const std::function<void()> after = std::exchange(m_afterFinish, nullptr);
  emit finished(committed);
  if (committed && after) {
    after();
  }
}

// What an OK leaves for the next time the command opens, and for the command
// that follows it.
void CommandSession::keepSettings(bool committed) {
  if (committed && m_analysisKept && m_def.opensNext) {
    m_opensNext = m_def.opensNext(m_state); // the host opens it (mitcad#8108)
  }
  // A new feature's OK keeps the values and choices of its inputs marked
  // to remember (mitcad#1028, mitcad#1868): the first row's of a list,
  // those shown; an edit or Cancel keeps nothing.
  if (committed && !isEditing() && m_analysis.isEmpty() && panelValuesRemembered()) {
    QVector<QPair<QString, QString>> kept;
    QVector<QPair<QString, RememberedLength>> lengths;
    const QString designUnit = m_host.lengthUnit();
    for (const Slot& slot : slotsOf(false)) {
      const InputDef& input = *slot.def;
      const bool value = input.type == InputDef::Type::Value;
      const bool check = input.type == InputDef::Type::Check;
      if (!input.remembered || (!value && !check && input.type != InputDef::Type::Choice) || !isShown(slot) ||
          std::any_of(kept.cbegin(), kept.cend(),
                      [&input](const QPair<QString, QString>& field) { return field.first == input.id; })) {
        continue;
      }
      kept.append(qMakePair(input.id, value   ? rememberedText(m_state.text(slot.key), m_state.expression(slot.key))
                                      : check ? rememberedCheckText(m_state.checked(slot.key))
                                              : m_state.choice(slot.key)));
      // A length with the design's unit and its size (mitcad#3032): a
      // design of another unit starts at the same length.
      if (value && input.valueKind == ValueKind::Length && !kept.last().second.trimmed().isEmpty()) {
        RememberedLength length;
        length.unit = designUnit;
        length.millimetres = m_state.value(slot.key);
        lengths.append(qMakePair(input.id, length));
      }
    }
    rememberPanelValues(m_def.id, kept, committed, isEditing());
    rememberPanelLengths(m_def.id, lengths, committed, isEditing());
  }
  // And the whole panel's settings with the size it was made for
  // (mitcad#1298): Thread's, for the next thread of that size.
  if (committed && m_def.settingsKey && m_settingsKey && !isEditing() && m_analysis.isEmpty() &&
      panelValuesRemembered()) {
    PanelSettings settings = panelSettings(true);
    settings.key = *m_settingsKey;
    keepPanelSettings(m_def.id, settings, committed, isEditing());
    qDebug().noquote() << QStringLiteral("Panel %1: settings kept with %2").arg(m_def.name, settings.key.text());
  }
  // And for Repeat (mitcad#1686), in this window only: a new feature's
  // panel as its OK left it, the values as they are kept (without a
  // parameter's name). An operation the model still chose itself is left
  // for the model to choose again.
  if (committed && !isEditing() && m_analysis.isEmpty()) {
    PanelSettings settings = panelSettings(true);
    if (m_autoOperation.active()) {
      settings.choices.remove(QStringLiteral("operation"));
    }
    // And what was set by hand (mitcad#1845, CommandDef::repeatState).
    for (const QString& key : m_def.repeatState) {
      settings.stateObjects.insert(key, m_state.object(key));
      settings.stateChecks.insert(key, m_state.checked(key));
      settings.stateTexts.insert(key, m_state.text(key));
    }
    m_committedSettings = settings;
  }
}

// The view as it was before the command, without its preview and handles.
void CommandSession::leaveView() {
  m_host.testStep(QStringLiteral("end"));
  m_pendingNumbers.clear();
  m_previewTimer.stop();
  m_agentHold.stop();
  if (auto* application = QCoreApplication::instance()) {
    application->removeEventFilter(this); // a Tab cycle's (mitcad#375)
  }
  endPreviewHold(); // Ctrl's (mitcad#1421)
  if (m_cursorBox) {
    m_cursorBox->hide();
    m_cursorBox->deleteLater();
  }
  closeValueBox(true);
  if (!endingStep(QStringLiteral("%1 ending, the model's preview").arg(m_def.name),
                  [this] { m_host.clearModelPreview(); })) {
    m_host.whenIdle(parent(), [host = &m_host] { host->clearModelPreview(); }); // a job has the model
  }
  if (m_manipulators) {
    m_manipulators->hide();
    m_manipulators->deleteLater();
  }
  OcctViewer& viewer = m_host.viewer();
  viewer.setPreview(TopoDS_Shape());
  clearCut(); // a cut's red and outline (mitcad#6251)
  logPreviewCurve(QStringLiteral("none")); // an Intersection Curve's (mitcad#1496)
  viewer.setPlanesBehind(false);
  viewer.setPlanesByDepth(false);
  viewer.setSketchesBehind(false);
  viewer.setCurvesBehindProfiles(false);
  viewer.setTextOutlinesBehindLetters(false);
  viewer.setOpeningEdges(false);
  viewer.setEdgesFirst(false); // AF3b P3; the idle pick filter applies it
  viewer.setProfilesFirst(false);
  viewer.setProfilesOfFirst(QString()); // mitcad#5378
  viewer.setPointPickCue(QString()); // mitcad#3544
  viewer.setHoverHighlightShown(true); // mitcad#4114
  listWholeThings(nullptr); // mitcad#7845
  viewer.setExactFacePicks(false);
  viewer.setHandleBoxes({}); // the handles' value boxes went with them
  viewer.setHandleAreas(nullptr, {}); // and the handles (mitcad#1105)
  viewer.setHighlights({});
  viewer.setGhosts({});
  viewer.setHoverChain(TopoDS_Shape());
  // A click its preview's job held was this command's (mitcad#3827).
  viewer.setKeepsBusyClicks(false);
  m_host.setConstructionHidden(false);
  setPreviewHides({}); // left out for the preview (mitcad#4533)
  m_host.inputActivated(SelectFilter());
}

void CommandSession::refreshInputs() {
  if (m_done || m_presenter == nullptr) {
    return;
  }
  if (m_def.modelChanged) {
    m_def.modelChanged(m_state, m_host);
  }
  m_presenter->refresh(m_state);
}

void CommandSession::showInputsAgain() {
  if (m_done || m_presenter == nullptr) {
    return;
  }
  m_presenter->refresh(m_state);
  updateHighlights(); // waits for an idle model by itself
}

void CommandSession::runPendingPreview() {
  if (m_previewTimer.isActive()) {
    runPreview();
  }
}

void CommandSession::previewAgain() {
  if (m_done || m_presenter == nullptr) {
    return;
  }
  schedulePreview(0);
}

void CommandSession::refreshPanel() {
  if (!m_done && m_presenter != nullptr) {
    m_presenter->refresh(m_state);
  }
}

// What a panel's button added before the feature goes with Cancel
// (mitcad#1648: Flange's profile sketch and its edits): undone back to the
// depth before it, the edit's roll-back then where it was.
void CommandSession::takeBackInserted() {
  if (m_insertedDepth < 0) {
    return;
  }
  undoSteps(m_insertedDepth).rollBack();
  if (m_markerMoved) {
    m_markerPosition -= m_insertedCount;
    m_originalMarker -= m_insertedCount;
  }
  qDebug().noquote() << QStringLiteral("%1: %2 feature(s) added before it taken back").arg(m_def.name).arg(m_insertedCount);
  m_insertedDepth = -1;
  m_insertedCount = 0;
}

void CommandSession::featuresInserted(int count, int depth) {
  if (count == 0) {
    return;
  }
  if (m_insertedDepth < 0 && count > 0) {
    m_insertedDepth = depth;
  }
  m_insertedCount += count;
  m_nameKey.clear(); // default names count them (mitcad#6699)
  if (m_markerMoved) {
    // The edited feature and the marker before it moved on by them (back,
    // for a negative count: an undo in the sketch took them back).
    m_markerPosition += count;
    m_originalMarker += count;
  }
  if (m_insertedCount <= 0) {
    m_insertedDepth = -1;
    m_insertedCount = 0;
  }
  qDebug().noquote() << QStringLiteral("%1: %2 feature(s) added before it").arg(m_def.name).arg(count);
}

void CommandSession::suspend(const QString& why) {
  if (m_done || m_suspended) {
    return;
  }
  m_suspended = true;
  m_previewAfterPlayback = false;
  m_previewTimer.stop();
  m_refineTimer.stop();
  ++m_generation;
  clearPreview();
  keepDraggedSection(); // its answer comes only after resume() (mitcad#7137)
  // Nothing is shown now: resume() shows the preview again, from the cache
  // when the inputs are as they were (mitcad#1790), not "already shown".
  m_shownKey.clear();
  qDebug().noquote() << QStringLiteral("%1 set aside %2").arg(m_def.name, why);
  // Its handles go with the preview: neither drawn nor taking the mouse
  // (mitcad#1844: Joint's Offset arrow and Angle ring during Animate).
  if (m_manipulators) {
    m_manipulators->setHandlesShown(false);
    qDebug().noquote() << QStringLiteral("%1 handles hidden while set aside").arg(m_def.name);
  }
}

void CommandSession::resume(bool viewTaken) {
  if (m_done || !m_suspended) {
    return;
  }
  m_suspended = false;
  qDebug().noquote() << QStringLiteral("%1 resumed").arg(m_def.name);
  // The handles again; while Ctrl still holds the preview hidden, held
  // with it, the picks' markers alone (setHandlesHeld, mitcad#4873).
  if (m_manipulators) {
    m_manipulators->setHandlesShown(true);
  }
  refreshInputs();
  if (viewTaken) {
    // The pick filter, the ghosts and the hint of the active input, which
    // the other panel's end reset (mitcad#2769).
    activate(m_active);
  }
  updateHighlights();
  schedulePreview(0);
}

void CommandSession::resumeAfterPlayback() {
  if (m_done || !m_suspended) {
    return;
  }
  m_previewAfterPlayback = true;
  resume();
}

bool CommandSession::ask(const QString& key, const QString& message) {
  if (m_done || m_presenter == nullptr) {
    return false;
  }
  const auto slot = slotOf(key);
  if (!slot || slot->def->type != InputDef::Type::Selection || !isShown(*slot)) {
    return false;
  }
  // Asked anew: nothing picked for it yet.
  m_state.setItems(key, {});
  listItems();
  m_presenter->refresh(m_state);
  activate(key);
  // Nothing goes on until the pick: OK waits for it (mitcad#857 review),
  // and Enter meanwhile says what is missing.
  m_shownKey.clear();
  m_previewOk = false;
  m_presenter->setOkEnabled(false);
  // The command's rows say what is asked; the status bar says it too.
  showPanelMessage(QString(), NoticeLevel::Hint);
  qDebug().noquote() << QStringLiteral("Panel %1 asks: %2").arg(m_def.name, message);
  m_host.showHint(message);
  updateHighlights();
  return true;
}

bool CommandSession::pickInWindow(const QString& key) {
  if (m_done) {
    return false;
  }
  if (key.isEmpty()) {
    activateFirstNeeded();
    updateHighlights();
    return true;
  }
  const auto slot = slotOf(key);
  if (!slot || slot->def->type != InputDef::Type::Selection || !slot->def->windowPick || !isShown(*slot)) {
    return false;
  }
  activate(key);
  updateHighlights();
  return true;
}

bool CommandSession::escape() {
  if (m_done || !m_def.escape) {
    return false;
  }
  if (!m_def.escape(m_state, m_host)) {
    return false;
  }
  // What the command's Esc changed (3D Print: the question ended, its rows
  // hidden; BUILD's chosen plane taken out, mitcad#1196): the inputs, the
  // highlights and the preview follow.
  updateHighlights();
  inputsChanged();
  return true;
}

bool CommandSession::backspace() {
  if (m_done || !m_def.backspace) {
    return false;
  }
  if (m_host.modelBusy()) {
    // Once the model is idle: the command may read it.
    inputAction([this] { backspace(); });
    return true;
  }
  if (!m_def.backspace(m_state, m_host)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("%1: Backspace taken").arg(m_def.name);
  ++m_generation;
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
  updateHighlights();
  inputsChanged();
  return true;
}

bool CommandSession::undo() {
  return changeInputs(m_def.undo, QStringLiteral("Undo"));
}

bool CommandSession::changeInputs(std::function<bool(CommandState&, const CommandContext&)> change,
                                  const QString& what) {
  if (m_done || !change) {
    return false;
  }
  if (m_host.modelBusy()) {
    // Once the model is idle: the command may read it.
    inputAction([this, change, what] { changeInputs(change, what); });
    return true;
  }
  if (!change(m_state, m_host)) {
    return false;
  }
  qDebug().noquote() << QStringLiteral("%1: %2 taken").arg(m_def.name, what);
  ++m_generation;
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
  updateHighlights();
  inputsChanged();
  return true;
}

} // namespace mitcad
