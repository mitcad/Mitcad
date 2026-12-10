// SPDX-License-Identifier: MIT
// The holder question when the picks lie in a linked design (mitcad#4005,
// GitHub mitcad/Mitcad#1365): Root active and both picks in Switch:1, a
// rigid placement of the linked design Switch (Base and Cap in it). The
// question never offers Switch: it offers Switch:1 Flexible, which frees
// the parts, the feature staying in Root; where Flexible would not free
// them (the model's `flexible.held`) or does not apply, it
// says why and offers Edit in Place; with nothing to offer it asks
// nothing. The preference never decides these; an agent's request is not
// asked. With Switch:1 Flexible already and the picks free in it, nothing
// is asked. And the linked notice's added sentence (Pose Component on a
// part of a linked design points to Flexible).
#include "UnitTests.hpp"
#include "browser/JointHolderQuestion.hpp"
#include "files/LinkedFiles.hpp"

#include <cstdio>

#include <QApplication>
#include <QCheckBox>
#include <QJsonArray>
#include <QMessageBox>
#include <QPushButton>
#include <QTimer>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "joint_holder_linked_4005.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject pick(const QString& name, const QString& occurrence) {
  return {{QStringLiteral("name"), name}, {QStringLiteral("occurrence"), occurrence}};
}

// The model's answer for a Constraint from Base to Cap with Root active:
// Switch:1 (O1) rigid, Switch linked and not editable, Flexible frees them.
QJsonObject linkedRigid() {
  QJsonArray picks;
  picks.append(pick(QStringLiteral("Base"), QStringLiteral("Base:1")));
  picks.append(pick(QStringLiteral("Cap"), QStringLiteral("Cap:1")));
  QJsonObject flexible{{QStringLiteral("occurrences"), QJsonArray{QStringLiteral("O1")}},
                       {QStringLiteral("names"), QJsonArray{QStringLiteral("Switch:1")}},
                       {QStringLiteral("make"), QJsonArray{QStringLiteral("O1")}},
                       {QStringLiteral("make_names"), QJsonArray{QStringLiteral("Switch:1")}},
                       {QStringLiteral("free"), false}};
  return {{QStringLiteral("component"), QStringLiteral("C1")},
          {QStringLiteral("name"), QStringLiteral("Switch")},
          {QStringLiteral("path"), QStringLiteral("O1")},
          {QStringLiteral("active"), QStringLiteral("C0")},
          {QStringLiteral("active_name"), QStringLiteral("Root")},
          {QStringLiteral("relation"), QStringLiteral("above")},
          {QStringLiteral("picks"), picks},
          {QStringLiteral("editable"), false},
          {QStringLiteral("linked"), QStringLiteral("C1")},
          {QStringLiteral("linked_name"), QStringLiteral("Switch")},
          {QStringLiteral("flexible"), flexible}};
}

// The same with Switch:1 Flexible already: the picks are free parts.
QJsonObject linkedFlexible() {
  QJsonObject answer = linkedRigid();
  QJsonObject flexible = answer.value(QStringLiteral("flexible")).toObject();
  flexible.insert(QStringLiteral("make"), QJsonArray());
  flexible.insert(QStringLiteral("make_names"), QJsonArray());
  flexible.insert(QStringLiteral("free"), true);
  answer.insert(QStringLiteral("flexible"), flexible);
  return answer;
}

// The same, where Switch's own rigid group holds the two parts together.
QJsonObject linkedHeld() {
  QJsonObject answer = linkedRigid();
  QJsonObject flexible = answer.value(QStringLiteral("flexible")).toObject();
  flexible.insert(QStringLiteral("held"),
                  QStringLiteral("a rigid group or a rigid joint of Switch holds Base:1 and Cap:1 together"));
  answer.insert(QStringLiteral("flexible"), flexible);
  return answer;
}

bool noIds(const QString& text) {
  return !text.contains(QStringLiteral("C1")) && !text.contains(QStringLiteral("O1")) &&
         !text.contains(QStringLiteral(".mitcad"));
}

