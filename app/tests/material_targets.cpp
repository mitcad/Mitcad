// SPDX-License-Identifier: MIT
// Material on a component's bodies (mitcad#3365): the model's
// material_targets answer read; a pick asks first only for mixed materials
// or a binding; the question lists what the bodies are made of, each
// material once, and what the pick replaces, hidden bodies included; a
// linked design's bodies under the Assembly policy go to the source, with
// what it gives each once and the component edited there (mitcad#7209); the Material tool's material is kept once;
// several components' question and their bodies named (mitcad#4398).
#include "UnitTests.hpp"
#include "print/MaterialTargets.hpp"

#include <cstdio>

#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "material_targets.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject body(const char* uid, const char* material, const char* name, bool visible = true,
                 const char* expression = nullptr) {
  QJsonObject row{{QStringLiteral("uid"), QString::fromLatin1(uid)},
                  {QStringLiteral("name"), QString::fromLatin1(uid)},
                  {QStringLiteral("component"), QStringLiteral("C1")},
                  {QStringLiteral("visible"), visible},
                  {QStringLiteral("source"), material != nullptr ? QStringLiteral("body") : QStringLiteral("default")}};
  row.insert(QStringLiteral("material"),
             material != nullptr ? QJsonValue(QString::fromLatin1(material)) : QJsonValue());
  row.insert(QStringLiteral("material_name"), name != nullptr ? QJsonValue(QString::fromLatin1(name)) : QJsonValue());
  row.insert(QStringLiteral("expression"),
             expression != nullptr ? QJsonValue(QString::fromLatin1(expression)) : QJsonValue());
  return row;
}

QJsonObject answer(const QJsonArray& bodies, bool mixed, const char* shared, int bindings) {
  return {{QStringLiteral("component"), QStringLiteral("C1")},
          {QStringLiteral("default"), QJsonValue()},
          {QStringLiteral("source_edits"), false},
          {QStringLiteral("bodies"), bodies},
          {QStringLiteral("shared"), shared != nullptr ? QJsonValue(QString::fromLatin1(shared)) : QJsonValue()},
          {QStringLiteral("mixed"), mixed},
          {QStringLiteral("bindings"), bindings},
          {QStringLiteral("overrides"), 0},
          {QStringLiteral("source_link"), QJsonValue()}};
}

