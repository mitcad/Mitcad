// SPDX-License-Identifier: MIT
// Copy, Cut and Paste of sketch geometry (mitcad#788; app/COMMANDS.md,
// "Copy, Cut and Paste"): the model's `sketch_fragment` query copies the
// selected points, curves and texts with the constraints and dimensions
// that reference only them or the sketch's origin and axes; its answer is
// kept on the clipboard as a sketch fragment. Paste is a tool that shows
// the fragment at the pointer and puts its base point where a click or
// typed X and Y say (`sketch.paste`, one undo step), in this sketch or
// another one, also of a design open in another window.
#include "SketchController.hpp"

#include <array>
#include <exception>
#include <memory>
#include <utility>
#include <vector>

#include <QByteArray>
#include <QClipboard>
#include <QGuiApplication>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QKeySequence>
#include <QMimeData>
#include <QString>
#include <QStringList>
#include <QVector>

#include <QDebug>
#include <QtLogging>

#include "../framework/Json.hpp"
#include "../framework/ModelMessages.hpp"
#include "SketchClipboard.hpp"
#include "SketchTool.hpp"
#include "ToolSupport.hpp"

namespace mitcad::sketch {
namespace {

V2 pointOf(const QJsonValue& value) {
  const QJsonArray xy = value.toArray();
  return V2{xy.at(0).toDouble(), xy.at(1).toDouble()};
}

// The selected points, curves and texts of the edited sketch, in the order
// they were selected (the first one's first point is the base point).
QStringList selectedGeometry(const SketchController& c) {
  QStringList items;
  for (const SelectionItem& item : c.host().selection()) {
    // Not the sketch's axes and origin selected (mitcad#899): a copy takes
    // the constraints to them, not them.
    const bool geometry = (item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) &&
                          !isAxisSelection(item);
    if (item.owner == c.uid() && geometry && !items.contains(item.name)) {
      items << item.name;
    }
  }
  return items;
}

// The directions `[x, y]` the copy's constraints and dimensions hold it to
// the origin and axes in (the answer's `held`): a paste cannot move it
// along them.
std::array<bool, 2> heldOf(const QJsonObject& answer) {
  const QJsonArray held = answer.value(QStringLiteral("held")).toArray();
  return {held.at(0).toBool(), held.at(1).toBool()};
}

// ", held in y" for the log, empty when nothing is held.
QString heldText(const std::array<bool, 2>& held) {
  QStringList axes;
  if (held[0]) {
    axes << QStringLiteral("x");
  }
  if (held[1]) {
    axes << QStringLiteral("y");
  }
  return axes.isEmpty() ? QString() : QStringLiteral(", held in %1").arg(axes.join(QStringLiteral(" and ")));
}

// Copies `items` of the edited sketch to the clipboard (`cut`: for Cut);
// false, with the model's reason shown, when it refused them.
bool copyItems(SketchController& c, const QStringList& items, bool cut) {
  const QString verb = cut ? QStringLiteral("Cut") : QStringLiteral("Copied");
  QJsonObject answer;
  try {
    answer = c.host().queryObject({{QStringLiteral("query"), QStringLiteral("sketch_fragment")},
                                   {QStringLiteral("sketch"), c.uid()},
                                   {QStringLiteral("items"), QJsonArray::fromStringList(items)}});
  } catch (const std::exception& e) {
    c.error(QObject::tr("Could not copy: %1").arg(errorText(e)));
    return false;
  }
  putSketchFragment(QJsonDocument(answer).toJson(QJsonDocument::Compact));
  const int kept = answer.value(QStringLiteral("kept")).toInt();
  const int leftOut = answer.value(QStringLiteral("left_out")).toInt();
  qDebug().noquote() << QStringLiteral("%1 %2 from %3: %4 constraint(s) and dimension(s) kept, %5 left out, "
                                       "base point at %6")
                            .arg(verb, items.join(QStringLiteral(", ")), c.model().name)
                            .arg(kept)
                            .arg(leftOut)
                            .arg(text(pointOf(answer.value(QStringLiteral("base")))));
  const int count = static_cast<int>(items.size());
  const QString what =
      cut ? QObject::tr("Cut %n item(s)", nullptr, count) : QObject::tr("Copied %n item(s)", nullptr, count);
  QString message = QObject::tr("%1 with %n constraint(s) and dimension(s)", nullptr, kept).arg(what);
  if (leftOut > 0) {
    message += QObject::tr("; %n left out for referencing geometry that was not copied", nullptr, leftOut);
  }
  c.notice(message + QLatin1Char('.'));
  return true;
}

// Paste: the fragment drawn where its base point would go, placed with a
// click or typed X and Y (Enter); Esc cancels.
class PasteTool : public SketchTool {
public:
  PasteTool(SketchController& controller, QJsonObject answer)
      : SketchTool(controller), m_answer(std::move(answer)) {
    m_held = heldOf(m_answer);
    m_base = pointOf(m_answer.value(QStringLiteral("base")));
    m_at = m_base;
    // A drawing's copy shows what comes as construction geometry as such
    // (mitcad#5190).
    m_outline = pastePaths(m_answer);
    m_points = pastePoints(m_answer);
  }

