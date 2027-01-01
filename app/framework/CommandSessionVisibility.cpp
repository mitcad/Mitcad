// SPDX-License-Identifier: MIT
// The browser's light bulbs while a command's panel is open (mitcad#295):
// visibility commands outside the command's undo range, and the preview
// and the highlights over the bodies shown afterwards.
//
// The range is what the session takes back or merges: an applied sketch
// preview (undone to m_appliedDepth on every change, merged on OK), an
// edit's roll-back of the marker (an undo step taken back on Cancel and OK,
// synchronously) and the asynchronous checkpoint (restored on Cancel and on
// a failed OK). A change runs after a sketch preview is taken back, so the
// preview applied again comes after it; a roll-back or a checkpoint taken
// back runs the recorded changes again. The parameter table's changes
// (mitcad#564, CommandSessionParameters.cpp) are recorded and run again
// with them, in their order.
#include "CommandSession.hpp"

#include <algorithm>
#include <exception>
#include <utility>

#include <QHash>
#include <QSet>
#include <QtLogging>

#include "../mcp/LogNames.hpp"
#include "Json.hpp"
#include "ShownTargets.hpp"

namespace mitcad {
namespace {

QString bodyKey(const QString& uid, const QString& occurrence) { return uid + QLatin1Char('@') + occurrence; }

} // namespace

bool CommandSession::runVisibility(const QJsonArray& commands, const QString& label) {
  return runOutsideRange(commands, label, false, nullptr);
}

// A light bulb or Isolate that the command set aside under this panel ran
// (mitcad#2769: Measure open over Extrude): this panel's picks and
// highlights follow the bodies shown now, as after its own.
void CommandSession::followVisibility() {
  visibilityChanged(false);
}

// The component activated (mitcad#960): add_feature goes into the active
// component, so a preview cached for a definition is another component's
// now. With the shown one gone from the cache, the change computes it
// again (visibilityChanged).
bool CommandSession::runActivation(const QJsonArray& commands, const QString& label) {
  if (m_done) {
    return false;
  }
  m_cache.clear();
  m_cacheOrder.clear();
  return runOutsideRange(commands, label, false, nullptr);
}

// The shown and hidden bodies of a new feature read again (mitcad#8054):
// another component is the active one now, or every body was hidden and one
// may be shown since. The panel's row follows. False when they are the same,
// and for an edit, which has none.
bool CommandSession::takeTargetsAgain() {
  if (m_done || isEditing() || !m_analysis.isEmpty()) {
    return false;
  }
  try {
    if (!takeShownTargets(m_state, m_def, m_host)) {
      return false;
    }
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("%1: the shown bodies were not read: %2")
                                .arg(m_def.name, logname::text(errorText(e)));
    return false;
  }
  if (m_presenter) {
    m_presenter->refresh(m_state);
  }
  return true;
}

// A parameter table's change (mitcad#564) goes the same way: outside the
// range, run again where the range is taken back.
bool CommandSession::runOutsideRange(const QJsonArray& commands, const QString& label, bool parameter,
                                     QString* refusal, const QString& busy) {
  if (m_done || commands.isEmpty()) {
    if (refusal != nullptr) {
      *refusal = tr("%1 has ended.").arg(m_def.name);
    }
    return false;
  }
  const bool activation = std::any_of(commands.begin(), commands.end(), [](const QJsonValue& command) {
    return command.toObject().value(QStringLiteral("cmd")).toString() == QStringLiteral("activate_component");
  });
  const auto changed = [this, commands, parameter, activation](bool done, bool sketchPreview) {
    if (parameter) {
      parametersChanged(commands.first().toObject(), done, sketchPreview);
      return;
    }
    // The bodies of the component active now are the ones to work on.
    const bool targets = activation && done && takeTargetsAgain();
    visibilityChanged(sketchPreview);
    if (targets) {
      schedulePreview();
    }
  };
  // A computation of the model in the way: said in words, nothing changed.
  const auto refuseBusy = [this, parameter, refusal, busy] {
    const QString why = !busy.isEmpty() ? busy
                        : parameter ? tr("%1 is computing: change the parameter when it is done.").arg(m_def.name)
                                  : tr("%1 is computing: change the visibility when it is done.").arg(m_def.name);
    m_host.showHint(why);
    qDebug().noquote() << QStringLiteral("%1 during %2 refused: it is computing")
                              .arg(parameter ? QStringLiteral("Parameter change") : QStringLiteral("Visibility"),
                                   m_def.name);
    if (refusal != nullptr) {
      *refusal = why;
    }
  };
  if (!m_host.asynchronousCommands()) {
    // A previewAsNew preview is drawn only: drawn again after the change.
    const bool sketchPreview = m_appliedDepth >= 0 || (m_def.previewAsNew && !m_shownKey.isEmpty());
    if (sketchPreview) {
      takeBackSketchPreview();
      if (m_def.previewAsNew) {
        m_shownKey.clear();
      }
    }
    const bool done =
        commands.size() == 1 ? m_host.runCommand(commands.first().toObject()) : m_host.runCommands(commands, label);
    if (done) {
      m_visibility.append(VisibilityChange{commands, label, parameter});
    } else if (!parameter && m_host.modelBusy()) {
      // A job that does not give way (mitcad#2769: Isolate while the
      // preview computes) refused it: why, not a silent no-op.
      refuseBusy();
    }
    if (commands.size() == 1) {
      m_host.refreshScene(); // runCommands shows the model itself
    }
    changed(done, sketchPreview);
    return done;
  }
  // Asynchronous: between the steps of the command's own jobs a change
  // would land inside what they take back.
  if (m_asyncPending || m_committing || m_finalizing || m_cancelRequested || m_host.modelBusy()) {
    refuseBusy();
    return false;
  }
  const int appliedDepth = m_appliedDepth;
  const bool sketchPreview = appliedDepth >= 0;
  m_asyncPending = true;
  const auto run = [this, commands, label, sketchPreview, parameter, changed](const CommandHost::AsyncResult& undone) {
    if (!undone.succeeded()) {
      m_asyncPending = false;
      if (!undone.error.isEmpty() && m_presenter) {
        m_presenter->setMessage(undone.error, NoticeLevel::Error);
      }
      schedulePreview();
      if (m_cancelRequested) { finishAsyncCancel(); }
      else { resumePendingCommit(); }
      return;
    }
    runVisibilityAsync(commands, label, [this, commands, label, sketchPreview, parameter,
                                         changed](const CommandHost::AsyncResult& result) {
      m_asyncPending = false;
      if (result.succeeded()) {
        m_visibility.append(VisibilityChange{commands, label, parameter});
      } else if (!result.error.isEmpty()) {
        m_host.showHint(result.error);
      }
      m_host.refreshScene();
      changed(result.succeeded(), sketchPreview);
      if (m_cancelRequested) { finishAsyncCancel(); }
      else { resumePendingCommit(); }
    });
  };
  if (!sketchPreview) {
    run({});
    return true;
  }
  if (m_def.sketchPreviewShown) {
    m_def.sketchPreviewShown(QJsonObject());
  }
  m_appliedDepth = -1;
  m_shownKey.clear();
  undoToDepthAsync(appliedDepth, [this, run, appliedDepth](const CommandHost::AsyncResult& undone) {
    if (!undone.succeeded()) {
      m_appliedDepth = appliedDepth; // still applied: taken back later
    }
    run(undone);
  });
  return true;
}

void CommandSession::runVisibilityAsync(const QJsonArray& commands, const QString& label,
                                        CommandHost::AsyncCompletion completion) {
  const int depth = undoDepth();
  commandSequenceAsync(commands, [this, depth, label, completion](const CommandHost::AsyncResult& result) {
    if (!result.succeeded()) {
      // Those before a refused one are taken back: one step or none.
      undoToDepthAsync(depth, [completion, result](const CommandHost::AsyncResult&) { completion(result); });
      return;
    }
    if (undoDepth() > depth + 1) {
      commandSequenceAsync(QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("merge_undo")},
                                                  {QStringLiteral("depth"), depth},
                                                  {QStringLiteral("label"), label}}},
                           completion);
      return;
    }
    completion(result);
  });
}

