// SPDX-License-Identifier: MIT
// A 3D sketch's Trim, Extend, Break, Split at Point and Offset
// (mitcad#6979): the SKETCH tab's tools of these names in a 3D sketch. The
// curve under the pointer is found on the screen; the model says what a
// click there does (each command's `preview`), which is drawn before it:
// the piece Trim removes, what Extend adds, where Break splits, the curves
// Offset makes. A click or a drag of Trim is one command and one undo step,
// and the tool stays for the next. Esc drops what is picked, then ends the
// tool. The plain logic is Sketch3dCut.hpp's.

#include "Sketch3dController.hpp"

#include <algorithm>
#include <cmath>
#include <exception>
#include <utility>

#include <QJsonArray>
#include <QLineF>
#include <QRegularExpression>
#include <QTimer>
#include <QtLogging>

#include "../OcctViewer.hpp"
#include "../framework/UserText.hpp"
#include "SketchController.hpp"

namespace mitcad::sketch {
namespace {

constexpr double kCurvePixels = 10.0;  // a curve's or a point's reach on the screen
constexpr double kDragPixels = 6.0;    // a press moved further is a drag, not a click
constexpr int kBusyWait = 50;          // ms until a preview is asked for again
constexpr double kPlaneProbe = 0.01;   // mm: the offset that asks for a chain's plane
constexpr double kOnCurve = 1e-5;      // mm: a point on a curve

// The tool's name in the logs, which UI tests read: English.
QString cutName(Sketch3dTool tool) {
  switch (tool) {
  case Sketch3dTool::Trim:
    return QStringLiteral("Trim");
  case Sketch3dTool::Extend:
    return QStringLiteral("Extend");
  case Sketch3dTool::Break:
    return QStringLiteral("Break");
  case Sketch3dTool::Split:
    return QStringLiteral("Split at Point");
  case Sketch3dTool::Offset:
    return QStringLiteral("Offset");
  default:
    return QString();
  }
}

QString idsText(const QStringList& ids) { return ids.join(QLatin1Char(' ')); }

QStringList idsOf(const QJsonValue& value) {
  QStringList ids;
  for (const QJsonValue& id : value.toArray()) {
    ids << id.toString();
  }
  return ids;
}

} // namespace

// ---------------------------------------------------------------------------
// The curve under the pointer

Path3 Sketch3dController::localPath(const Sketch3dCurve& curve) {
  const std::vector<gp_Pnt>& design = polylineOf(
      {SelectKind::SketchCurve, m_uid, curve.id, curve.type, m_host.sketchOccurrence(m_uid)});
  Path3 local;
  local.reserve(design.size());
  for (const gp_Pnt& p : design) {
    local.push_back(localPoint(p));
  }
  return local;
}

std::optional<CurvePick3> Sketch3dController::curveAt(const QPointF& position) {
  std::optional<CurvePick3> best;
  if (!m_model.hasFrame) {
    return best;
  }
  double nearest = kCurvePixels;
  for (const Sketch3dCurve& curve : m_model.curves) {
    const ScreenPlace place =
        nearestOnScreen(localPath(curve), position, [this](const Xyz& at) { return onScreen(at); });
    // Of curves over each other the sketch's own, drawn solid, goes first.
    const double pixels =
        place.pixels + (curve.type == QStringLiteral("reference") ? 1.0 : curve.construction ? 0.5 : 0.0);
    if (pixels <= nearest) {
      nearest = pixels;
      best = CurvePick3{curve.id, place.at};
    }
  }
  return best;
}

std::optional<QJsonObject> Sketch3dController::cutPreview(const QJsonObject& command) {
  if (m_host.modelBusy()) {
    // A job computes the model: after it.
    if (!m_cut.waiting) {
      m_cut.waiting = true;
      QTimer::singleShot(kBusyWait, this, [this] {
        m_cut.waiting = false;
        if (isCutTool(m_tool)) {
          updateHover();
        }
      });
    }
    return std::nullopt;
  }
  try {
    return m_host.modelCommand(command);
  } catch (const std::exception& error) {
    m_problem = userText(QString::fromUtf8(error.what()));
  }
  return std::nullopt;
}

void Sketch3dController::updateCutHover() {
  m_hoverAt.reset();
  m_hoverSnap = SnapTarget();
  m_unstable = false;
  if (m_tool == Sketch3dTool::Trim && m_cut.pressed) {
    // The button is held: past a click, every piece on the pointer's way.
    if (!m_cut.sweeping && QLineF(m_pointer, m_pressAt).length() > kDragPixels) {
      m_cut.sweeping = true;
      m_cut.sweptTo = m_pressAt;
      m_problem.clear();
      if (const auto ray = rayAt(m_pressAt)) {
        m_cut.sweep.push_back(add(ray->from, ray->direction));
      }
      toolLog(QStringLiteral("3D sketch Trim: drag started at %1,%2")
                  .arg(qRound(m_pressAt.x()))
                  .arg(qRound(m_pressAt.y())));
      if (m_cut.pressPick) {
        addSwept(*m_cut.pressPick);
      }
    }
    if (m_cut.sweeping) {
      sweepTo(m_pointer);
    }
    emit toolStateChanged();
    updateOverlay();
    return;
  }
  m_problem.clear();
  m_cut.hover.reset();
  m_cut.paths.clear();
  m_cut.places.clear();
  m_cut.point.clear();
  m_cut.target = QJsonObject();
  m_cut.targetWords.clear();
  QString hovered;
  if (m_tool == Sketch3dTool::Offset && !m_cut.chain.isEmpty()) {
    updateOffset();
  } else if (m_pointerInView && m_model.hasFrame) {
    if (pickingExtendTarget()) {
      m_cut.target = extendTargetAt(m_pointer, &m_cut.targetWords);
      if (!m_cut.target.isEmpty()) {
        if (const auto answer = cutPreview(extendCommand(m_uid, *m_cut.end, m_cut.target, true))) {
          m_cut.paths = previewPaths(*answer);
        }
        hovered = QStringLiteral("to %1").arg(m_cut.targetWords);
      }
    } else if (m_cut.hover = curveAt(m_pointer); m_cut.hover) {
      const CurvePick3 pick = *m_cut.hover;
      hovered = pick.curve;
      switch (m_tool) {
      case Sketch3dTool::Trim:
        if (const auto answer = cutPreview(trimCommand(m_uid, {pick}, true))) {
          m_cut.paths = previewPaths(*answer);
        }
        break;
      case Sketch3dTool::Extend:
        if (!m_extendToPlane) {
          if (const auto answer = cutPreview(extendCommand(m_uid, pick, {}, true))) {
            m_cut.paths = previewPaths(*answer);
          }
        }
        break;
      case Sketch3dTool::Break:
        if (const auto answer = cutPreview(breakCommand(m_uid, pick, false, true))) {
          m_cut.places = previewPlaces(*answer);
        }
        break;
      case Sketch3dTool::Split: {
        // A point of the sketch under the pointer that is on the curve is
        // where it splits; else the pointer's place on it.
        const Sketch3dPoint* there = nullptr;
        double nearest = kCurvePixels;
        for (const Sketch3dPoint& point : m_model.points) {
          const double pixels = QLineF(onScreen(point.at), m_pointer).length();
          if (pixels <= nearest) {
            nearest = pixels;
            there = &point;
          }
        }
        if (there != nullptr) {
          const auto answer = cutPreview(breakCommand(m_uid, {pick.curve, there->at}, true, true));
          const std::vector<Xyz> places = answer ? previewPlaces(*answer) : std::vector<Xyz>();
          if (places.size() == 1 && distance(places.front(), there->at) <= kOnCurve) {
            m_cut.places = places;
            m_cut.point = there->id;
            break;
          }
          m_problem.clear(); // that point is no place to split: the pointer's
        }
        if (const auto answer = cutPreview(breakCommand(m_uid, pick, true, true))) {
          m_cut.places = previewPlaces(*answer);
        }
        break;
      }
      default:
        break; // Offset: the curve under the pointer
      }
    }
  }
  if (hovered != m_loggedCut) {
    m_loggedCut = hovered;
    if (!hovered.isEmpty()) {
      toolLog(QStringLiteral("3D sketch %1: hover %2").arg(cutName(m_tool), hovered));
    }
  }
  if (m_problem != m_loggedProblem) {
    m_loggedProblem = m_problem;
    if (!m_problem.isEmpty()) {
      toolLog(QStringLiteral("3D sketch problem: %1").arg(m_problem));
    }
  }
  m_viewer.setSketchSnapping(m_cut.hover.has_value() || !m_cut.target.isEmpty());
  emit toolStateChanged();
  updateOverlay();
}

// ---------------------------------------------------------------------------
// Presses and releases

void Sketch3dController::cutPress() {
  if (m_tool != Sketch3dTool::Trim) {
    return; // the others act on the click's release
  }
  // The release trims (as the planar Trim): the piece under the press, or
  // after a drag every piece on its way.
  m_cut.pressPick = m_cut.hover;
  m_cut.sweep.clear();
  m_cut.swept.clear();
  m_cut.sweptPaths.clear();
  m_cut.sweeping = false;
  m_cut.pressed = true;
}

void Sketch3dController::cutRelease(bool click) {
  if (m_tool == Sketch3dTool::Trim) {
    if (!m_cut.pressed) {
      return; // Esc took the press back
    }
    const bool dragged = m_cut.sweeping;
    std::vector<CurvePick3> picks = dragged ? std::move(m_cut.swept) : std::vector<CurvePick3>();
    if (!dragged && m_cut.pressPick) {
      picks.push_back(*m_cut.pressPick);
    }
    const QString refused = m_problem;
    dropCut();
    if (!picks.empty()) {
      if (commitTrim(picks) && dragged && !refused.isEmpty()) {
        m_host.showError(refused); // what the drag crossed besides and left
      }
    } else if (dragged) {
      toolLog(QStringLiteral("3D sketch Trim: drag crossed nothing"));
      if (!refused.isEmpty()) {
        m_host.showError(refused); // it crossed only what is not trimmed
      }
    } else {
      m_host.showHint(cutHint());
    }
    updateCutHover();
    return;
  }
  if (!click) {
    return;
  }
  if (m_tool == Sketch3dTool::Offset && !m_cut.chain.isEmpty()) {
    commitOffset();
    return;
  }
  if (pickingExtendTarget()) {
    if (m_cut.target.isEmpty()) {
      m_host.showHint(cutHint());
      toolLog(QStringLiteral("3D sketch Extend: no plane or face at the click"));
      return;
    }
    commitExtend();
    return;
  }
  if (!m_cut.hover) {
    m_host.showHint(cutHint());
    toolLog(QStringLiteral("3D sketch %1: no curve at %2,%3")
                .arg(cutName(m_tool))
                .arg(qRound(m_pointer.x()))
                .arg(qRound(m_pointer.y())));
    return;
  }
  switch (m_tool) {
  case Sketch3dTool::Extend:
    if (m_extendToPlane) {
      m_cut.end = m_cut.hover;
      toolLog(QStringLiteral("3D sketch Extend: end of %1 picked; click the plane or face").arg(m_cut.end->curve));
      emit toolChanged(); // the view picks planes and faces now
      updateCutHover();
    } else {
      commitExtend();
    }
    return;
  case Sketch3dTool::Break:
  case Sketch3dTool::Split:
    commitBreak();
    return;
  case Sketch3dTool::Offset:
    takeOffsetChain({m_cut.hover->curve});
    updateCutHover();
    return;
  default:
    return;
  }
}

bool Sketch3dController::confirmCut() {
  if (m_tool == Sketch3dTool::Offset && !m_cut.chain.isEmpty()) {
    commitOffset();
    return true;
  }
  m_host.showHint(cutHint());
  return false;
}

bool Sketch3dController::dropCut() {
  const bool target = m_cut.end.has_value();
  const bool had = m_cut.pressed || target || !m_cut.chain.isEmpty();
  m_cut = Cut();
  if (target) {
    emit toolChanged(); // the pick filter goes back to the sketch's curves
  }
  return had;
}

void Sketch3dController::cutReloaded() {
  if (!isCutTool(m_tool)) {
    return;
  }
  const bool endGone = m_cut.end && m_model.curve(m_cut.end->curve) == nullptr;
  const bool chainGone = std::any_of(m_cut.chain.cbegin(), m_cut.chain.cend(),
                                     [this](const QString& id) { return m_model.curve(id) == nullptr; });
  if (endGone || chainGone || m_cut.pressed) {
    dropCut();
    toolLog(QStringLiteral("3D sketch tool: its picked curves went with the model's change"));
    return;
  }
  if (!m_cut.chain.isEmpty()) {
    // The chain as it is now, its plane asked for again.
    m_cut.chainPaths.clear();
    for (const QString& id : std::as_const(m_cut.chain)) {
      m_cut.chainPaths.push_back(localPath(*m_model.curve(id)));
    }
    m_cut.normal.reset();
  }
}

void Sketch3dController::setExtendToPlane(bool toPlane) {
  if (m_extendToPlane == toPlane) {
    return;
  }
  m_extendToPlane = toPlane;
  toolLog(QStringLiteral("3D sketch Extend: to %1")
              .arg(toPlane ? QStringLiteral("a plane or face") : QStringLiteral("the next curve")));
  dropCut();
  updateHover();
  emit toolStateChanged();
}

void Sketch3dController::setChainSelection(bool chain) {
  m_offsetChain = chain;
  toolLog(QStringLiteral("3D sketch Offset: chain selection %1").arg(chain ? QStringLiteral("on") : QStringLiteral("off")));
  emit toolStateChanged();
}

void Sketch3dController::setRoundCorners(bool on) {
  m_offsetRound = on;
  toolLog(QStringLiteral("3D sketch Offset: %1 corners").arg(on ? QStringLiteral("round") : QStringLiteral("sharp")));
  updateHover();
  emit toolStateChanged();
}

// ---------------------------------------------------------------------------
// Trim's drag

void Sketch3dController::addSwept(const CurvePick3& pick) {
  const auto answer = cutPreview(trimCommand(m_uid, {pick}, true));
  std::vector<Path3> paths = answer ? previewPaths(*answer) : std::vector<Path3>();
  if (paths.empty()) {
    return; // refused: a linked curve is not trimmed
  }
  // Once however often the way passes over it.
  for (std::size_t i = 0; i < m_cut.swept.size(); ++i) {
    if (m_cut.swept[i].curve == pick.curve && samePiece(m_cut.sweptPaths[i], paths.front())) {
      return;
    }
  }
  m_cut.swept.push_back(pick);
  m_cut.sweptPaths.push_back(std::move(paths.front()));
  toolLog(QStringLiteral("3D sketch Trim: drag crosses %1: %2 pieces")
              .arg(pick.curve)
              .arg(static_cast<int>(m_cut.swept.size())));
}

void Sketch3dController::sweepTo(const QPointF& position) {
  if (m_host.modelBusy()) {
    return; // the way since the last place is gone over at the next move
  }
  const QPointF from = m_cut.sweptTo;
  if (from != position) {
    std::vector<std::pair<double, CurvePick3>> hits;
    for (const Sketch3dCurve& curve : m_model.curves) {
      for (const auto& [along, at] :
           screenCrossings(localPath(curve), from, position, [this](const Xyz& p) { return onScreen(p); })) {
        hits.push_back({along, CurvePick3{curve.id, at}});
      }
    }
    std::stable_sort(hits.begin(), hits.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
    for (const auto& hit : hits) {
      addSwept(hit.second);
    }
    m_cut.sweptTo = position;
    if (const auto ray = rayAt(position)) {
      m_cut.sweep.push_back(add(ray->from, ray->direction));
    }
  }
  if (const auto on = curveAt(position)) {
    addSwept(*on); // the curve the pointer is on, as a click there takes it
  }
}

bool Sketch3dController::commitTrim(const std::vector<CurvePick3>& picks) {
  QJsonObject result;
  if (!commitSteps(trimCommand(m_uid, picks), {}, QStringLiteral("Trim in %1").arg(m_model.name), &result)) {
    return false;
  }
  QStringList left;
  const QJsonArray trimmed = result.value(QStringLiteral("trimmed")).toArray();
  for (qsizetype i = 0; i < trimmed.size() && i < static_cast<qsizetype>(picks.size()); ++i) {
    const QStringList pieces = idsOf(trimmed.at(i).toObject().value(QStringLiteral("pieces")));
    left << QStringLiteral("%1 left %2")
                .arg(picks[static_cast<std::size_t>(i)].curve,
                     pieces.isEmpty() ? QStringLiteral("nothing") : idsText(pieces));
  }
  toolLog(QStringLiteral("3D sketch Trim: trimmed %1 pieces: %2")
              .arg(static_cast<int>(picks.size()))
              .arg(left.join(QStringLiteral(", "))));
  return true;
}

// ---------------------------------------------------------------------------
// Break, Split at Point and Extend

void Sketch3dController::commitBreak() {
  const bool atPoint = m_tool == Sketch3dTool::Split;
  const CurvePick3 pick = *m_cut.hover;
  const QJsonObject command = m_cut.point.isEmpty() ? breakCommand(m_uid, pick, atPoint)
                                                    : breakAtPointCommand(m_uid, pick.curve, m_cut.point);
  QJsonObject result;
  if (commitSteps(command, {}, QStringLiteral("Break in %1").arg(m_model.name), &result)) {
    toolLog(QStringLiteral("3D sketch %1: %2 into %3")
                .arg(cutName(m_tool), pick.curve,
                     idsText(idsOf(result.value(QStringLiteral("pieces"))))));
  }
  updateCutHover();
}

QJsonObject Sketch3dController::extendTargetAt(const QPointF& position, QString* words) {
  if (!m_viewer.pickPointsReady()) {
    return {};
  }
  // What is in front: a face, a construction plane, or a point or curve of
  // another sketch (its plane).
  static const QRegularExpression feature(QStringLiteral("^F[0-9]+$"));
  for (const SelectionItem& item : m_viewer.itemsAt(position)) {
    if (item.kind == SelectKind::Face) {
      std::vector<SnapTarget> faces;
      addPickedCandidates(item, position, faces);
      if (faces.empty()) {
        continue; // out of sight
      }
      *words = faces.front().what;
      return {{QStringLiteral("face"), faces.front().source}};
    }
    if (item.kind == SelectKind::Plane && feature.match(item.owner).hasMatch()) {
      *words = QStringLiteral("plane %1").arg(item.owner);
      return {{QStringLiteral("construction"), item.owner}};
    }
    if ((item.kind == SelectKind::SketchCurve || item.kind == SelectKind::SketchPoint) && item.owner != m_uid &&
        feature.match(item.owner).hasMatch()) {
      *words = QStringLiteral("the plane of %1").arg(item.owner);
      return {{QStringLiteral("sketch"), item.owner}};
    }
  }
  return {};
}

void Sketch3dController::commitExtend() {
  const bool toPlane = pickingExtendTarget();
  const CurvePick3 pick = toPlane ? *m_cut.end : *m_cut.hover;
  const QString to = toPlane ? m_cut.targetWords : QString();
  const QJsonObject command = extendCommand(m_uid, pick, toPlane ? m_cut.target : QJsonObject());
  QJsonObject result;
  if (!commitSteps(command, {}, QStringLiteral("Extend in %1").arg(m_model.name), &result)) {
    return; // the end stays picked for another plane or face
  }
  const QString reached = result.value(QStringLiteral("reached")).toString();
  toolLog(QStringLiteral("3D sketch Extend: %1 to %2")
              .arg(pick.curve, !to.isEmpty() ? to : reached.isEmpty() ? QStringLiteral("its own start") : reached));
  dropCut();
  updateCutHover();
}

// ---------------------------------------------------------------------------
// Offset

void Sketch3dController::takeOffsetChain(const QStringList& picked) {
  m_cut = Cut();
  QStringList chain = picked;
  if (m_offsetChain) {
    std::vector<CurvePath3> curves;
    for (const Sketch3dCurve& curve : m_model.curves) {
      if (curve.type != QStringLiteral("reference")) {
        curves.push_back({curve.id, localPath(curve), curve.construction});
      }
    }
    for (const QString& id : picked) {
      chain << joinedChain(curves, id);
    }
    chain.removeDuplicates();
  }
  for (const QString& id : std::as_const(chain)) {
    if (const Sketch3dCurve* curve = m_model.curve(id)) {
      m_cut.chain << id;
      m_cut.chainPaths.push_back(localPath(*curve));
    }
  }
  if (m_cut.chain.isEmpty()) {
    return;
  }
  toolLog(QStringLiteral("3D sketch Offset: chain %1 picked").arg(idsText(m_cut.chain)));
  m_problem.clear();
  updateOffset();
  if (!m_cut.normal && !m_problem.isEmpty()) {
    // In no one plane: said at the pick, which is not kept.
    m_host.showError(m_problem);
    toolLog(QStringLiteral("3D sketch Offset: refused: %1").arg(m_problem));
    m_cut = Cut();
    return;
  }
  m_host.showHint(cutHint());
}

std::optional<QJsonValue> Sketch3dController::offsetDistance() const {
  if (m_offsetField.edited) {
    return m_offsetField.valid ? std::optional<QJsonValue>(m_offsetField.expression) : std::nullopt;
  }
  return m_cut.dragged ? std::optional<QJsonValue>(*m_cut.dragged) : std::nullopt;
}

void Sketch3dController::updateOffset() {
  m_cut.paths.clear();
  if (!m_cut.normal) {
    const auto answer = cutPreview(offsetCommand(m_uid, m_cut.chain, kPlaneProbe, std::nullopt, m_offsetRound, true));
    if (!answer) {
      return;
    }
    m_cut.normal = previewNormal(*answer);
  }
  // The pointer in the chain's plane: the side, and without a typed
  // Distance how far, to the hundredth of the unit the field shows. Out of
  // the view (a value is typed) both stay as they were.
  if (m_pointerInView && m_cut.normal && !m_cut.chainPaths.empty() && !m_cut.chainPaths.front().empty()) {
    const auto ray = rayAt(m_pointer);
    const auto at = ray ? onPlane(*ray, m_cut.chainPaths.front().front(), *m_cut.normal) : std::nullopt;
    if (at) {
      const double unitMm = millimetres() > 0.0 ? millimetres() : 1.0;
      const double away = std::round(distanceToPaths(m_cut.chainPaths, *at) / unitMm * 100.0) / 100.0 * unitMm;
      m_cut.toward = at;
      m_cut.dragged = away > 0.0 ? std::optional<double>(away) : std::nullopt;
    }
  }
  if (m_offsetField.edited && !m_offsetField.valid) {
    m_problem = tr("Distance: %1").arg(m_offsetField.problem);
    return;
  }
  if (const auto by = offsetDistance()) {
    if (const auto answer =
            cutPreview(offsetCommand(m_uid, m_cut.chain, *by, m_cut.toward, m_offsetRound, true))) {
      m_cut.paths = previewPaths(*answer);
    }
  }
}

void Sketch3dController::commitOffset() {
  const auto by = offsetDistance();
  if (!by) {
    const QString why = m_offsetField.edited ? tr("Distance: %1").arg(m_offsetField.problem)
                                             : tr("Move the pointer to the side the copy goes to, or type the Distance.");
    m_host.showError(why);
    toolLog(QStringLiteral("3D sketch Offset: refused: %1").arg(why));
    return; // the chain stays picked
  }
  const QStringList chain = m_cut.chain;
  QJsonObject result;
  if (!commitSteps(offsetCommand(m_uid, chain, *by, m_cut.toward, m_offsetRound), {},
                   QStringLiteral("Offset in %1").arg(m_model.name), &result)) {
    return;
  }
  toolLog(QStringLiteral("3D sketch Offset: made %1 from %2")
              .arg(idsText(idsOf(result.value(QStringLiteral("made")))), idsText(chain)));
  // The tool stays for the next chain, a typed Distance with it.
  dropCut();
  updateCutHover();
}

// ---------------------------------------------------------------------------
// The hint and what the view shows

QString Sketch3dController::cutHint() const {
  switch (m_tool) {
  case Sketch3dTool::Trim:
    return tr("Trim: click the part of a curve to remove, or drag across the parts to remove.");
  case Sketch3dTool::Extend:
    if (m_cut.end) {
      return tr("Extend: click the construction plane, the face or the sketch to extend %1 to.")
          .arg(entityName(m_model, m_cut.end->curve));
    }
    return m_extendToPlane ? tr("Extend: click a line, an arc or a spline near the end to extend.")
                           : tr("Extend: click near the end of a line, an arc or a spline to extend it to the next "
                                "curve it meets.");
  case Sketch3dTool::Break:
    return tr("Break: click a curve to split it where the curves around the click cross it or points lie on it.");
  case Sketch3dTool::Split:
    return tr("Split at Point: click a curve where it is to be split.");
  case Sketch3dTool::Offset:
    if (!m_cut.chain.isEmpty()) {
      return tr("Offset: move the pointer to the side and distance of the copy and click, or type the Distance and "
                "press Enter.");
    }
    return m_offsetChain ? tr("Offset: click a chain of curves that lies in one plane.")
                         : tr("Offset: click a curve that lies in one plane.");
  default:
    return QString();
  }
}

void Sketch3dController::addCutPreview(Sketch3dPreview& out) const {
  using Style = Sketch3dPreview::Style;
  const auto path = [&out](const Path3& points, Style style) {
    Sketch3dPreview::Path p;
    p.points = points;
    p.style = style;
    out.paths.push_back(std::move(p));
  };
  out.conflict = !m_problem.isEmpty();
  if (m_cut.sweeping) {
    path(m_cut.sweep, Style::Guide);
    for (const Path3& piece : m_cut.sweptPaths) {
      path(piece, Style::Remove);
    }
    return;
  }
  for (const Path3& chained : m_cut.chainPaths) {
    path(chained, Style::Guide);
  }
  const Style style = m_tool == Sketch3dTool::Trim ? Style::Remove : Style::Draw;
  for (const Path3& piece : m_cut.paths) {
    path(piece, style);
  }
  out.placed = m_cut.places;
  if (m_cut.end) {
    out.placed.push_back(m_cut.end->at);
  }
  if (m_cut.hover) {
    out.hover = m_cut.hover->at;
  }
  if (!m_cut.point.isEmpty() && !m_cut.places.empty()) {
    out.badge = entityName(m_model, m_cut.point); // in words (mitcad#1653)
    out.hover = m_cut.places.front();
    out.snapped = true;
  }
}

} // namespace mitcad::sketch