  QString name() const override { return QObject::tr("Paste"); }

  // Only the directions the copy is free in have a value box: in a held
  // one it stays where it was (the preview too), as the solve would put it
  // back there.
  void start() override {
    QVector<FieldSpec> fields;
    if (!m_held[0]) {
      fields.append({QStringLiteral("x"), QObject::tr("X"), FieldSpec::Kind::Length});
    }
    if (!m_held[1]) {
      fields.append({QStringLiteral("y"), QObject::tr("Y"), FieldSpec::Kind::Length});
    }
    m_c.setFields(fields);
    if (m_held[1]) {
      m_c.hint(QObject::tr("Paste: the copy is dimensioned to the origin, which keeps it where it is in Y. Click "
                           "where the marked point goes along X, or type X and press Enter. Esc cancels."));
    } else if (m_held[0]) {
      m_c.hint(QObject::tr("Paste: the copy is dimensioned to the origin, which keeps it where it is in X. Click "
                           "where the marked point goes along Y, or type Y and press Enter. Esc cancels."));
    } else {
      m_c.hint(QObject::tr("Paste: click where the marked point goes, or type X and Y and press Enter. "
                           "Esc cancels."));
    }
    live();
  }

  void move(const Snap& snap) override {
    m_at = snap.at;
    m_snap = snap;
    live();
  }

  // The tool ends with the button's release, which is then its own and
  // not the view's.
  void press(const Snap& snap) override { m_placed = place(target(snap.at), snap); }

  void release(const Snap& /*snap*/) override {
    if (m_placed) {
      finish();
    }
  }

  bool confirm() override {
    if (place(target(m_at), m_snap)) {
      finish();
    }
    return true;
  }

  bool cancel() override {
    qDebug().noquote() << QStringLiteral("Paste cancelled");
    return false;
  }

  void paint(ToolPreview& preview) const override {
    const V2 by = target(m_at) - m_base;
    for (const PastePath& line : m_outline) {
      std::vector<V2> moved;
      moved.reserve(line.points.size());
      for (const V2& p : line.points) {
        moved.push_back(p + by);
      }
      preview.add(std::move(moved), line.construction ? ToolPreview::Style::Construction : ToolPreview::Style::Draw);
    }
    for (const V2& p : m_points) {
      preview.points.push_back(p + by);
    }
    // The base point, which the pointer holds.
    preview.points.push_back(target(m_at));
  }

private:
  // Where the base point goes: where it was in a held direction, else the
  // typed X and Y where given, else `at`.
  V2 target(const V2& at) const {
    const double x = m_held[0] ? m_base.x : m_c.fieldValue(QStringLiteral("x")).value_or(at.x);
    const double y = m_held[1] ? m_base.y : m_c.fieldValue(QStringLiteral("y")).value_or(at.y);
    return V2{x, y};
  }

  void live() {
    m_c.setLive(QStringLiteral("x"), m_at.x);
    m_c.setLive(QStringLiteral("y"), m_at.y);
  }