void CommandSession::reapplyVisibilityAsync(int index, CommandHost::AsyncCompletion completion) {
  if (index >= m_visibility.size()) {
    logKeptChanges();
    m_host.refreshScene();
    completion({});
    return;
  }
  const VisibilityChange change = m_visibility.at(index);
  runVisibilityAsync(change.commands, change.label, [this, index, completion](const CommandHost::AsyncResult&) {
    // One the model refuses now (its body gone at the marker) is skipped.
    reapplyVisibilityAsync(index + 1, completion);
  });
}

void CommandSession::settleVisibility() {
  if (m_host.asynchronousCommands() || !m_markerMoved || m_visibility.isEmpty() || m_startDepth < 0) {
    return;
  }
  // The roll-back and the changes after it, back to before the roll-back.
  undoSteps(m_startDepth).rollBack();
  if (undoDepth() <= m_startDepth) {
    m_markerMoved = false;
  }
  // The changes again, at the original marker: each its own undo step
  // before the edit's (one the model refuses there is skipped).
  for (const VisibilityChange& change : std::as_const(m_visibility)) {
    if (change.commands.size() == 1) {
      m_host.runCommand(change.commands.first().toObject());
    } else {
      m_host.runCommands(change.commands, change.label);
    }
  }
  m_host.refreshScene();
  logKeptChanges();
}