void offerTests() {
  // Linked, Flexible frees the picks: Flexible, for every command (a rigid
  // group too since mitcad#4009), whatever Edit in Place's availability.
  CHECK(jointHolderOffer(linkedRigid(), true) == JointHolderOffer::Flexible);
  CHECK(jointHolderOffer(linkedRigid(), false) == JointHolderOffer::Flexible);
  // Flexible would not free them: Edit in Place, or nothing.
  CHECK(jointHolderOffer(linkedHeld(), true) == JointHolderOffer::EditInPlace);
  CHECK(jointHolderOffer(linkedHeld(), false) == JointHolderOffer::Nothing);
  // The active component apart from a linked holder: no Flexible route.
  QJsonObject apart = linkedRigid();
  apart.insert(QStringLiteral("relation"), QStringLiteral("apart"));
  apart.remove(QStringLiteral("flexible"));
  CHECK(jointHolderOffer(apart, true) == JointHolderOffer::EditInPlace);
  // A holder this design changes, or an answer without the field: as
  // before (mitcad#1856).
  QJsonObject local = linkedRigid();
  local.insert(QStringLiteral("editable"), true);
  local.remove(QStringLiteral("linked"));
  CHECK(jointHolderOffer(local, true) == JointHolderOffer::Holder);
  QJsonObject older = linkedRigid();
  older.remove(QStringLiteral("editable"));
  CHECK(jointHolderOffer(older, true) == JointHolderOffer::Holder);
  // The assembly around a design edited in place: not editable, no linked
  // design, nothing to offer.
  QJsonObject around = linkedHeld();
  around.remove(QStringLiteral("linked"));
  CHECK(jointHolderOffer(around, true) == JointHolderOffer::Nothing);
}

void stepTests() {
  const QJsonObject rigid = linkedRigid();
  const JointHolderOffer flexible = JointHolderOffer::Flexible;
  // Never the preference: a person is asked, an agent's request is not.
  for (const JointHolderChoice choice : {JointHolderChoice::Ask, JointHolderChoice::Holder, JointHolderChoice::Active}) {
    CHECK(jointHolderStep(rigid, QString(), QString(), choice, false, flexible) == JointHolderStep::Ask);
    CHECK(jointHolderStep(rigid, QString(), QString(), choice, true, flexible) == JointHolderStep::None);
    CHECK(jointHolderStep(rigid, QString(), QString(), choice, false, JointHolderOffer::EditInPlace) ==
          JointHolderStep::Ask);
  }
  // Answered for it already while the panel is open.
  CHECK(jointHolderStep(rigid, QString(), QStringLiteral("C1"), JointHolderChoice::Ask, false, flexible) ==
        JointHolderStep::None);
  // Nothing to offer: no question; a holder chosen before goes.
  CHECK(jointHolderStep(rigid, QString(), QString(), JointHolderChoice::Holder, false, JointHolderOffer::Nothing) ==
        JointHolderStep::None);
  CHECK(jointHolderStep(rigid, QStringLiteral("C7"), QString(), JointHolderChoice::Holder, false,
                        JointHolderOffer::Nothing) == JointHolderStep::Clear);
  // Switch:1 Flexible already, the picks free in it: the active component
  // joins them, nothing asked, whatever the offer and the preference.
  const QJsonObject free = linkedFlexible();
  for (const JointHolderOffer offer : {JointHolderOffer::Holder, JointHolderOffer::EditInPlace,
                                       JointHolderOffer::Nothing}) {
    CHECK(jointHolderStep(free, QString(), QString(), JointHolderChoice::Ask, false, offer) == JointHolderStep::None);
    CHECK(jointHolderStep(free, QString(), QString(), JointHolderChoice::Holder, false, offer) ==
          JointHolderStep::None);
    CHECK(jointHolderStep(free, QStringLiteral("C1"), QString(), JointHolderChoice::Ask, false, offer) ==
          JointHolderStep::Clear);
  }
  // A local subassembly made Flexible, its picks free: the same.
  QJsonObject local = linkedFlexible();
  local.insert(QStringLiteral("editable"), true);
  local.remove(QStringLiteral("linked"));
  CHECK(jointHolderStep(local, QString(), QString(), JointHolderChoice::Ask, false,
                        jointHolderOffer(local, true)) == JointHolderStep::None);
  // A local rigid subassembly: Make it in … stays (mitcad#1856).
  QJsonObject localRigid = linkedRigid();
  localRigid.insert(QStringLiteral("editable"), true);
  localRigid.remove(QStringLiteral("linked"));
  CHECK(jointHolderStep(localRigid, QString(), QString(), JointHolderChoice::Ask, false,
                        jointHolderOffer(localRigid, true)) == JointHolderStep::Ask);
  CHECK(jointHolderStep(localRigid, QString(), QString(), JointHolderChoice::Holder, false,
                        jointHolderOffer(localRigid, true)) == JointHolderStep::UseHolder);
}