  // Runs `sketch.paste` with the base point at `at`, one undo step; false,
  // with the model's reason shown, when it refused. Where `snap` put the
  // base point on a point or a curve, it is held there in the same step
  // (mitcad#1645).
  bool place(const V2& at, const Snap& snap) {
    // A drawing's copy goes in through the sketch's DXF import
    // (mitcad#4754): plain curves, points and texts.
    const bool drafting = m_answer.value(QStringLiteral("drafting_clip")).isObject();
    SketchOp op(m_c);
    QJsonObject cmd =
        op.command(drafting ? QStringLiteral("drafting_to_sketch") : QStringLiteral("sketch.paste"));
    if (drafting) {
      cmd.insert(QStringLiteral("clip"), m_answer.value(QStringLiteral("drafting_clip")));
    } else {
      cmd.insert(QStringLiteral("fragment"), m_answer.value(QStringLiteral("fragment")));
    }
    cmd.insert(QStringLiteral("at"), xy(at));
    QJsonObject result;
    if (!op.run(cmd, &result)) {
      const QString reason = op.error();
      op.rollback();
      m_c.error(QObject::tr("Could not paste: %1").arg(reason));
      return false;
    }
    holdBase(op, result, at, snap);
    op.commit();
    m_made.clear();
    for (const QJsonValue& id : result.value(QStringLiteral("made")).toArray()) {
      m_made << id.toString();
    }
    const int kept = result.value(QStringLiteral("kept")).toInt();
    const int leftOut = result.value(QStringLiteral("left_out")).toInt();
    m_notes.clear();
    if (drafting) {
      qDebug().noquote() << QStringLiteral("Pasted %1 into %2 at %3: %4 curve(s), %5 point(s), %6 text(s) of a "
                                           "drawing, %7 left out")
                                .arg(m_made.join(QStringLiteral(", ")), m_c.model().name, text(at))
                                .arg(result.value(QStringLiteral("curves")).toInt())
                                .arg(result.value(QStringLiteral("points")).toInt())
                                .arg(result.value(QStringLiteral("text_count")).toInt())
                                .arg(leftOut);
      // What came as construction geometry (mitcad#5190).
      qDebug().noquote() << QStringLiteral("Pasted as construction: %1 curve(s), %2 center line(s), %3 point(s)")
                                .arg(result.value(QStringLiteral("construction")).toInt())
                                .arg(result.value(QStringLiteral("center_lines")).toInt())
                                .arg(result.value(QStringLiteral("construction_points")).toInt());
      if (leftOut > 0) {
        m_notes << QObject::tr("%n drafting entities a sketch has no place for left out", nullptr, leftOut);
      }
    } else {
      qDebug().noquote() << QStringLiteral(
                                "Pasted %1 into %2 at %3: %4 constraint(s) and dimension(s) kept, %5 left out")
                                .arg(m_made.join(QStringLiteral(", ")), m_c.model().name, text(at))
                                .arg(kept)
                                .arg(leftOut);
    }
    // In plain words (mitcad#1612).
    m_notes << mitcad::modelMessages(
        shownTexts(result, QStringLiteral("warnings"), QStringLiteral("warning_messages")));
    return true;
  }

  // The pasted base point (the first pasted point at `at`: a circle's or an
  // arc's centre, a line's start, a point) held where the pointer dropped
  // it on a point or a curve, as a drawing tool's point (SketchOp::constrain:
  // coincident with a point, on a curve, at a middle, a quadrant, a
  // crossing, on an axis). Not where typed X and Y or a held direction put
  // it elsewhere, nor where no point of the copy is there (a text's anchor).
  void holdBase(SketchOp& op, const QJsonObject& result, const V2& at, const Snap& snap) {
    if (!snap.onGeometry() || dist(snap.at, at) > 1e-9) {
      return;
    }
    const SketchModel& model = op.model();
    QString base;
    for (const QJsonValue& id : result.value(QStringLiteral("made")).toArray()) {
      const auto where = model.pointAt(id.toString());
      if (where && dist(*where, at) <= 1e-6) {
        base = id.toString();
        break;
      }
    }
    if (base.isEmpty()) {
      return;
    }
    op.constrain(base, snap);
    // For UI tests; a refusal is logged as "Constraint coincident on …
    // not added: …" and shown when the paste ends.
    qDebug().noquote() << QStringLiteral("Paste of %1 dropped on %2").arg(base, snap.describe());
  }

  // Ends the tool with the pasted geometry selected, to move it on or
  // delete it, and the model's warnings as a notice.
  void finish() {
    const QStringList made = m_made;
    const QStringList notes = m_notes;
    SketchController& c = m_c;
    c.stopTool(); // this tool is deleted later
    c.selectEntities(made, false);
    if (!notes.isEmpty()) {
      c.notice(QObject::tr("Pasted: %1.").arg(notes.join(QStringLiteral("; "))));
    }
  }