void CommandSession::logKeptChanges() const {
  qsizetype parameters = 0;
  for (const VisibilityChange& change : m_visibility) {
    parameters += change.parameter ? 1 : 0;
  }
  const qsizetype visibility = m_visibility.size() - parameters;
  if (visibility > 0 || parameters == 0) {
    qDebug().noquote() << QStringLiteral("Command %1: %2 visibility change(s) kept").arg(m_def.name).arg(visibility);
  }
  if (parameters > 0) {
    qDebug().noquote() << QStringLiteral("Command %1: %2 parameter change(s) kept").arg(m_def.name).arg(parameters);
  }
}

void CommandSession::visibilityChanged(bool sketchPreviewTakenBack) {
  if (m_done) {
    return;
  }
  m_host.forgetHandleFacts(); // of the bodies shown before (mitcad#8055)
  // What the view shows now: inputs on hidden bodies stay selected, not
  // highlighted.
  QSet<QString> shown;
  for (const BodyDisplay& body : m_host.modelBodies()) {
    shown.insert(bodyKey(QString::fromStdString(body.uid), QString::fromStdString(body.occurrence)));
  }
  m_shownBodies = shown;
  if (m_suspended) {
    // Set aside under another panel (mitcad#2769: Measure open over it):
    // nothing of its own is drawn or picked now. resume() draws the preview
    // again over the bodies shown then, computed anew, its highlights and
    // its picks.
    m_cache.clear();
    m_cacheOrder.clear();
    m_shownKey.clear();
    return;
  }
  if (sketchPreviewTakenBack || m_everyTargetHidden) {
    // Applied again, after the change; or refused with every body hidden, of
    // which one may be shown now (buildDefinition, mitcad#8054).
    schedulePreview();
  } else if (!redrawPreview()) {
    // A body shown now was changed by the command: its result was not
    // drawn, so the preview is computed again.
    m_cache.clear();
    m_cacheOrder.clear();
    m_shownKey.clear();
    schedulePreview();
  }
  updateHighlights();
  // Where the active input picks now (hidden bodies are not picked), for
  // UI tests.
  if (const InputDef* input = activeInput()) {
    showActiveKinds(input);
  }
  // The inputs that show what is shown follow it
  // (CommandDef::followsVisibility, mitcad#2222: a body hidden leaves the
  // Plates panel's first plate).
  if (m_def.followsVisibility) {
    refreshInputs();
  }
}

