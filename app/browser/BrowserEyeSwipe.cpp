// SPDX-License-Identifier: MIT
// The Browser's eye swipe (mitcad#5167, GitHub mitcad/Mitcad#1700): a press
// on a row's eye dragged over the eyes of other rows of its type under the
// same parent row (mitcad#6255) sets them all to the first row's new state,
// one undo step (BrowserController.hpp, "The eye swipe").
// The rows' rules: EyeSwipe.cpp; the pointer: BrowserTree (BrowserPanel.cpp).
#include "BrowserController.hpp"

#include <utility>

#include <QtLogging>

#include "DocumentHost.hpp"

namespace mitcad {

void BrowserController::eyePressed(const BrowserNode& node) {
  // Where the undo history is before the press's toggle: a swipe from this
  // press makes its steps one with those of the rows it passes.
  m_host.beforeCountedSteps();
  m_eyeMark = m_host.visibilityMark();
  m_eyeMarkPath = node.path;
  toggleVisibility(node);
}

eye_swipe::Row BrowserController::swipeRow(const BrowserNode& node) const {
  eye_swipe::Row row;
  // The Origin folder's origin is drawn only with View › Show › Origins on
  // too (toggleVisibility); a selection set's eye is on while all of its
  // rows are shown (BrowserPanel::applySetEyes).
  // An occurrence's Origin folder's eye is its own (mitcad#6001).
  row.shown = node.type == BrowserNode::Type::Origin && node.occurrence.isEmpty()
                  ? node.visible && m_snapshot.showOrigins
                  : node.visible;
  row.isolatedOut = node.isolatedOut && node.visible && !m_snapshot.isolation.isEmpty();
  row.hiddenWithParent = !node.hiddenWith.isEmpty();
  if (node.type == BrowserNode::Type::Body) {
    row.followsCondition = !m_snapshot.bodies.value(node.uid).visibleWhen.isEmpty();
  } else if (node.type == BrowserNode::Type::Component && !node.occurrence.isEmpty()) {
    row.followsCondition = !occurrenceCondition(node.occurrence).isEmpty();
  }
  return row;
}

namespace {

eye_swipe::Kind swipeKind(const BrowserNode& node) {
  if (node.type == BrowserNode::Type::Body) {
    return eye_swipe::Kind::Body;
  }
  if (node.type == BrowserNode::Type::Component && !node.occurrence.isEmpty()) {
    return eye_swipe::Kind::Occurrence;
  }
  return eye_swipe::Kind::Other;
}

QString rowPath(const BrowserNode& node) { return node.path.isEmpty() ? node.name : node.path; }

} // namespace

void BrowserController::eyeSwipeStarted(const BrowserNode& first, const QString& key) {
  // A simulation study's eye shows one study's results (mitcad#5924): no
  // swipe from it.
  if (first.type == BrowserNode::Type::SimulationStudy) {
    return;
  }
  m_swipe = EyeSwipe();
  m_swipe.active = true;
  m_swipe.first = first;
  m_swipe.firstKey = key;
  // The first row's new state, as its press set it: its eye turned on or
  // off (a row dimmed by Isolate or hidden by an occurrence above is shown
  // by its click).
  if (first.type == BrowserNode::Type::SelectionSet) {
    m_swipe.show = !first.visible;
  } else if (first.type == BrowserNode::Type::Origin && first.occurrence.isEmpty()) {
    m_swipe.show = !(first.visible && m_snapshot.showOrigins);
  } else {
    m_swipe.show = !BrowserPanel::eyeShown(first);
  }
  // Outside a command's panel the rows change as they are passed, from the
  // undo depth before the first row's press; during one at the release.
  const int now = m_host.visibilityMark();
  m_swipe.mark = now < 0 ? -1 : (m_eyeMarkPath == first.path && m_eyeMark >= 0 ? m_eyeMark : now);
  m_swipe.kinds << swipeKind(first);
  if (m_swipe.mark < 0) {
    m_swipe.joining = m_snapshot.isolation;
  }
  qDebug().noquote() << QStringLiteral("Eye swipe from %1: %2%3")
                            .arg(rowPath(first), m_swipe.show ? QStringLiteral("showing") : QStringLiteral("hiding"),
                                 m_swipe.mark < 0 ? QStringLiteral(" at the release") : QString());
}

void BrowserController::eyeSwipePassed(const QString& key) {
  if (!m_swipe.active) {
    return;
  }
  // The row as it is now: an earlier row of the swipe may have hidden it
  // with an occurrence above it.
  const BrowserNode node = m_browser->nodeOfKey(key);
  // Simulation studies' eyes take no part in a swipe (mitcad#5924).
  if (!node.isValid() || !node.hasEye || node.type == BrowserNode::Type::SimulationStudy) {
    return;
  }
  const QString path = rowPath(node);
  const eye_swipe::Pass pass = eye_swipe::pass(swipeRow(node), m_swipe.show);
  if (pass == eye_swipe::Pass::Already) {
    qDebug().noquote() << QStringLiteral("Eye swipe row %1: already so").arg(path);
    return;
  }
  if (pass != eye_swipe::Pass::Set) {
    m_swipe.left << node.name;
    qDebug().noquote() << QStringLiteral("Eye swipe row %1: left (%2)")
                              .arg(path, pass == eye_swipe::Pass::Isolated           ? QStringLiteral("isolate")
                                         : pass == eye_swipe::Pass::HiddenWithParent ? QStringLiteral("hidden above")
                                                                                     : QStringLiteral("show when"));
    return;
  }
  // A row whose eye works only outside commands (a flat pattern's): left
  // during one, as its click is refused.
  if (!visibilityInEveryMode(node) && !m_host.canChangeModel(true)) {
    m_swipe.left << node.name;
    qDebug().noquote() << QStringLiteral("Eye swipe row %1: left (not now)").arg(path);
    return;
  }
  const bool live = m_swipe.mark >= 0;
  QJsonArray commands;
  QString label;
  if (!swipeRowCommands(node, m_swipe.show, commands, label, live ? nullptr : &m_swipe.joining)) {
    return;
  }
  const QString verb = m_swipe.show ? QStringLiteral("shown") : QStringLiteral("hidden");
  if (live) {
    // Its own step until the release joins them (the view shows it now).
    if (commands.isEmpty() ||
        !m_host.runVisibilityCommands(commands,
                                      label.isEmpty() ? (m_swipe.show ? tr("Show %1") : tr("Hide %1")).arg(node.name)
                                                      : label)) {
      m_swipe.left << node.name;
      qDebug().noquote() << QStringLiteral("Eye swipe row %1: refused").arg(path);
      return;
    }
  } else {
    // During a command's panel: its eye shows the change, its light bulb
    // changes at the release.
    for (const QJsonValue& command : std::as_const(commands)) {
      m_swipe.deferred.append(command);
    }
    m_browser->previewEye(key, m_swipe.show);
  }
  m_swipe.set << node.name;
  m_swipe.kinds << swipeKind(node);
  qDebug().noquote() << QStringLiteral("Eye swipe row %1: %2").arg(path, verb);
}

void BrowserController::eyeSwipeEnded(bool cancelled) {
  if (!m_swipe.active) {
    return;
  }
  EyeSwipe swipe = std::exchange(m_swipe, EyeSwipe());
  m_eyeMark = -1;
  m_eyeMarkPath.clear();
  const QString first = rowPath(swipe.first);
  const bool live = swipe.mark >= 0;
  if (cancelled) {
    // Esc: every row as before the swipe, the first row's press too.
    if (live) {
      m_host.takeBackVisibilitySteps(swipe.mark);
    } else {
      m_browser->rebuild(m_snapshot, m_originShown); // the eyes drawn as the design has them
      const BrowserNode now = m_browser->nodeOfKey(swipe.firstKey);
      if (now.isValid() && now.hasEye) {
        toggleVisibility(now); // its press taken back as a second click
      }
    }
    qDebug().noquote() << eye_swipe::takenBackLine(first, 1 + static_cast<int>(swipe.set.size()));
    return;
  }
  QString label;
  switch (eye_swipe::label(swipe.kinds)) {
  case eye_swipe::Label::Bodies:
    label = swipe.show ? tr("Show Bodies") : tr("Hide Bodies");
    break;
  case eye_swipe::Label::Components:
    label = swipe.show ? tr("Show Components") : tr("Hide Components");
    break;
  case eye_swipe::Label::Selection:
    label = swipe.show ? tr("Show Selection") : tr("Hide Selection");
    break;
  }
  if (live) {
    // The first row's step and those of the rows passed: one (a swipe that
    // changed the first row alone keeps its step's own name).
    m_host.joinVisibilitySteps(swipe.mark, label);
  } else {
    if (swipe.joining != m_snapshot.isolation) {
      swipe.deferred.append(swipeIsolationCommand(swipe.joining));
    }
    if (!swipe.deferred.isEmpty() && !m_host.runVisibilityCommands(swipe.deferred, label)) {
      swipe.left << swipe.set;
      swipe.set.clear();
      m_browser->rebuild(m_snapshot, m_originShown);
    }
  }
  if (!swipe.left.isEmpty()) {
    m_host.showStatus(tr("Some rows were left as they are: dimmed by Isolate, hidden with a component above them, "
                         "or following a Show When condition."),
                      NoticeLevel::Information);
  }
  qDebug().noquote() << eye_swipe::endLine(first, swipe.show, swipe.set, swipe.left);
}

} // namespace mitcad