  QJsonObject m_answer;
  std::array<bool, 2> m_held{};
  bool m_placed = false;
  QStringList m_made;
  QStringList m_notes;
  V2 m_base;
  V2 m_at;
  Snap m_snap; // where the pointer snapped last
  std::vector<PastePath> m_outline;
  std::vector<V2> m_points;
};

} // namespace

void SketchController::copySelection() {
  const QStringList items = selectedGeometry(*this);
  if (items.isEmpty()) {
    hint(tr("Select sketch points, curves or texts to copy."));
    return;
  }
  copyItems(*this, items, false);
}

void SketchController::cutSelection() {
  const QStringList items = selectedGeometry(*this);
  if (items.isEmpty()) {
    hint(tr("Select sketch points, curves or texts to cut."));
    return;
  }
  if (!copyItems(*this, items, true)) {
    return;
  }
  SketchOp op(*this);
  // The undo step says Cut, as Paste's says Paste.
  op.setLabel(QStringLiteral("Cut in %1").arg(m_model.name));
  QJsonObject cmd = op.command(QStringLiteral("sketch.remove"));
  cmd.insert(QStringLiteral("items"), QJsonArray::fromStringList(items));
  if (!op.run(cmd)) {
    const QString reason = op.error();
    op.rollback();
    error(tr("Could not cut: %1").arg(reason));
    return;
  }
  m_host.setSelection({});
  op.commit();
  qDebug().noquote() << QStringLiteral("Deleted %1").arg(items.join(QStringLiteral(", ")));
}

bool SketchController::canPaste() const {
  return !sketchFragmentOnClipboard().isEmpty() || !draftingClipOnClipboard().isEmpty();
}

void SketchController::paste() {
  QString source;
  const QByteArray json = sketchFragmentOnClipboard(&source);
  // A drawing's copy (mitcad#4754): its entities as a sketch takes them,
  // placed as a fragment is.
  const QByteArray clip = json.isEmpty() ? draftingClipOnClipboard(&source) : QByteArray();
  if (!clip.isEmpty()) {
    const QJsonObject clipObject = QJsonDocument::fromJson(clip).object();
    QJsonObject answer;
    try {
      answer = m_host.queryObject(
          {{QStringLiteral("query"), QStringLiteral("drafting_clip_outline")}, {QStringLiteral("clip"), clipObject}});
    } catch (const std::exception& e) {
      error(tr("Could not paste: %1").arg(errorText(e)));
      return;
    }
    const int count = answer.value(QStringLiteral("entities")).toInt();
    const int leftOut = answer.value(QStringLiteral("left_out")).toInt();
    qDebug().noquote() << QStringLiteral("Paste: drafting entities from %1, %2 for the sketch, %3 left out, base "
                                         "point at %4")
                              .arg(source)
                              .arg(count)
                              .arg(leftOut)
                              .arg(text(pointOf(answer.value(QStringLiteral("base")))));
    if (count == 0) {
      error(tr("The drafting entities on the clipboard have nothing a sketch can hold."));
      return;
    }
    // What the preview shows as construction geometry (mitcad#5190).
    qDebug().noquote() << QStringLiteral("Paste preview: %1 construction curve(s), %2 construction point(s)")
                              .arg(answer.value(QStringLiteral("construction")).toArray().size())
                              .arg(answer.value(QStringLiteral("construction_points")).toArray().size());
    answer.insert(QStringLiteral("drafting_clip"), clipObject);
    startTool(std::make_unique<PasteTool>(*this, answer));
    return;
  }
  if (json.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Paste: the clipboard holds no sketch geometry");
    hint(tr("The clipboard holds no sketch geometry: copy some first (%1).")
             .arg(QKeySequence(QKeySequence::Copy).toString(QKeySequence::NativeText)));
    return;
  }
  const QJsonDocument document = QJsonDocument::fromJson(json);
  const QJsonObject answer = document.object();
  if (!answer.value(QStringLiteral("fragment")).isObject()) {
    error(tr("The sketch geometry on the clipboard cannot be read."));
    return;
  }
  // A 3D sketch's copy keeps its z and sources (mitcad#1661): a 3D sketch
  // takes it, a 2D one has no place for them.
  if (answer.value(QStringLiteral("kind")).toString() == QStringLiteral("3d")) {
    qDebug().noquote() << QStringLiteral("Paste: the clipboard holds 3D sketch geometry of %1")
                              .arg(answer.value(QStringLiteral("sketch_name")).toString());
    error(tr("3D sketch geometry cannot be pasted into a 2D sketch: paste it into a 3D sketch."));
    return;
  }
  const std::array<bool, 2> held = heldOf(answer);
  qDebug().noquote() << QStringLiteral("Paste: geometry of %1 from %2, base point at %3%4")
                            .arg(answer.value(QStringLiteral("sketch_name")).toString(), source,
                                 text(pointOf(answer.value(QStringLiteral("base")))), heldText(held));
  startTool(std::make_unique<PasteTool>(*this, answer));
  if (held[0] && held[1]) {
    // Held in both directions: no place to choose, it goes where it was.
    notice(tr("The copy is dimensioned to the origin in X and Y: pasted where it was."));
    confirm();
  }
}

} // namespace mitcad::sketch