void CommandSession::designChangedBeside(const QString& why) {
  if (m_done) {
    return;
  }
  // The bodies shown now, the new ones too, as after a light bulb; nothing
  // computed of the design before stays.
  QSet<QString> shown;
  for (const BodyDisplay& body : m_host.modelBodies()) {
    shown.insert(bodyKey(QString::fromStdString(body.uid), QString::fromStdString(body.occurrence)));
  }
  m_shownBodies = shown;
  m_cache.clear();
  m_cacheOrder.clear();
  m_shownKey.clear();
  qDebug().noquote() << QStringLiteral("%1 checks its picks again after %2").arg(m_def.name, logname::text(why));
  refreshInputs();
  updateHighlights();
  if (const InputDef* input = activeInput()) {
    showActiveKinds(input);
  }
  schedulePreview(0);
}

bool CommandSession::redrawPreview() {
  if (m_def.sketchCommand || runsModelCommands() || m_def.accept || m_def.inspect || m_shownKey.isEmpty() ||
      (!m_previewOk && m_rowsLeftOut.isEmpty()) || m_previewCancelled) {
    return true; // no feature preview drawn (one of the complete rows is, mitcad#1813)
  }
  const auto cached = m_cache.constFind(m_shownKey);
  if (cached == m_cache.cend()) {
    return false;
  }
  const Preview earlier = cached.value();
  // The shapes of the bodies the command made or changed, as drawn before.
  QSet<QString> computed;
  for (const QJsonValue& value : earlier.report.value(QStringLiteral("bodies")).toArray()) {
    const QJsonObject body = value.toObject();
    if (body.value(QStringLiteral("changed")).toBool()) {
      computed.insert(body.value(QStringLiteral("uid")).toString());
    }
  }
  for (const QJsonValue& value : earlier.report.value(QStringLiteral("instances")).toArray()) {
    computed.insert(value.toObject().value(QStringLiteral("body")).toString());
  }
  QHash<QString, std::shared_ptr<geometry::Shape>> shapes;
  for (const BodyDisplay& body : earlier.bodies) {
    const QString uid = QString::fromStdString(body.uid);
    if (computed.contains(uid) && body.shape) {
      shapes.insert(uid, body.shape);
    }
  }
  bool missing = false;
  Preview preview = previewFromReport(earlier.report, [&shapes, &missing](const std::string& uid) {
    const auto shape = shapes.constFind(QString::fromStdString(uid));
    if (shape == shapes.cend()) {
      missing = true;
      return std::shared_ptr<geometry::Shape>();
    }
    return shape.value();
  });
  if (missing) {
    return false;
  }
  // Its clips at the view's plane (mitcad#943): computed again when they
  // lack a body it draws now.
  preview.section = earlier.section;
  if (!sectionCovers(preview)) {
    return false;
  }
  preview.tool = earlier.tool;
  preview.toolShape = earlier.toolShape;
  preview.toolPlacements = earlier.toolPlacements;
  preview.removedMaterial = earlier.removedMaterial;
  // The same exact preview: the basis of a drag proxy stays (mitcad#636).
  preview.toolMesh = earlier.toolMesh;
  preview.state = earlier.state;
  preview.structure = earlier.structure;
  // The other cached previews drew the bodies shown before.
  m_cache.clear();
  m_cacheOrder.clear();
  m_cache.insert(m_shownKey, preview);
  m_cacheOrder.append(m_shownKey);
  showPreview(preview, m_def.build(m_state, m_host).def.value(QStringLiteral("operation")).toString());
  return true;
}

bool CommandSession::onShownBody(const SelectionItem& item) const {
  if (!m_shownBodies) {
    return true;
  }
  switch (item.kind) {
  case SelectKind::Face:
  case SelectKind::Edge:
  case SelectKind::Vertex:
  case SelectKind::Body:
    return m_shownBodies->contains(bodyKey(item.owner, item.occurrence));
  default:
    return true;
  }
}