void readTests() {
  // Nothing read: no targets, no question, nothing sent to a source.
  const mitcad::MaterialTargets none = mitcad::readMaterialTargets(QJsonObject());
  CHECK(!none.valid);
  CHECK(!none.asksFirst());
  CHECK(!none.routesToSource());

  // Uniform: assigned at once.
  const mitcad::MaterialTargets uniform = mitcad::readMaterialTargets(
      answer({body("F2.b0", "nylon", "Nylon"), body("F3.b0", "nylon", "Nylon", false)}, false, "nylon", 0));
  CHECK(uniform.valid);
  CHECK(uniform.uids() == (QStringList{QStringLiteral("F2.b0"), QStringLiteral("F3.b0")}));
  CHECK(uniform.perBody() == (QStringList{QStringLiteral("nylon"), QStringLiteral("nylon")}));
  CHECK(uniform.shared == QStringLiteral("nylon"));
  CHECK(!uniform.bodies[1].visible);
  CHECK(!uniform.asksFirst());

  // Mixed, with a body of no material: asked first.
  const mitcad::MaterialTargets mixed = mitcad::readMaterialTargets(
      answer({body("F2.b0", "nylon", "Nylon"), body("F3.b0", "nylon", "Nylon"), body("F4.b0", "water", "Water"),
              body("F5.b0", nullptr, nullptr, false)},
             true, nullptr, 0));
  CHECK(mixed.asksFirst());
  CHECK(mixed.shared.isEmpty());
  const QStringList lines = mitcad::currentMaterialLines(mixed);
  CHECK(lines.size() == 3);
  CHECK(lines.value(0) == QStringLiteral("Nylon (2 bodies)"));
  CHECK(lines.value(1) == QStringLiteral("Water (1 body)"));
  CHECK(lines.value(2) == QStringLiteral("No material (1 body)"));
  // Water replaces three bodies' materials, the hidden one's too.
  const mitcad::MaterialReplacement water = mitcad::replacedBy(mixed, QStringLiteral("water"));
  CHECK(water.bodies == 3);
  CHECK(water.bindings == 0);
  CHECK(water.hidden == 1);
  const QString details = mitcad::askAssignDetails(mixed, QStringLiteral("water"), QStringLiteral("Water"));
  CHECK(details.contains(QStringLiteral("Now: Nylon (2 bodies), Water (1 body), No material (1 body).")));
  CHECK(details.contains(QStringLiteral("Assigning Water replaces the material of 3 of the 4 bodies.")));
  CHECK(details.contains(QStringLiteral("Hidden bodies are assigned too.")));
  CHECK(details.contains(QStringLiteral("Choose Bodies…")));
  // No ids in what a person reads.
  CHECK(!details.contains(QStringLiteral("F2.b0")));
  CHECK(mitcad::askAssignText(mixed).contains(QStringLiteral("different materials")));
  // A library material not in the design yet replaces every one.
  CHECK(mitcad::replacedBy(mixed, QString()).bodies == 3);

  // One material, one body bound to an expression: asked first, the
  // binding named as what goes.
  const mitcad::MaterialTargets bound = mitcad::readMaterialTargets(answer(
      {body("F2.b0", "pla", "PLA"), body("F3.b0", "pla", "PLA", true, "if(Size == 'L', 'pla', 'abs')")}, false,
      "pla", 1));
  CHECK(bound.asksFirst());
  CHECK(bound.bodies[1].expression.startsWith(QStringLiteral("if(")));
  const mitcad::MaterialReplacement pla = mitcad::replacedBy(bound, QStringLiteral("pla"));
  CHECK(pla.bodies == 0);
  CHECK(pla.bindings == 1);
  const QString boundDetails = mitcad::askAssignDetails(bound, QStringLiteral("pla"), QStringLiteral("PLA"));
  CHECK(boundDetails.contains(QStringLiteral("It removes 1 material binding.")));
  CHECK(!boundDetails.contains(QStringLiteral("replaces the material")));
  CHECK(mitcad::askAssignText(bound).contains(QStringLiteral("binding")));
}

void linkedTests() {
  QJsonObject first = body("F7.b0", "test_aluminum", "Aluminum");
  first.insert(QStringLiteral("linked"), QStringLiteral("C2"));
  first.insert(QStringLiteral("given"), QStringLiteral("nylon"));
  first.insert(QStringLiteral("given_name"), QStringLiteral("Nylon"));
  first.insert(QStringLiteral("override"), true);
  QJsonObject second = body("F7.b1", "nylon", "Nylon");
  second.insert(QStringLiteral("linked"), QStringLiteral("C2"));
  second.insert(QStringLiteral("given"), QStringLiteral("nylon"));
  second.insert(QStringLiteral("given_name"), QStringLiteral("Nylon"));
  second.insert(QStringLiteral("override"), false);
  QJsonObject value = answer({first, second}, true, nullptr, 0);
  value.insert(QStringLiteral("source_link"), QStringLiteral("C2"));
  value.insert(QStringLiteral("overrides"), 1);
  // Hybrid: the overrides are edited here as before.
  mitcad::MaterialTargets hybrid = mitcad::readMaterialTargets(value);
  CHECK(!hybrid.routesToSource());
  CHECK(hybrid.overrides == 1);
  CHECK(hybrid.bodies[0].overridden);
  CHECK(!hybrid.bodies[1].overridden);
  // Assembly: sent to the source; what it gives, each once.
  value.insert(QStringLiteral("source_edits"), true);
  const mitcad::MaterialTargets assembly = mitcad::readMaterialTargets(value);
  CHECK(assembly.routesToSource());
  CHECK(assembly.sourceLink == QStringLiteral("C2"));
  CHECK(mitcad::sourceMaterialNames(assembly) == QStringList{QStringLiteral("Nylon")});
  // Edit in Place and Open Linked Design take the bodies' component
  // (mitcad#7209): here one inside the linked design C2.
  CHECK(assembly.sourceComponent() == QStringLiteral("C1"));
  // Bodies of several components, in either order: the linked design.
  second.insert(QStringLiteral("component"), QStringLiteral("C3"));
  value.insert(QStringLiteral("bodies"), QJsonArray{first, second});
  CHECK(mitcad::readMaterialTargets(value).sourceComponent() == QStringLiteral("C2"));
  value.insert(QStringLiteral("bodies"), QJsonArray{second, first});
  CHECK(mitcad::readMaterialTargets(value).sourceComponent() == QStringLiteral("C2"));
  // The bodies of a plain linked design: that component.
  first.insert(QStringLiteral("component"), QStringLiteral("C2"));
  value.insert(QStringLiteral("bodies"), QJsonArray{first});
  CHECK(mitcad::readMaterialTargets(value).sourceComponent() == QStringLiteral("C2"));
  // A body whose component is not known: the linked design.
  first.insert(QStringLiteral("component"), QJsonValue());
  value.insert(QStringLiteral("bodies"), QJsonArray{first});
  CHECK(mitcad::readMaterialTargets(value).sourceComponent() == QStringLiteral("C2"));
  // A local component under the Assembly policy: edited here.
  QJsonObject local = answer({body("F2.b0", "pla", "PLA")}, false, "pla", 0);
  local.insert(QStringLiteral("source_edits"), true);
  CHECK(!mitcad::readMaterialTargets(local).routesToSource());
}