void textTests() {
  const JointHolderQuestion flexible =
      jointHolderQuestion(linkedRigid(), QStringLiteral("assemble.constraint"), JointHolderOffer::Flexible);
  CHECK(flexible.flexible == QStringList({QStringLiteral("O1")}));
  CHECK(flexible.flexibleNames == QStringList({QStringLiteral("Switch:1")}));
  CHECK(flexible.linked == QStringLiteral("C1"));
  CHECK(flexible.text() ==
        QStringLiteral("The two picks are in Base and in Cap. Switch is a linked design and changes only in its own "
                       "file. A constraint made in Root moves Switch:1 only as a whole while it is rigid. Make "
                       "Switch:1 Flexible, so that its parts move apart, for this placement alone?"));
  CHECK(flexible.makeButton() == QStringLiteral("&Make Switch:1 Flexible"));
  CHECK(flexible.keepButton() == QStringLiteral("&Leave It Rigid"));
  CHECK(flexible.flexibleNotice(QStringLiteral("Constraint")) ==
        QStringLiteral("Switch:1 is Flexible now; Constraint moves its parts in Root."));
  // Never the linked design as the place for the feature.
  CHECK(!flexible.text().contains(QStringLiteral("Make it in")));
  CHECK(!flexible.makeButton().contains(QStringLiteral("Make it in")));

  // Two placements to make Flexible (a rigid local subassembly around it).
  QJsonObject nested = linkedRigid();
  QJsonObject route = nested.value(QStringLiteral("flexible")).toObject();
  route.insert(QStringLiteral("make"), QJsonArray{QStringLiteral("O1"), QStringLiteral("O2")});
  route.insert(QStringLiteral("make_names"), QJsonArray{QStringLiteral("Panel:1"), QStringLiteral("Switch:1")});
  nested.insert(QStringLiteral("flexible"), route);
  const JointHolderQuestion two =
      jointHolderQuestion(nested, QStringLiteral("assemble.joint"), JointHolderOffer::Flexible);
  CHECK(two.text() ==
        QStringLiteral("The two picks are in Base and in Cap. Switch is a linked design and changes only in its own "
                       "file. A joint made in Root moves Panel:1 and Switch:1 only as a whole while they are rigid. "
                       "Make Panel:1 and Switch:1 Flexible, so that their parts move apart, for these placements "
                       "alone?"));
  CHECK(two.makeButton() == QStringLiteral("&Make Panel:1 and Switch:1 Flexible"));
  CHECK(two.keepButton() == QStringLiteral("&Leave Them Rigid"));
  CHECK(two.flexibleNotice(QStringLiteral("Joint")) ==
        QStringLiteral("Panel:1 and Switch:1 are Flexible now; Joint moves their parts in Root."));

  const JointHolderQuestion held =
      jointHolderQuestion(linkedHeld(), QStringLiteral("assemble.constraint"), JointHolderOffer::EditInPlace);
  CHECK(held.text() ==
        QStringLiteral("The two picks are in Base and in Cap. A constraint made in Root cannot move them, and Switch "
                       "is a linked design that changes only in its own file. Flexible would not free them: a rigid "
                       "group or a rigid joint of Switch holds Base:1 and Cap:1 together. Edit Switch in place to "
                       "join them there?"));
  CHECK(held.makeButton() == QStringLiteral("&Edit in Place"));
  CHECK(held.keepButton() == QStringLiteral("&Keep Root"));

  const JointHolderQuestion group =
      jointHolderQuestion(linkedRigid(), QStringLiteral("assemble.rigid_group"), JointHolderOffer::EditInPlace);
  CHECK(group.text() ==
        QStringLiteral("The two picks are in Base and in Cap. A rigid group made in Root can join only Root's own "
                       "parts, and Switch is a linked design that changes only in its own file. Edit Switch in place "
                       "to join them there?"));
  for (const QString& text : {flexible.text(), flexible.makeButton(), flexible.keepButton(), held.text(),
                              group.text(), flexible.flexibleNotice(QStringLiteral("Joint"))}) {
    CHECK(noIds(text));
  }
}

