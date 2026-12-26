// SPDX-License-Identifier: MIT
// The holder question for Rigid Group when the picks lie in a linked design
// (mitcad#4009, follow-up of mitcad#4005): Root active and both picks in
// Switch:1, a rigid placement of the linked design Switch. A rigid group's
// members reach the free parts of Flexible placements, so the question
// offers Switch:1 Flexible as it does for Joint, never Switch itself; its
// text says the group joins the parts. When it is asked does not depend on
// the command (joint_holder_linked_4005.cpp).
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
}

} // namespace

int jointHolderRigidGroup4009Tests() {
  failures = 0;
  textTests();
  return failures;
}
MITCAD_UNIT_TEST(jointHolderRigidGroup4009Tests);
