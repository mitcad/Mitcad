// SPDX-License-Identifier: MIT
// The holder question for Rigid Group when the picks lie in a linked design
// (mitcad#4009, follow-up of mitcad#4005): Root active and both picks in
// Switch:1, a rigid placement of the linked design Switch. A rigid group's
// members reach the free parts of Flexible placements, so the question
// offers Switch:1 Flexible as it does for Joint, never Switch itself; its
// text says the group joins the parts; with Switch:1 Flexible already and
// the picks free in it, nothing is asked and the group stays in Root.
#include "UnitTests.hpp"
#include "browser/JointHolderQuestion.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "joint_holder_rigid_group_4009.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QJsonObject pick(const QString& name, const QString& occurrence) {
  return {{QStringLiteral("name"), name}, {QStringLiteral("occurrence"), occurrence}};
}

// The model's answer for picks on Base and inside Cap with Root active:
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

void offerTests() {
  // The offer does not depend on the command: Rigid Group gets Flexible as
  // Joint does, whatever Edit in Place's availability.
  CHECK(jointHolderOffer(linkedRigid(), true) == JointHolderOffer::Flexible);
  CHECK(jointHolderOffer(linkedRigid(), false) == JointHolderOffer::Flexible);
  // A person is asked, whatever the preference; an agent's request is not.
  for (const JointHolderChoice choice : {JointHolderChoice::Ask, JointHolderChoice::Holder, JointHolderChoice::Active}) {
    CHECK(jointHolderStep(linkedRigid(), QString(), QString(), choice, false, JointHolderOffer::Flexible) ==
          JointHolderStep::Ask);
    CHECK(jointHolderStep(linkedRigid(), QString(), QString(), choice, true, JointHolderOffer::Flexible) ==
          JointHolderStep::None);
  }
  // Flexible already, the picks free: the group stays in Root, unasked.
  const QJsonObject free = linkedFlexible();
  CHECK(jointHolderStep(free, QString(), QString(), JointHolderChoice::Ask, false, jointHolderOffer(free, true)) ==
        JointHolderStep::None);
  CHECK(jointHolderStep(free, QString(), QString(), JointHolderChoice::Holder, false, jointHolderOffer(free, true)) ==
        JointHolderStep::None);
}

void textTests() {
  const JointHolderQuestion group =
      jointHolderQuestion(linkedRigid(), QStringLiteral("assemble.rigid_group"), JointHolderOffer::Flexible);
  CHECK(group.joins);
  CHECK(group.flexible == QStringList({QStringLiteral("O1")}));
  CHECK(group.text() ==
        QStringLiteral("The two picks are in Base and in Cap. Switch is a linked design and changes only in its own "
                       "file. A rigid group made in Root joins Switch:1 only as a whole while it is rigid. Make "
                       "Switch:1 Flexible, so that its parts move apart, for this placement alone?"));
  CHECK(group.makeButton() == QStringLiteral("&Make Switch:1 Flexible"));
  CHECK(group.keepButton() == QStringLiteral("&Leave It Rigid"));
  CHECK(group.flexibleNotice(QStringLiteral("Rigid Group")) ==
        QStringLiteral("Switch:1 is Flexible now; Rigid Group joins its parts in Root."));
  // Never the linked design as the place for the group.
  CHECK(!group.text().contains(QStringLiteral("Make it in")));
  CHECK(!group.text().contains(QStringLiteral("C1")) && !group.text().contains(QStringLiteral("O1")));

  // Two placements to make Flexible.
  QJsonObject nested = linkedRigid();
  QJsonObject route = nested.value(QStringLiteral("flexible")).toObject();
  route.insert(QStringLiteral("make"), QJsonArray{QStringLiteral("O1"), QStringLiteral("O2")});
  route.insert(QStringLiteral("make_names"), QJsonArray{QStringLiteral("Panel:1"), QStringLiteral("Switch:1")});
  nested.insert(QStringLiteral("flexible"), route);
  const JointHolderQuestion two =
      jointHolderQuestion(nested, QStringLiteral("assemble.rigid_group"), JointHolderOffer::Flexible);
  CHECK(two.text() ==
        QStringLiteral("The two picks are in Base and in Cap. Switch is a linked design and changes only in its own "
                       "file. A rigid group made in Root joins Panel:1 and Switch:1 only as a whole while they are "
                       "rigid. Make Panel:1 and Switch:1 Flexible, so that their parts move apart, for these "
                       "placements alone?"));
  CHECK(two.flexibleNotice(QStringLiteral("Rigid Group")) ==
        QStringLiteral("Panel:1 and Switch:1 are Flexible now; Rigid Group joins their parts in Root."));

  // A joint's words stay as they were (mitcad#4005).
  const JointHolderQuestion joint =
      jointHolderQuestion(linkedRigid(), QStringLiteral("assemble.joint"), JointHolderOffer::Flexible);
  CHECK(joint.text().contains(QStringLiteral("A joint made in Root moves Switch:1 only as a whole")));
  CHECK(joint.flexibleNotice(QStringLiteral("Joint")) ==
        QStringLiteral("Switch:1 is Flexible now; Joint moves its parts in Root."));
}

} // namespace

int jointHolderRigidGroup4009Tests() {
  failures = 0;
  offerTests();
  textTests();
  return failures;
}
MITCAD_UNIT_TEST(jointHolderRigidGroup4009Tests);