// The Flexible offer's box: no Don't ask again, Make … Flexible the default,
// Leave It Rigid on Escape.
void dialogTests() {
  const JointHolderQuestion question =
      jointHolderQuestion(linkedRigid(), QStringLiteral("assemble.constraint"), JointHolderOffer::Flexible);
  const auto answerWith = [&question](bool make) {
    bool seen = false;
    QTimer::singleShot(0, [&seen, make] {
      auto* box = qobject_cast<QMessageBox*>(QApplication::activeModalWidget());
      CHECK(box != nullptr);
      if (box == nullptr) {
        return;
      }
      seen = true;
      CHECK(box->objectName() == QStringLiteral("jointComponentQuestion"));
      CHECK(box->checkBox() == nullptr);
      QPushButton* makeButton = nullptr;
      QPushButton* keepButton = nullptr;
      for (QAbstractButton* button : box->buttons()) {
        if (button->text() == QStringLiteral("&Make Switch:1 Flexible")) {
          makeButton = qobject_cast<QPushButton*>(button);
        } else if (button->text() == QStringLiteral("&Leave It Rigid")) {
          keepButton = qobject_cast<QPushButton*>(button);
        }
      }
      CHECK(makeButton != nullptr && keepButton != nullptr);
      CHECK(box->defaultButton() == makeButton);
      CHECK(box->escapeButton() == keepButton);
      QPushButton* pressed = make ? makeButton : keepButton;
      if (pressed != nullptr) {
        pressed->click();
      } else {
        box->reject();
      }
    });
    const JointHolderAnswer answer = askJointHolder(nullptr, question, QStringLiteral("Constraint"));
    CHECK(seen);
    return answer;
  };
  const JointHolderAnswer made = answerWith(true);
  CHECK(made.useHolder && !made.dontAskAgain);
  const JointHolderAnswer left = answerWith(false);
  CHECK(!left.useHolder && !left.dontAskAgain);
}

// Pose Component's refusal on a part of a linked design: the model's
// sentence after it is kept for the notice; none without it.
void refusalTests() {
  const auto pointed = linkedRefusal(QStringLiteral(
      "Failed: Cap is part of Switch, which is linked from switch.mitcad; it changes only with that file. To move "
      "its parts in this design, select Flexible on Switch:1's row in the Browser and place them with joints and "
      "constraints"));
  CHECK(pointed.has_value());
  if (pointed) {
    CHECK(pointed->part == QStringLiteral("Cap"));
    CHECK(pointed->owner == QStringLiteral("Switch"));
    CHECK(pointed->path == QStringLiteral("switch.mitcad"));
    CHECK(pointed->more == QStringLiteral("To move its parts in this design, select Flexible on Switch:1's row in "
                                          "the Browser and place them with joints and constraints"));
  }
  const auto plain =
      linkedRefusal(QStringLiteral("Cap is part of Switch, which is linked from switch.mitcad; it changes only with "
                                   "that file"));
  CHECK(plain.has_value() && plain->more.isEmpty() && plain->path == QStringLiteral("switch.mitcad"));
}

} // namespace

int jointHolderLinked4005Tests() {
  failures = 0;
  offerTests();
  stepTests();
  textTests();
  dialogTests();
  refusalTests();
  return failures;
}
MITCAD_UNIT_TEST(jointHolderLinked4005Tests);
