// SPDX-License-Identifier: MIT
// Joint, As-Built Joint, Rigid Group and Constraint Set on picks that
// lie under another component than the active one (mitcad#1856;
// app/COMMANDS.md "The component that holds the picks"). A feature of these
// goes into one component and moves, joins or holds only that component's
// own occurrences: one made in a sub-assembly cannot mount it in its
// parent. Right after a pick, the picks so far are given to the model's
// `joint_holder` query; when the lowest component that holds them all is
// not the active one, the preference (browser/JointHolderQuestion.hpp)
// decides, or a question asks, whether the feature goes there. The answer
// is kept in the panel's hidden inputs: "holder" (the component, which the
// command's add_feature then names, the active one staying active) or
// "kept" (declined: not asked again for that component while the panel is
// open). The pick goes in after it and the preview follows.
//
// The selection made before the command (mitcad#1864) is decided the same
// way, once its picks are in the panel's inputs and before the panel opens:
// its first preview is computed in the component chosen.
//
// A holder this design cannot change (a linked design or a component inside
// one, mitcad#4005) is never offered, whatever the preference: where making
// the rigid placements between the active component and it Flexible frees
// the picked parts, the question offers that (set_occurrence_flexible,
// outside the panel's undo range) and the feature stays in the active
// component; else it says why and offers Edit in Place. With those
// placements Flexible already and the picks free in them, nothing is asked.
#include "MainWindow.hpp"

#include <exception>

#include <QJsonArray>
#include <QJsonObject>
#include <QPointer>
#include <QTimer>
#include <QtLogging>

#include "browser/JointHolderQuestion.hpp"
#include "files/LinkedSource.hpp"
#include "framework/Diagnostics.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {

namespace {

const QString kHolder = QStringLiteral("holder");
const QString kKept = QStringLiteral("kept");

} // namespace

bool MainWindow::decideJointHolder(CommandSession& session, const QJsonArray& paths, QString& notice) {
  if (paths.size() < 2) {
    return false;
  }
  // Copied: the question's own event loop may end the panel.
  const QString command = session.def().id;
  const QString name = session.def().name;
  const QPointer<CommandSession> guard(&session);
  QJsonObject answer;
  // The query and the question's preparation, on a UI test's slow step
  // (mitcad#5772: a pick that asks took 2 s outside the pick place
  // searches); ended before the question, whose own event loop runs the
  // next steps.
  ScopedTiming preparing("joint holder question");
  try {
    ScopedTiming query("joint holder query");
    answer = queryObject({{QStringLiteral("query"), QStringLiteral("joint_holder")},
                          {QStringLiteral("occurrences"), paths}});
  } catch (const std::exception& e) {
    qDebug().noquote() << QStringLiteral("%1 component not found: %2")
                              .arg(name, logname::text(QString::fromUtf8(e.what())));
    return false;
  }
  // A rigid group's members reach the free parts of Flexible placements
  // as a joint's sides do (mitcad#4009): the same offers.
  // A linked holder (mitcad#4005): Edit in Place where the window offers it
  // for that design, as the linked notice does (mitcad#3617).
  const QString linked = answer.value(QStringLiteral("linked")).toString();
  const bool editInPlace =
      !linked.isEmpty() && !m_inPlaceHolder &&
      linkedSourceCommands(m_snapshot, linked, windowReadOnly(), [this](const QString& link) {
        return linkWithoutAccess(link);
      }).editInPlace;
  const JointHolderOffer offer = jointHolderOffer(answer, editInPlace);
  const QString component = answer.value(QStringLiteral("component")).toString();
  const QString held = session.state().text(kHolder);
  const JointHolderStep step = jointHolderStep(answer, held, session.state().text(kKept), jointHolderPreference(),
                                               m_mcpRequestActive || m_mcpPicking, offer);
  if (step == JointHolderStep::None) {
    if (answer.value(QStringLiteral("flexible")).toObject().value(QStringLiteral("free")).toBool(false)) {
      qDebug().noquote() << QStringLiteral("%1 component: %2 joins the free parts of Flexible %3")
                                .arg(name, answer.value(QStringLiteral("active_name")).toString(),
                                     answer.value(QStringLiteral("flexible"))
                                         .toObject()
                                         .value(QStringLiteral("names"))
                                         .toVariant()
                                         .toStringList()
                                         .join(QStringLiteral(", ")));
    }
    return false;
  }
  if (step == JointHolderStep::Clear) {
    session.setHiddenText(kHolder, QString());
    notice.clear();
    return true;
  }
  const JointHolderQuestion question = jointHolderQuestion(answer, command, offer);
  preparing.finish();
  if (offer != JointHolderOffer::Holder) {
    return answerLinkedHolder(session, question, name, held, notice);
  }
  bool useHolder = step == JointHolderStep::UseHolder;
  if (step == JointHolderStep::UseHolder) {
    qDebug().noquote() << QStringLiteral("%1 component by the preference: %2 (holds the picks; %3 active)")
                              .arg(name, question.holder, question.active);
  } else if (step == JointHolderStep::KeepActive) {
    qDebug().noquote() << QStringLiteral("%1 component by the preference: keep %2 (%3 holds the picks)")
                              .arg(name, question.active, question.holder);
  } else {
    QString logged = question.text();
    logged.replace(QLatin1Char('\n'), QLatin1Char(' '));
    qDebug().noquote() << QStringLiteral("%1 component asked: %2 [%3, %4]")
                              .arg(name, logname::text(logged), question.makeButton(), question.keepButton())
                              .remove(QLatin1Char('&'));
    const JointHolderAnswer reply = askJointHolder(this, question, name);
    const QString again = reply.dontAskAgain ? QStringLiteral(", don't ask again") : QString();
    qDebug().noquote() << QStringLiteral("%1 component answer: %2%3")
                              .arg(name,
                                   reply.useHolder ? QStringLiteral("make it in %1").arg(question.holder)
                                                   : QStringLiteral("keep %1").arg(question.active),
                                   again);
    if (reply.dontAskAgain) {
      // Preferences > Assembly asks again.
      const JointHolderChoice choice = reply.useHolder ? JointHolderChoice::Holder : JointHolderChoice::Active;
      saveJointHolderPreference(choice);
      qDebug().noquote() << QStringLiteral("Preferences: when the picks are in another component %1")
                                .arg(jointHolderChoiceId(choice));
    }
    useHolder = reply.useHolder;
  }
  // The question's own event loop: the panel may have ended meanwhile.
  if (!guard) {
    return false;
  }
  if (useHolder) {
    session.setHiddenText(kKept, QString());
    session.setHiddenText(kHolder, component);
    notice = question.notice(name);
    return true;
  }
  session.setHiddenText(kHolder, QString());
  session.setHiddenText(kKept, component);
  if (!held.isEmpty()) {
    notice.clear();
    return true;
  }
  return false;
}