// Several components chosen together (mitcad#4398): the question names
// the selected components, and the bodies it changes are named with their
// components, the first ones and then how many more.
void severalTests() {
  QJsonObject lid = body("F4.b0", "water", "Water");
  lid.insert(QStringLiteral("name"), QStringLiteral("Body1"));
  lid.insert(QStringLiteral("component"), QStringLiteral("C2"));
  QJsonObject base = body("F2.b0", "nylon", "Nylon");
  base.insert(QStringLiteral("name"), QStringLiteral("Body1"));
  QJsonObject value = answer({base, lid}, true, nullptr, 0);
  value.insert(QStringLiteral("component"), QJsonValue());
  const mitcad::MaterialTargets mixed = mitcad::readMaterialTargets(value);
  CHECK(mixed.asksFirst());
  CHECK(mitcad::askAssignTextForComponents(mixed) ==
        QStringLiteral("The bodies of the selected components are made of different materials."));
  const QHash<QString, QString> names{{QStringLiteral("C1"), QStringLiteral("Base")},
                                      {QStringLiteral("C2"), QStringLiteral("Lid")}};
  CHECK(mitcad::targetBodiesLine(mixed, names) == QStringLiteral("Bodies: Body1 in Base, Body1 in Lid."));
  CHECK(mitcad::targetBodiesLine(mixed, names, 1) == QStringLiteral("Bodies: Body1 in Base, 1 more."));
  // A component not named: its uid stands in.
  CHECK(mitcad::targetBodiesLine(mixed, {}) == QStringLiteral("Bodies: Body1 in C1, Body1 in C2."));
  const mitcad::MaterialTargets bound = mitcad::readMaterialTargets(
      answer({body("F2.b0", "pla", "PLA"), body("F3.b0", "pla", "PLA", true, "'pla'")}, false, "pla", 1));
  CHECK(mitcad::askAssignTextForComponents(bound) ==
        QStringLiteral("A material binding drives bodies of the selected components."));
  const QStringList several{QStringLiteral("F2.b0"), QStringLiteral("F3.b0"), QStringLiteral("F4.b0")};
  QJsonArray rows;
  for (const QString& uid : several) {
    rows.append(body(uid.toLatin1().constData(), "pla", "PLA"));
  }
  const mitcad::MaterialTargets three = mitcad::readMaterialTargets(answer(rows, false, "pla", 0));
  CHECK(mitcad::targetBodiesLine(three, names, 1) == QStringLiteral("Bodies: F2.b0 in Base, 2 more."));
}

void presetTests() {
  CHECK(mitcad::takeMaterialToolPreset().isEmpty());
  mitcad::presetMaterialToolChoice(QStringLiteral("base/pla"));
  CHECK(mitcad::takeMaterialToolPreset() == QStringLiteral("base/pla"));
  // Taken once.
  CHECK(mitcad::takeMaterialToolPreset().isEmpty());
}

} // namespace

int materialTargetsTests() {
  readTests();
  linkedTests();
  severalTests();
  presetTests();
  return failures;
}
MITCAD_UNIT_TEST(materialTargetsTests);
