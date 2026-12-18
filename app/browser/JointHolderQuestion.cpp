// SPDX-License-Identifier: MIT
#include "JointHolderQuestion.hpp"

#include <QCheckBox>
#include <QCoreApplication>
#include <QJsonArray>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>

#include "../framework/Dialogs.hpp"

namespace mitcad {

namespace {

const char* const kSetting = "assembly/jointComponent";

// A name for a button: its own ampersands are no mnemonics.
QString literal(const QString& name) {
  QString escaped = name;
  escaped.replace(QLatin1Char('&'), QStringLiteral("&&"));
  return escaped;
}

// "Frame", "Frame and in Shaft Roller", "A, in B and in C": the names after
// "in" of the question's first sentence.
QString inList(const QStringList& names) {
  if (names.size() < 2) {
    return names.value(0);
  }
  const QStringList inFront = names.mid(0, names.size() - 1);
  return QCoreApplication::translate("JointHolder", "%1 and in %2")
      .arg(inFront.join(QCoreApplication::translate("JointHolder", ", in ")), names.last());
}

// "Bottom:1", "Bottom:1 and Top:1", "A:1, B:1 and C:1": the placements the
// Flexible offer names (mitcad#4005).
QString andList(const QStringList& names) {
  if (names.size() < 2) {
    return names.value(0);
  }
  const QStringList inFront = names.mid(0, names.size() - 1);
  return QCoreApplication::translate("JointHolder", "%1 and %2").arg(inFront.join(QStringLiteral(", ")), names.last());
}

} // namespace

QString jointHolderChoiceId(JointHolderChoice choice) {
  switch (choice) {
  case JointHolderChoice::Holder:
    return QStringLiteral("holder");
  case JointHolderChoice::Active:
    return QStringLiteral("active");
  case JointHolderChoice::Ask:
    break;
  }
  return QStringLiteral("ask");
}

QString jointHolderChoiceText(JointHolderChoice choice) {
  switch (choice) {
  case JointHolderChoice::Holder:
    return QCoreApplication::translate("JointHolder", "Use the component that holds both");
  case JointHolderChoice::Active:
    return QCoreApplication::translate("JointHolder", "Keep the active component");
  case JointHolderChoice::Ask:
    break;
  }
  return QCoreApplication::translate("JointHolder", "Ask");
}

JointHolderChoice jointHolderChoiceOf(const QString& id) {
  if (id == QLatin1String("holder")) {
    return JointHolderChoice::Holder;
  }
  if (id == QLatin1String("active")) {
    return JointHolderChoice::Active;
  }
  return JointHolderChoice::Ask;
}

QStringList jointHolderInputs(const QString& command) {
  if (command == QLatin1String("assemble.joint") || command == QLatin1String("assemble.as_built_joint")) {
    return {QStringLiteral("a"), QStringLiteral("b")};
  }
  if (command == QLatin1String("assemble.rigid_group")) {
    return {QStringLiteral("occurrences")};
  }
  if (command == QLatin1String("assemble.constraint") || command == QLatin1String("assemble.constraint_one")) {
    // A center's second face on each side (mitcad#3495: Second Moving Face).
    return {QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("b2"), QStringLiteral("a2")};
  }
  return {};
}

JointHolderOffer jointHolderOffer(const QJsonObject& answer, bool editInPlace) {
  // Answers without the field (a model before mitcad#4005): as before.
  if (answer.value(QStringLiteral("editable")).toBool(true)) {
    return JointHolderOffer::Holder;
  }
  const QJsonObject flexible = answer.value(QStringLiteral("flexible")).toObject();
  // A rigid group too (mitcad#4009): its members reach the free parts of
  // Flexible placements as a joint's sides do.
  if (!flexible.isEmpty() && !flexible.contains(QStringLiteral("held")) &&
      !flexible.value(QStringLiteral("make")).toArray().isEmpty()) {
    return JointHolderOffer::Flexible;
  }
  if (editInPlace && !answer.value(QStringLiteral("linked")).toString().isEmpty()) {
    return JointHolderOffer::EditInPlace;
  }
  return JointHolderOffer::Nothing;
}

JointHolderStep jointHolderStep(const QJsonObject& answer, const QString& held, const QString& kept,
                                JointHolderChoice preference, bool agent, JointHolderOffer offer) {
  // The active component holds them as it should, or no component joins
  // them (the panel's refusal says why): the active one, as before.
  if (answer.value(QStringLiteral("relation")).toString() == QLatin1String("same") ||
      answer.contains(QStringLiteral("error"))) {
    return held.isEmpty() ? JointHolderStep::None : JointHolderStep::Clear;
  }
  // The placements between them Flexible and the picks free there
  // (mitcad#4005): the active component's feature moves them as they are.
  // A rigid group joins them so too (mitcad#4009).
  if (answer.value(QStringLiteral("flexible")).toObject().value(QStringLiteral("free")).toBool(false)) {
    return held.isEmpty() ? JointHolderStep::None : JointHolderStep::Clear;
  }
  const QString component = answer.value(QStringLiteral("component")).toString();
  if (held == component || kept == component) {
    return JointHolderStep::None; // answered for this component already
  }
  // A holder this design cannot change is never where the feature goes,
  // whatever the preference: a person is asked about Flexible or Edit in
  // Place; an agent's request and nothing to offer stay in the active
  // component, whose refusal says why.
  if (offer == JointHolderOffer::Nothing) {
    return held.isEmpty() ? JointHolderStep::None : JointHolderStep::Clear;
  }
  if (offer != JointHolderOffer::Holder) {
    return agent ? JointHolderStep::None : JointHolderStep::Ask;
  }
  switch (preference) {
  case JointHolderChoice::Holder:
    return JointHolderStep::UseHolder;
  case JointHolderChoice::Active:
    return JointHolderStep::KeepActive;
  case JointHolderChoice::Ask:
    break;
  }
  // An agent's request is never held by a question it cannot answer: the
  // active component, and its refusal.
  return agent ? JointHolderStep::None : JointHolderStep::Ask;
}

JointHolderChoice jointHolderPreference() {
  return jointHolderChoiceOf(QSettings().value(QLatin1String(kSetting)).toString());
}

void saveJointHolderPreference(JointHolderChoice choice) {
  QSettings().setValue(QLatin1String(kSetting), jointHolderChoiceId(choice));
}

QString madeWhat(const QString& command) {
  if (command == QLatin1String("assemble.joint")) {
    return QCoreApplication::translate("JointHolder", "A joint");
  }
  if (command == QLatin1String("assemble.as_built_joint")) {
    return QCoreApplication::translate("JointHolder", "An as-built joint");
  }
  if (command == QLatin1String("assemble.rigid_group")) {
    return QCoreApplication::translate("JointHolder", "A rigid group");
  }
  if (command == QLatin1String("assemble.constraint") || command == QLatin1String("assemble.constraint_one")) {
    return QCoreApplication::translate("JointHolder", "A constraint");
  }
  return QString();
}

JointHolderQuestion jointHolderQuestion(const QJsonObject& answer, const QString& command, JointHolderOffer offer) {
  JointHolderQuestion question;
  question.offer = offer;
  question.linked = answer.value(QStringLiteral("linked")).toString();
  question.linkedName = answer.value(QStringLiteral("linked_name")).toString();
  const QJsonObject flexible = answer.value(QStringLiteral("flexible")).toObject();
  for (const QJsonValue& value : flexible.value(QStringLiteral("make")).toArray()) {
    question.flexible << value.toString();
  }
  for (const QJsonValue& value : flexible.value(QStringLiteral("make_names")).toArray()) {
    question.flexibleNames << value.toString();
  }
  question.held = flexible.value(QStringLiteral("held")).toString();
  question.component = answer.value(QStringLiteral("component")).toString();
  question.holder = answer.value(QStringLiteral("name")).toString();
  question.active = answer.value(QStringLiteral("active_name")).toString();
  question.relation = answer.value(QStringLiteral("relation")).toString();
  question.whole = answer.value(QStringLiteral("whole")).toString();
  question.made = madeWhat(command);
  question.joins = command == QLatin1String("assemble.rigid_group");
  const QJsonArray picks = answer.value(QStringLiteral("picks")).toArray();
  question.picks = static_cast<int>(picks.size());
  // By the components' names; by the occurrences' when two of them have
  // one name (two placements of one component, or two components named
  // alike), so that the question tells them apart.
  QStringList names;
  QStringList occurrences;
  for (const QJsonValue& value : picks) {
    const QJsonObject pick = value.toObject();
    names << pick.value(QStringLiteral("name")).toString();
    const QString occurrence = pick.value(QStringLiteral("occurrence")).toString();
    occurrences << (occurrence.isEmpty() ? question.holder : occurrence);
  }
  for (int i = 0; i < names.size(); ++i) {
    bool shared = false;
    for (int j = 0; j < names.size(); ++j) {
      shared = shared || (j != i && names.at(j) == names.at(i) && occurrences.at(j) != occurrences.at(i));
    }
    const QString shown = shared ? occurrences.at(i) : names.at(i);
    if (!question.picked.contains(shown)) {
      question.picked << shown;
    }
  }
  return question;
}

QString JointHolderQuestion::text() const {
  const bool two = picks == 2;
  QString where;
  if (picked.size() == 1) {
    where = two ? QCoreApplication::translate("JointHolder", "Both picks are in %1.").arg(picked.first())
                : QCoreApplication::translate("JointHolder", "The picks are all in %1.").arg(picked.first());
  } else if (two) {
    where = QCoreApplication::translate("JointHolder", "The two picks are in %1.").arg(inList(picked));
  } else {
    where = QCoreApplication::translate("JointHolder", "The picks are in %1.").arg(inList(picked));
  }
  // A linked holder (mitcad#4005): never made there.
  if (offer == JointHolderOffer::Flexible) {
    const QString placements = andList(flexibleNames);
    const bool one = flexibleNames.size() == 1;
    // A rigid group joins (mitcad#4009) where the others move.
    QString why;
    if (joins) {
      why = one ? QCoreApplication::translate("JointHolder", "%1 is a linked design and changes only in its own "
                                                             "file. %2 made in %3 joins %4 only as a whole while it "
                                                             "is rigid.")
                : QCoreApplication::translate("JointHolder", "%1 is a linked design and changes only in its own "
                                                             "file. %2 made in %3 joins %4 only as a whole while "
                                                             "they are rigid.");
    } else {
      why = one ? QCoreApplication::translate("JointHolder", "%1 is a linked design and changes only in its own "
                                                             "file. %2 made in %3 moves %4 only as a whole while it "
                                                             "is rigid.")
                : QCoreApplication::translate("JointHolder", "%1 is a linked design and changes only in its own "
                                                             "file. %2 made in %3 moves %4 only as a whole while "
                                                             "they are rigid.");
    }
    why = why.arg(linkedName, made, active, placements);
    const QString offerText =
        one ? QCoreApplication::translate("JointHolder", "Make %1 Flexible, so that its parts move apart, for this "
                                                         "placement alone?")
                  .arg(placements)
            : QCoreApplication::translate("JointHolder", "Make %1 Flexible, so that their parts move apart, for "
                                                         "these placements alone?")
                  .arg(placements);
    return where + QLatin1Char(' ') + why + QLatin1Char(' ') + offerText;
  }
  if (offer == JointHolderOffer::EditInPlace) {
    QString why = joins ? QCoreApplication::translate("JointHolder", "%1 made in %2 can join only %2's own parts, "
                                                                     "and %3 is a linked design that changes only "
                                                                     "in its own file.")
                              .arg(made, active, linkedName)
                        : QCoreApplication::translate("JointHolder", "%1 made in %2 cannot move them, and %3 is a "
                                                                     "linked design that changes only in its own "
                                                                     "file.")
                              .arg(made, active, linkedName);
    if (!held.isEmpty()) {
      why += QLatin1Char(' ') +
             QCoreApplication::translate("JointHolder", "Flexible would not free them: %1.").arg(held);
    }
    const QString offerText =
        QCoreApplication::translate("JointHolder", "Edit %1 in place to join them there?").arg(linkedName);
    return where + QLatin1Char(' ') + why + QLatin1Char(' ') + offerText;
  }
  QString why;
  if (relation == QLatin1String("above")) {
    // The active component holds them, but only inside one of its
    // occurrences, which it moves as a whole.
    why = QCoreApplication::translate("JointHolder", "%1 made in %2 cannot join them: they lie inside %3, which it "
                                                     "moves only as a whole.")
              .arg(made, active, holder);
  } else if (joins) {
    why = QCoreApplication::translate("JointHolder", "%1 made in %2 can join only %2's own parts.").arg(made, active);
  } else {
    why = QCoreApplication::translate("JointHolder", "%1 made in %2 can move only %2's own parts.").arg(made, active);
  }
  QString holderOffer;
  if (relation == QLatin1String("inside") && !whole.isEmpty()) {
    holderOffer = two ? QCoreApplication::translate("JointHolder", "Make it in %1, which holds both, so that %2 moves "
                                                                   "as a whole?")
                            .arg(holder, whole)
                      : QCoreApplication::translate("JointHolder", "Make it in %1, which holds them all, so that %2 "
                                                                   "moves as a whole?")
                            .arg(holder, whole);
  } else {
    holderOffer = two ? QCoreApplication::translate("JointHolder", "Make it in %1, which holds both?").arg(holder)
                      : QCoreApplication::translate("JointHolder", "Make it in %1, which holds them all?").arg(holder);
  }
  return where + QLatin1Char(' ') + why + QLatin1Char(' ') + holderOffer;
}

QString JointHolderQuestion::makeButton() const {
  switch (offer) {
  case JointHolderOffer::Flexible:
    return QCoreApplication::translate("JointHolder", "&Make %1 Flexible").arg(literal(andList(flexibleNames)));
  case JointHolderOffer::EditInPlace:
    return QCoreApplication::translate("JointHolder", "&Edit in Place");
  case JointHolderOffer::Holder:
  case JointHolderOffer::Nothing:
    break;
  }
  return QCoreApplication::translate("JointHolder", "&Make it in %1").arg(literal(holder));
}

QString JointHolderQuestion::keepButton() const {
  if (offer == JointHolderOffer::Flexible) {
    return flexibleNames.size() == 1
               ? QCoreApplication::translate("JointHolder", "&Leave It Rigid")
               : QCoreApplication::translate("JointHolder", "&Leave Them Rigid");
  }
  return QCoreApplication::translate("JointHolder", "&Keep %1").arg(literal(active));
}

QString JointHolderQuestion::flexibleNotice(const QString& command) const {
  // A rigid group joins the parts (mitcad#4009).
  if (joins) {
    return flexibleNames.size() == 1
               ? QCoreApplication::translate("JointHolder", "%1 is Flexible now; %2 joins its parts in %3.")
                     .arg(andList(flexibleNames), command, active)
               : QCoreApplication::translate("JointHolder", "%1 are Flexible now; %2 joins their parts in %3.")
                     .arg(andList(flexibleNames), command, active);
  }
  return flexibleNames.size() == 1
             ? QCoreApplication::translate("JointHolder", "%1 is Flexible now; %2 moves its parts in %3.")
                   .arg(andList(flexibleNames), command, active)
             : QCoreApplication::translate("JointHolder", "%1 are Flexible now; %2 moves their parts in %3.")
                   .arg(andList(flexibleNames), command, active);
}

QString JointHolderQuestion::notice(const QString& command) const {
  return picks == 2 ? QCoreApplication::translate("JointHolder", "%1 goes into %2, which holds both picks; %3 stays "
                                                                 "active.")
                          .arg(command, holder, active)
                    : QCoreApplication::translate("JointHolder", "%1 goes into %2, which holds all the picks; %3 "
                                                                 "stays active.")
                          .arg(command, holder, active);
}

JointHolderAnswer askJointHolder(QWidget* parent, const JointHolderQuestion& question, const QString& command) {
  QMessageBox box(QMessageBox::Question, QCoreApplication::translate("JointHolder", "Component for the %1").arg(command),
                  question.text(), QMessageBox::NoButton, parent);
  box.setObjectName(QStringLiteral("jointComponentQuestion"));
  QPushButton* make = box.addButton(question.makeButton(), QMessageBox::AcceptRole);
  QPushButton* keep = box.addButton(question.keepButton(), QMessageBox::RejectRole);
  // The preference decides only where the feature goes among components
  // this design changes (mitcad#4005): Flexible and Edit in Place are
  // always asked.
  QCheckBox* again = nullptr;
  if (question.offer == JointHolderOffer::Holder) {
    again = new QCheckBox(QCoreApplication::translate("JointHolder", "&Don't ask again"), &box);
    again->setToolTip(
        QCoreApplication::translate("JointHolder", "The Assembly page of Tools › Preferences asks again"));
    box.setCheckBox(again);
  }
  box.setDefaultButton(make);
  box.setEscapeButton(keep);
  prepareModal(&box);
  execDialog(&box);
  JointHolderAnswer answer;
  answer.useHolder = box.clickedButton() == make;
  answer.dontAskAgain = again != nullptr && again->isChecked();
  return answer;
}

} // namespace mitcad