bool MainWindow::answerLinkedHolder(CommandSession& session, const JointHolderQuestion& question,
                                    const QString& name, const QString& held, QString& notice) {
  const QPointer<CommandSession> guard(&session);
  QString logged = question.text();
  logged.replace(QLatin1Char('\n'), QLatin1Char(' '));
  qDebug().noquote() << QStringLiteral("%1 component asked: %2 [%3, %4]")
                            .arg(name, logname::text(logged), question.makeButton(), question.keepButton())
                            .remove(QLatin1Char('&'));
  const JointHolderAnswer reply = askJointHolder(this, question, name);
  const bool flexible = question.offer == JointHolderOffer::Flexible;
  const QString placements = question.flexibleNames.join(QStringLiteral(", "));
  if (!reply.useHolder) {
    qDebug().noquote() << QStringLiteral("%1 component answer: %2")
                              .arg(name, flexible ? QStringLiteral("leave %1 rigid").arg(placements)
                                                  : QStringLiteral("keep %1").arg(question.active));
  }
  // The question's own event loop: the panel may have ended meanwhile.
  if (!guard) {
    return false;
  }
  // Answered for this component while the panel is open; the feature stays
  // in the active component either way.
  session.setHiddenText(kHolder, QString());
  session.setHiddenText(kKept, question.component);
  if (!reply.useHolder) {
    if (!held.isEmpty()) {
      notice.clear();
      return true;
    }
    return false;
  }
  if (flexible) {
    qDebug().noquote() << QStringLiteral("%1 component answer: make %2 Flexible").arg(name, placements);
    // Inside the panel: outside its undo range, kept on Cancel, as an
    // activation for a pick is (each placement its own undo step).
    QJsonArray commands;
    for (const QString& occurrence : question.flexible) {
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_occurrence_flexible")},
                                  {QStringLiteral("occurrence"), occurrence},
                                  {QStringLiteral("flexible"), true}});
    }
    if (!session.runActivation(commands, tr("Make %1 Flexible").arg(placements))) {
      qDebug().noquote() << QStringLiteral("%1: making %2 Flexible refused: %3")
                                .arg(name, placements, logname::text(m_lastError));
      return false;
    }
    qDebug().noquote() << QStringLiteral("%1 Flexible for %2").arg(placements, name);
    notice = question.flexibleNotice(name);
    return true;
  }
  // Edit in Place of the linked holder (mitcad#3894's command): the panel
  // ends first, once the pick or the start that asked has returned; then
  // the linked design is edited here with the holder active.
  qDebug().noquote() << QStringLiteral("%1 component answer: edit %2 in place").arg(name, question.linkedName);
  const QString target = question.component;
  afterEventWhenReadable(*this, this, [this, target] {
    cancelCommands();
    editInPlace(target);
  });
  return false;
}

bool MainWindow::holderPickComing(const CommandDef& def, const InputDef& input, const SelectionItem& item) {
  const QStringList inputs = jointHolderInputs(def.id);
  if (inputs.isEmpty() || !m_session) {
    return false;
  }
  if (!inputs.contains(input.id)) {
    return true; // a motion origin, a value: where the feature goes stays
  }
  // The picks once this one is in: an input of one item takes it instead
  // of what it holds (not a constraint's row, whose inputs share their ids
  // with the other rows').
  QStringList before = inputs;
  if (input.max == 1 && def.id != QLatin1String("assemble.constraint")) {
    before.removeAll(input.id);
  }
  QJsonArray paths;
  for (const SelectionItem& pick : m_session->picksOf(before)) {
    paths.append(pick.occurrence);
  }
  paths.append(item.occurrence);
  QString notice;
  if (decideJointHolder(*m_session, paths, notice) && m_session) {
    m_session->setActivationNotice(notice);
  }
  return true;
}

QString MainWindow::holderForPreselection(CommandSession& session) {
  const QStringList inputs = jointHolderInputs(session.def().id);
  if (inputs.isEmpty() || session.isEditing()) {
    return QString();
  }
  QJsonArray paths;
  for (const SelectionItem& pick : session.picksOf(inputs)) {
    paths.append(pick.occurrence);
  }
  if (paths.size() >= 2) {
    qDebug().noquote() << QStringLiteral("%1 component of the selection made before it: %2 pick(s)")
                              .arg(session.def().name)
                              .arg(paths.size());
  }
  QString notice;
  decideJointHolder(session, paths, notice);
  return notice;
}

} // namespace mitcad