bool CommandSession::inPreviewHide(const SelectionItem& item) const {
  const auto under = [&item](const QString& hidden) {
    return item.occurrence == hidden || item.occurrence.startsWith(hidden + QLatin1Char('/'));
  };
  return std::any_of(m_previewHides.cbegin(), m_previewHides.cend(), under) ||
         std::any_of(m_previewUnhighlighted.cbegin(), m_previewUnhighlighted.cend(), under);
}

// A feature that changes the bodies it picks, on another component's body
// (mitcad#1634): the picks the host decides by, the picks it drops when the
// panel's Activate button activates one component, the notice and the
// button.
Selection CommandSession::picksOf(const QStringList& inputs) const {
  Selection picks;
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type == InputDef::Type::Selection && inputs.contains(slot.def->id)) {
      picks += m_state.items(slot.key);
    }
  }
  return picks;
}

int CommandSession::keepPicks(const QStringList& inputs, const std::function<bool(const SelectionItem&)>& keep) {
  int dropped = 0;
  QStringList changed;
  for (const Slot& slot : slotsOf(false)) {
    if (slot.def->type != InputDef::Type::Selection || !inputs.contains(slot.def->id)) {
      continue;
    }
    Selection& items = m_state.items(slot.key);
    Selection kept;
    for (const SelectionItem& item : std::as_const(items)) {
      if (keep(item)) {
        kept.append(item);
      }
    }
    if (kept.size() != items.size()) {
      dropped += static_cast<int>(items.size() - kept.size());
      items = kept;
      changed << slot.key;
    }
  }
  if (!changed.isEmpty()) {
    if (m_presenter) {
      m_presenter->refresh(m_state);
    }
    for (const QString& key : std::as_const(changed)) {
      selectionChanged(key);
    }
  }
  return dropped;
}

void CommandSession::setActivationNotice(const QString& text) {
  m_activationNotice = text;
  if (text.isEmpty()) {
    // The next preview's message follows without it.
    qDebug().noquote() << QStringLiteral("Panel %1 notice cleared").arg(m_def.name);
    showPanelMessage(QString(), NoticeLevel::Information);
    return;
  }
  QString logged = text;
  logged.replace(QLatin1Char('\n'), QStringLiteral(" "));
  qDebug().noquote() << QStringLiteral("Panel %1 notice: %2").arg(m_def.name, logname::text(logged));
  showPanelMessage(text, NoticeLevel::Information);
}

void CommandSession::setHiddenText(const QString& key, const QString& text) {
  if (m_done || m_state.text(key) == text) {
    return;
  }
  m_state.setText(key, text);
  qDebug().noquote() << QStringLiteral("Panel %1 %2: %3")
                            .arg(m_def.name, key, text.isEmpty() ? QStringLiteral("none") : text);
}

void CommandSession::showRefusal(const QString& message) {
  if (m_done || message.isEmpty()) {
    return;
  }
  QString logged = message;
  logged.replace(QLatin1Char('\n'), QStringLiteral(" "));
  qDebug().noquote() << QStringLiteral("Panel %1 refused: %2").arg(m_def.name, logname::text(logged));
  showPanelMessage(message, NoticeLevel::Error);
}

void CommandSession::updateActivationOffer() {
  const QJsonObject offer = m_done || isEditing() ? QJsonObject() : m_host.activationOffer(*this);
  if (offer == m_activationOffer) {
    return;
  }
  m_activationOffer = offer;
  const QString name = offer.value(QStringLiteral("name")).toString();
  if (name.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Panel %1 offers no activation").arg(m_def.name);
  } else {
    qDebug().noquote() << QStringLiteral("Panel %1 offers: Activate %2 (drops %3)")
                              .arg(m_def.name, name)
                              .arg(offer.value(QStringLiteral("drops")).toInt());
  }
  if (m_presenter) {
    m_presenter->setMessageAction(name.isEmpty() ? QString() : tr("Activate %1").arg(name),
                                  tr("Activate this component and keep only the picks in it"));
  }
}

} // namespace mitcad
