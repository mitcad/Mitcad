// SPDX-License-Identifier: MIT
// Save As Mesh (mitcad#734): which bodies the items of a context menu stand
// for, the occurrence they are written by, why the entry or the print bed
// choice is disabled, the file names proposed (owner 26.10.2026: a body's,
// a component's, the design's; a file per body named by each body, unique)
// and the model's `export` command.
#include "UnitTests.hpp"
#include "files/LeftOutWings.hpp"
#include "files/SaveAsMesh.hpp"

#include <cmath>
#include <cstdio>
#include <initializer_list>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "save_as_mesh.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject instance(const char* body, const QStringList& path) {
  return {{QStringLiteral("body"), QString::fromLatin1(body)}, {QStringLiteral("path"), QJsonArray::fromStringList(path)}};
}

} // namespace

int saveAsMeshTests() {
  using namespace mitcad;
  using Kind = MeshItem::Kind;
  // Plate (F1.b0) in the root; Arm (C1) placed as O1 and O2, with Pin
  // (F2.b0) and a surface body (F2.b1); Bolt (C2, F3.b0) in Arm:1 (O1/O3).
  // Pin has a print bed face; Plate's is gone.
  QHash<QString, MeshBody> bodies;
  bodies.insert(QStringLiteral("F1.b0"), {QStringLiteral("Plate"), true, false, QStringLiteral("the print bed face is gone")});
  bodies.insert(QStringLiteral("F2.b0"), {QStringLiteral("Pin"), true, true, QString()});
  bodies.insert(QStringLiteral("F2.b1"), {QStringLiteral("Skin"), false, false, QString()});
  bodies.insert(QStringLiteral("F3.b0"), {QStringLiteral("Pin"), true, false, QString()});
  const QHash<QString, QString> components{{QStringLiteral("C0"), QStringLiteral("Root")},
                                           {QStringLiteral("C1"), QStringLiteral("Arm")},
                                           {QStringLiteral("C2"), QStringLiteral("Bolt")}};
  const QJsonArray instances{instance("F1.b0", {}),
                             instance("F2.b0", {QStringLiteral("O1")}),
                             instance("F2.b1", {QStringLiteral("O1")}),
                             instance("F3.b0", {QStringLiteral("O1"), QStringLiteral("O3")}),
                             instance("F2.b0", {QStringLiteral("O2")}),
                             instance("F2.b1", {QStringLiteral("O2")})};
  const QString design = QStringLiteral("Bench/vise");

  // One body: its name, the root's body placed once.
  const MeshPlan plate = planSaveAsMesh({{Kind::Body, QStringLiteral("F1.b0"), QString()}}, instances, bodies, components, design);
  CHECK(plate.bodies == QStringList{QStringLiteral("F1.b0")});
  CHECK(plate.name == QStringLiteral("Plate"));
  CHECK(plate.occurrence.isEmpty());
  CHECK(plate.blocked.isEmpty());
  CHECK(meshFileNames(plate, false, QStringLiteral("3mf")) == QStringList{QStringLiteral("Plate.3mf")});
  // Its print bed face is gone: the choice says why.
  CHECK(plate.bedBlocked == QStringLiteral("Plate: the print bed face is gone"));

  // Two faces of one body picked in Arm:1: the body once, by that occurrence.
  const MeshPlan pin = planSaveAsMesh({{Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")},
                                       {Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")}},
                                      instances, bodies, components, design);
  CHECK(pin.bodies == QStringList{QStringLiteral("F2.b0")});
  CHECK(pin.name == QStringLiteral("Pin"));
  CHECK(pin.occurrence == QStringLiteral("O1"));
  CHECK(pin.bedBlocked.isEmpty());

  // An occurrence: the component's name, its solid bodies and those of the
  // occurrences in it, the surface body left out.
  const MeshPlan arm =
      planSaveAsMesh({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O1")}}, instances, bodies, components, design);
  CHECK(arm.bodies == (QStringList{QStringLiteral("F2.b0"), QStringLiteral("F3.b0")}));
  CHECK(arm.skipped == QStringList{QStringLiteral("Skin")});
  CHECK(arm.name == QStringLiteral("Arm"));
  CHECK(arm.occurrence == QStringLiteral("O1"));
  CHECK(arm.occurrences == (QStringList{QStringLiteral("O1"), QStringLiteral("O1")}));
  CHECK(meshFileNames(arm, false, QStringLiteral("stl")) == QStringList{QStringLiteral("Arm.stl")});
  // A file per body: each named by its body, two Pins made unique.
  CHECK(meshFileNames(arm, true, QStringLiteral("stl")) ==
        (QStringList{QStringLiteral("Pin.stl"), QStringLiteral("Pin_2.stl")}));

  // The root component: every body, the design's name with what a file
  // name cannot hold replaced.
  const MeshPlan all =
      planSaveAsMesh({{Kind::Component, QStringLiteral("C0"), QString()}}, instances, bodies, components, design);
  CHECK(all.bodies == (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F2.b0"), QStringLiteral("F3.b0")}));
  CHECK(all.occurrence.isEmpty());
  CHECK(meshFileNames(all, false, QStringLiteral("obj")) == QStringList{QStringLiteral("Bench_vise.obj")});

  // Several items in one file: the design's name; items of different
  // occurrences write the bodies where the design shows them, each body
  // by its own occurrence in a file of its own.
  const MeshPlan several = planSaveAsMesh({{Kind::Body, QStringLiteral("F1.b0"), QString()},
                                           {Kind::Component, QStringLiteral("C2"), QStringLiteral("O1/O3")}},
                                          instances, bodies, components, design);
  CHECK(several.bodies == (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F3.b0")}));
  CHECK(several.name == design);
  CHECK(several.occurrence.isEmpty());
  CHECK(several.occurrences == (QStringList{QString(), QStringLiteral("O1/O3")}));
  CHECK(meshFileNames(several, true, QStringLiteral("3mf")) ==
        (QStringList{QStringLiteral("Plate.3mf"), QStringLiteral("Pin.3mf")}));

  // Only a surface body: disabled with the reason; nothing at all too.
  const MeshPlan skin =
      planSaveAsMesh({{Kind::Body, QStringLiteral("F2.b1"), QStringLiteral("O1")}}, instances, bodies, components, design);
  CHECK(skin.bodies.isEmpty());
  CHECK(skin.blocked == QStringLiteral("Surface and empty bodies are not saved as meshes"));
  const MeshPlan empty =
      planSaveAsMesh({{Kind::Component, QStringLiteral("C9"), QStringLiteral("O9")}}, instances, bodies, components, design);
  CHECK(empty.blocked == QStringLiteral("There are no bodies to save"));
  // No print bed face among the bodies.
  const MeshPlan bolt =
      planSaveAsMesh({{Kind::Component, QStringLiteral("C2"), QStringLiteral("O1/O3")}}, instances, bodies, components, design);
  CHECK(bolt.bedBlocked == QStringLiteral("No body has a print bed face"));

  // The export command: a preset, text STL, an occurrence, the bed.
  SaveMeshOptions options;
  options.format = QStringLiteral("stl");
  options.ascii = true;
  options.unit = QStringLiteral("in");
  options.refinement = QStringLiteral("high");
  options.onBed = true;
  QJsonObject command = meshExportCommand(QStringLiteral("Arm.stl"), arm.bodies, arm.occurrence, options,
                                          QJsonObject{{QStringLiteral("F2.b0"), QJsonArray{1, 0, 0}}});
  CHECK(command.value(QStringLiteral("cmd")).toString() == QStringLiteral("export"));
  CHECK(command.value(QStringLiteral("format")).toString() == QStringLiteral("stl"));
  CHECK(command.value(QStringLiteral("unit")).toString() == QStringLiteral("in"));
  CHECK(command.value(QStringLiteral("refinement")).toString() == QStringLiteral("high"));
  CHECK(command.value(QStringLiteral("ascii")).toBool());
  CHECK(!command.contains(QStringLiteral("colors"))); // STL has none
  CHECK(command.value(QStringLiteral("occurrence")).toString() == QStringLiteral("O1"));
  CHECK(command.value(QStringLiteral("on_bed")).toBool());
  CHECK(command.value(QStringLiteral("bodies")).toArray().size() == 2);
  CHECK(options.describe() == QStringLiteral("stl ascii, in, one file, high, on bed"));
  // Custom: the angle in radians, the longest edge when given.
  options.format = QStringLiteral("3mf");
  options.refinement = QStringLiteral("custom");
  options.deviation = 0.05;
  options.angle = 90.0;
  options.maxEdge = 2.0;
  options.onBed = false;
  options.perBody = true;
  command = meshExportCommand(QStringLiteral("Pin.3mf"), {QStringLiteral("F2.b0")}, QString(), options,
                              QJsonObject{{QStringLiteral("F2.b0"), QJsonArray{1, 0, 0}}});
  const QJsonObject refinement = command.value(QStringLiteral("refinement")).toObject();
  CHECK(refinement.value(QStringLiteral("deviation")).toDouble() == 0.05);
  CHECK(std::abs(refinement.value(QStringLiteral("angle")).toDouble() - 1.5707963267948966) < 1e-12);
  CHECK(refinement.value(QStringLiteral("max_edge")).toDouble() == 2.0);
  CHECK(command.contains(QStringLiteral("colors")));
  CHECK(!command.contains(QStringLiteral("occurrence")));
  CHECK(!command.contains(QStringLiteral("on_bed")));
  CHECK(!command.contains(QStringLiteral("ascii")));
  CHECK(options.describe() == QStringLiteral("3mf, in, a file per body, custom 0.05 mm 90 deg 2 mm"));
  options.maxEdge = 0.0;
  command = meshExportCommand(QStringLiteral("Pin.obj"), {QStringLiteral("F2.b0")}, QString(), options, {});
  CHECK(!command.value(QStringLiteral("refinement")).toObject().contains(QStringLiteral("max_edge")));

  // File › Export's name (mitcad#1164), by the same rule: one body (two
  // faces of it are one), one component where an occurrence places it,
  // else the design; nothing selected, the root or a body without a name:
  // the design.
  const QHash<QString, QString> names{{QStringLiteral("F1.b0"), QStringLiteral("Plate")},
                                      {QStringLiteral("F2.b0"), QStringLiteral("Pin")},
                                      {QStringLiteral("F4.b0"), QStringLiteral(" ")}};
  CHECK(meshItemsName({{Kind::Body, QStringLiteral("F1.b0"), QString()}}, names, components, design) ==
        QStringLiteral("Plate"));
  CHECK(meshItemsName({{Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")},
                       {Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")}},
                      names, components, design) == QStringLiteral("Pin"));
  CHECK(meshItemsName({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O1")}}, names, components, design) ==
        QStringLiteral("Arm"));
  CHECK(meshItemsName({{Kind::Body, QStringLiteral("F1.b0"), QString()},
                       {Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")}},
                      names, components, design) == design);
  CHECK(meshItemsName({}, names, components, design) == design);
  CHECK(meshItemsName({{Kind::Component, QStringLiteral("C0"), QString()}}, names, components, design) == design);
  CHECK(meshItemsName({{Kind::Body, QStringLiteral("F4.b0"), QString()}}, names, components, design) == design);

  // Export…'s and File › Export's selected bodies (mitcad#2298): every body
  // the items stand for, surface bodies too, each once in the items' order;
  // a component's where its occurrence places them, the root's every body.
  CHECK(meshItemsBodies({{Kind::Body, QStringLiteral("F2.b1"), QStringLiteral("O1")}}, instances) ==
        QStringList{QStringLiteral("F2.b1")});
  CHECK(meshItemsBodies({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O1")}}, instances) ==
        (QStringList{QStringLiteral("F2.b0"), QStringLiteral("F2.b1"), QStringLiteral("F3.b0")}));
  CHECK(meshItemsBodies({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O2")}}, instances) ==
        (QStringList{QStringLiteral("F2.b0"), QStringLiteral("F2.b1")}));
  CHECK(meshItemsBodies({{Kind::Body, QStringLiteral("F1.b0"), QString()},
                         {Kind::Component, QStringLiteral("C2"), QStringLiteral("O1/O3")},
                         {Kind::Body, QStringLiteral("F1.b0"), QString()}},
                        instances) == (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F3.b0")}));
  CHECK(meshItemsBodies({{Kind::Component, QStringLiteral("C0"), QString()}}, instances) ==
        (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F2.b0"), QStringLiteral("F2.b1"),
                     QStringLiteral("F3.b0")}));
  CHECK(meshItemsBodies({}, instances).isEmpty());
  CHECK(meshItemsBodies({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O9")}}, instances).isEmpty());

  // Only the occurrences picked (mitcad#4107): a body picked in Arm:1 at
  // that placement alone, not at Arm:2's too; Arm:1 its bodies there and
  // in Bolt:1 in it; a body picked in both occurrences at both.
  const auto paths = [](std::initializer_list<const char*> list) {
    QJsonArray out;
    for (const char* path : list) {
      out.append(QString::fromLatin1(path));
    }
    return out;
  };
  CHECK(meshItemsOccurrences({{Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")}}, instances) ==
        (QJsonObject{{QStringLiteral("F2.b0"), paths({"O1"})}}));
  CHECK(meshItemsOccurrences({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O1")}}, instances) ==
        (QJsonObject{{QStringLiteral("F2.b0"), paths({"O1"})},
                     {QStringLiteral("F2.b1"), paths({"O1"})},
                     {QStringLiteral("F3.b0"), paths({"O1/O3"})}}));
  CHECK(meshItemsOccurrences({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O2")}}, instances) ==
        (QJsonObject{{QStringLiteral("F2.b0"), paths({"O2"})}, {QStringLiteral("F2.b1"), paths({"O2"})}}));
  CHECK(meshItemsOccurrences({{Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")},
                              {Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O2")}},
                             instances) == (QJsonObject{{QStringLiteral("F2.b0"), paths({"O1", "O2"})}}));
  // Items of several occurrences: each body at its own picks.
  CHECK(meshItemsOccurrences({{Kind::Body, QStringLiteral("F2.b1"), QStringLiteral("O2")},
                              {Kind::Component, QStringLiteral("C2"), QStringLiteral("O1/O3")}},
                             instances) ==
        (QJsonObject{{QStringLiteral("F2.b1"), paths({"O2"})}, {QStringLiteral("F3.b0"), paths({"O1/O3"})}}));
  // A body of the root, and the root component: as the design shows them.
  CHECK(meshItemsOccurrences({{Kind::Body, QStringLiteral("F1.b0"), QString()},
                              {Kind::Component, QStringLiteral("C2"), QStringLiteral("O1/O3")}},
                             instances) == (QJsonObject{{QStringLiteral("F3.b0"), paths({"O1/O3"})}}));
  CHECK(meshItemsOccurrences({{Kind::Component, QStringLiteral("C0"), QString()}}, instances).isEmpty());
  CHECK(meshItemsOccurrences({{Kind::Body, QStringLiteral("F2.b0"), QString()},
                              {Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")}},
                             instances)
            .isEmpty());
  CHECK(meshItemsOccurrences({}, instances).isEmpty());
  // In a component picked, the shown placements; all of them when none is.
  QJsonObject hidden = instance("F3.b0", {QStringLiteral("O1"), QStringLiteral("O3")});
  hidden.insert(QStringLiteral("visible"), false);
  QJsonObject shown = instance("F3.b0", {QStringLiteral("O1"), QStringLiteral("O4")});
  shown.insert(QStringLiteral("visible"), true);
  CHECK(meshItemsOccurrences({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O1")}}, QJsonArray{hidden, shown}) ==
        (QJsonObject{{QStringLiteral("F3.b0"), paths({"O1/O4"})}}));
  CHECK(meshItemsOccurrences({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O1")}}, QJsonArray{hidden}) ==
        (QJsonObject{{QStringLiteral("F3.b0"), paths({"O1/O3"})}}));

  // A wing that is only its structure's reference (mitcad#7196) is written
  // when it is picked itself, and with its component only where that has no
  // other body.
  {
    QJsonObject wing = instance("F1.b0", {QStringLiteral("O1")});
    wing.insert(QStringLiteral("reference"), true);
    const QJsonArray structured{wing, instance("F2.b0", {QStringLiteral("O1")})};
    const MeshItem component{Kind::Component, QStringLiteral("C1"), QStringLiteral("O1")};
    CHECK(meshItemsBodies({component}, structured) == QStringList{QStringLiteral("F2.b0")});
    CHECK(meshItemsBodies({component}, QJsonArray{wing}) == QStringList{QStringLiteral("F1.b0")});
    CHECK(meshItemsBodies({{Kind::Body, QStringLiteral("F1.b0"), QStringLiteral("O1")}}, structured) ==
          QStringList{QStringLiteral("F1.b0")});

    // What every file written without it says, with the structure when that
    // is in the design; nothing where the wing is written or hidden.
    wing.insert(QStringLiteral("name"), QStringLiteral("Wing1"));
    const QString linked = QStringLiteral("Left out: \"Wing1\", the reference of its wing structure.");
    CHECK(leftOutWings({wing, structured.at(1)}) == QStringList{linked});
    wing.insert(QStringLiteral("reference_of"), QStringLiteral("Wing Structure1"));
    const QStringList told{QStringLiteral("Left out: \"Wing1\", the reference of \"Wing Structure1\".")};
    CHECK(leftOutWings({wing, wing}) == told);
    CHECK(leftOutWings({wing}, {QStringLiteral("F1.b0")}).isEmpty());
    const QJsonArray placed{wing, structured.at(1)};
    const MeshItem picked{Kind::Body, QStringLiteral("F1.b0"), QStringLiteral("O1")};
    CHECK(meshItemsReferences({component}, placed) == told);
    CHECK(planSaveAsMesh({component}, placed, bodies, components, design).references == told);
    CHECK(meshItemsReferences({component, picked}, placed).isEmpty());
    CHECK(meshItemsReferences({picked}, placed).isEmpty());
    CHECK(meshItemsReferences({component}, QJsonArray{wing}).isEmpty());
    wing.insert(QStringLiteral("visible"), false);
    CHECK(meshItemsReferences({component}, QJsonArray{wing, structured.at(1)}).isEmpty());
  }

  // A component picked stands for what is shown in it (mitcad#5366): Plate
  // (F4.b0) in the root; Bracket (C1) placed as O1 with Base (F1.b0) and
  // Lamp (F5.b0, its light bulb off); Mount (C2, F2.b0) placed in it as
  // O1/O2 and O1/O3, both hidden.
  {
    QHash<QString, MeshBody> held;
    held.insert(QStringLiteral("F1.b0"), {QStringLiteral("Base"), true, false, QString()});
    held.insert(QStringLiteral("F2.b0"), {QStringLiteral("Mount"), true, false, QString()});
    held.insert(QStringLiteral("F4.b0"), {QStringLiteral("Plate"), true, false, QString()});
    held.insert(QStringLiteral("F5.b0"), {QStringLiteral("Lamp"), true, false, QString()});
    const QHash<QString, QString> heldComponents{{QStringLiteral("C0"), QStringLiteral("Root")},
                                                 {QStringLiteral("C1"), QStringLiteral("Bracket")},
                                                 {QStringLiteral("C2"), QStringLiteral("Mount")}};
    const auto placedAt = [](const char* body, const QStringList& path, bool visible) {
      QJsonObject out = instance(body, path);
      out.insert(QStringLiteral("visible"), visible);
      return out;
    };
    // mount1, mount2: Mount:1 (O1/O2) and Mount:2 (O1/O3) shown or not;
    // bracketShown false: Bracket:1 itself hidden, every placement in it.
    const auto design5366 = [&placedAt](bool mount1, bool mount2, bool bracketShown) {
      return QJsonArray{placedAt("F4.b0", {}, true),
                        placedAt("F1.b0", {QStringLiteral("O1")}, bracketShown),
                        placedAt("F5.b0", {QStringLiteral("O1")}, false),
                        placedAt("F2.b0", {QStringLiteral("O1"), QStringLiteral("O2")}, bracketShown && mount1),
                        placedAt("F2.b0", {QStringLiteral("O1"), QStringLiteral("O3")}, bracketShown && mount2)};
    };
    const QJsonArray mountsHidden = design5366(false, false, true);
    const MeshItem bracket{Kind::Component, QStringLiteral("C1"), QStringLiteral("O1")};

    // Save as Mesh on Bracket:1: Base alone, Mount and Lamp left out as
    // hidden; Selected bodies counts and writes Base alone.
    const MeshPlan shownOnly = planSaveAsMesh({bracket}, mountsHidden, held, heldComponents, design);
    CHECK(shownOnly.bodies == QStringList{QStringLiteral("F1.b0")});
    CHECK(shownOnly.hidden == (QStringList{QStringLiteral("Lamp"), QStringLiteral("Mount")}));
    CHECK(shownOnly.skipped.isEmpty());
    CHECK(shownOnly.occurrence == QStringLiteral("O1"));
    CHECK(shownOnly.name == QStringLiteral("Bracket"));
    CHECK(meshItemsBodies({bracket}, mountsHidden) == QStringList{QStringLiteral("F1.b0")});
    CHECK(meshItemsOccurrences({bracket}, mountsHidden) == (QJsonObject{{QStringLiteral("F1.b0"), paths({"O1"})}}));
    // The root picked: the same rule.
    const MeshItem root{Kind::Component, QStringLiteral("C0"), QString()};
    const MeshPlan wholeDesign = planSaveAsMesh({root}, mountsHidden, held, heldComponents, design);
    CHECK(wholeDesign.bodies == (QStringList{QStringLiteral("F4.b0"), QStringLiteral("F1.b0")}));
    CHECK(wholeDesign.hidden == (QStringList{QStringLiteral("Lamp"), QStringLiteral("Mount")}));
    CHECK(meshItemsBodies({root}, mountsHidden) == (QStringList{QStringLiteral("F4.b0"), QStringLiteral("F1.b0")}));
    CHECK(meshItemsOccurrences({root}, mountsHidden).isEmpty());

    // Mount:2 shown again: Mount at that placement alone.
    const QJsonArray oneShown = design5366(false, true, true);
    const MeshPlan oneMount = planSaveAsMesh({bracket}, oneShown, held, heldComponents, design);
    CHECK(oneMount.bodies == (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F2.b0")}));
    CHECK(oneMount.hidden == QStringList{QStringLiteral("Lamp")});
    CHECK(meshItemsBodies({bracket}, oneShown) == (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F2.b0")}));
    CHECK(meshItemsOccurrences({bracket}, oneShown) ==
          (QJsonObject{{QStringLiteral("F1.b0"), paths({"O1"})}, {QStringLiteral("F2.b0"), paths({"O1/O3"})}}));
    // Both shown again: both placements written.
    const QJsonArray bothShown = design5366(true, true, true);
    CHECK(planSaveAsMesh({bracket}, bothShown, held, heldComponents, design).bodies ==
          (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F2.b0")}));
    CHECK(meshItemsOccurrences({bracket}, bothShown) ==
          (QJsonObject{{QStringLiteral("F1.b0"), paths({"O1"})}, {QStringLiteral("F2.b0"), paths({"O1/O2", "O1/O3"})}}));

    // A hidden body picked is written, also beside the component it is
    // hidden in; so is a hidden component picked (nothing shown in it).
    const MeshItem mountBody{Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1/O2")};
    const MeshPlan pickedBody = planSaveAsMesh({mountBody}, mountsHidden, held, heldComponents, design);
    CHECK(pickedBody.bodies == QStringList{QStringLiteral("F2.b0")});
    CHECK(pickedBody.hidden.isEmpty());
    CHECK(meshItemsOccurrences({mountBody}, mountsHidden) == (QJsonObject{{QStringLiteral("F2.b0"), paths({"O1/O2"})}}));
    const MeshPlan withBracket = planSaveAsMesh({mountBody, bracket}, mountsHidden, held, heldComponents, design);
    CHECK(withBracket.bodies == (QStringList{QStringLiteral("F2.b0"), QStringLiteral("F1.b0")}));
    CHECK(withBracket.hidden == QStringList{QStringLiteral("Lamp")});
    CHECK(meshItemsBodies({mountBody, bracket}, mountsHidden) ==
          (QStringList{QStringLiteral("F2.b0"), QStringLiteral("F1.b0")}));
    CHECK(meshItemsOccurrences({mountBody, bracket}, mountsHidden) ==
          (QJsonObject{{QStringLiteral("F2.b0"), paths({"O1/O2"})}, {QStringLiteral("F1.b0"), paths({"O1"})}}));
    const MeshItem mount1{Kind::Component, QStringLiteral("C2"), QStringLiteral("O1/O2")};
    const MeshPlan pickedHidden = planSaveAsMesh({mount1}, mountsHidden, held, heldComponents, design);
    CHECK(pickedHidden.bodies == QStringList{QStringLiteral("F2.b0")});
    CHECK(pickedHidden.hidden.isEmpty());
    CHECK(pickedHidden.blocked.isEmpty());
    CHECK(meshItemsBodies({mount1}, mountsHidden) == QStringList{QStringLiteral("F2.b0")});
    CHECK(meshItemsOccurrences({mount1}, mountsHidden) == (QJsonObject{{QStringLiteral("F2.b0"), paths({"O1/O2"})}}));
    // Bracket:1 hidden itself: nothing in it is shown, all its bodies.
    const QJsonArray bracketHidden = design5366(false, false, false);
    const MeshPlan allOfIt = planSaveAsMesh({bracket}, bracketHidden, held, heldComponents, design);
    CHECK(allOfIt.bodies == (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F5.b0"), QStringLiteral("F2.b0")}));
    CHECK(allOfIt.hidden.isEmpty());
    CHECK(meshItemsBodies({bracket}, bracketHidden) ==
          (QStringList{QStringLiteral("F1.b0"), QStringLiteral("F5.b0"), QStringLiteral("F2.b0")}));
    CHECK(meshItemsOccurrences({bracket}, bracketHidden) ==
          (QJsonObject{{QStringLiteral("F1.b0"), paths({"O1"})},
                       {QStringLiteral("F5.b0"), paths({"O1"})},
                       {QStringLiteral("F2.b0"), paths({"O1/O2", "O1/O3"})}}));
  }

  // The export command File › Export's and Export…'s Selected bodies send:
  // the bodies with the occurrences picked, in one occurrence and in two;
  // none with component coordinates or the print plates, nor when every
  // body is written as the design shows it.
  const auto exportOf = [](const QJsonObject& extra) {
    QJsonObject out{{QStringLiteral("cmd"), QStringLiteral("export")},
                    {QStringLiteral("path"), QStringLiteral("Arm.step")},
                    {QStringLiteral("format"), QStringLiteral("step")}};
    for (auto option = extra.begin(); option != extra.end(); ++option) {
      out.insert(option.key(), option.value());
    }
    return out;
  };
  const QStringList armBodies{QStringLiteral("F2.b0"), QStringLiteral("F2.b1")};
  const QJsonObject one = meshItemsOccurrences({{Kind::Component, QStringLiteral("C1"), QStringLiteral("O2")}}, instances);
  command = exportOf({});
  insertSelectedBodies(command, armBodies, one, {});
  CHECK(command.value(QStringLiteral("bodies")).toArray() == QJsonArray::fromStringList(armBodies));
  CHECK(command.value(QStringLiteral("occurrences")).toObject() ==
        (QJsonObject{{QStringLiteral("F2.b0"), paths({"O2"})}, {QStringLiteral("F2.b1"), paths({"O2"})}}));
  const QJsonObject two = meshItemsOccurrences({{Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O1")},
                                                {Kind::Body, QStringLiteral("F2.b0"), QStringLiteral("O2")}},
                                               instances);
  command = exportOf({{QStringLiteral("format"), QStringLiteral("stl")}});
  insertSelectedBodies(command, {QStringLiteral("F2.b0")}, two, {});
  CHECK(command.value(QStringLiteral("occurrences")).toObject() ==
        (QJsonObject{{QStringLiteral("F2.b0"), paths({"O1", "O2"})}}));
  command = exportOf({{QStringLiteral("coordinates"), QStringLiteral("component")}});
  insertSelectedBodies(command, armBodies, one, {});
  CHECK(command.contains(QStringLiteral("bodies")) && !command.contains(QStringLiteral("occurrences")));
  command = exportOf({{QStringLiteral("format"), QStringLiteral("3mf")}, {QStringLiteral("plates"), QStringLiteral("one_file")}});
  insertSelectedBodies(command, armBodies, one, {});
  CHECK(!command.contains(QStringLiteral("occurrences")));
  command = exportOf({{QStringLiteral("coordinates"), QJsonObject{{QStringLiteral("frame"), QStringLiteral("F5")}}}});
  insertSelectedBodies(command, armBodies, one, {});
  CHECK(command.contains(QStringLiteral("occurrences")));
  command = exportOf({});
  insertSelectedBodies(command, {QStringLiteral("F1.b0")}, QJsonObject(), {});
  CHECK(command.contains(QStringLiteral("bodies")) && !command.contains(QStringLiteral("occurrences")));
  // A 3MF file on the print bed keeps a component picked as assembled
  // (`whole`, as 3D Print sends it); not off the bed, nor for the root.
  command = exportOf({{QStringLiteral("format"), QStringLiteral("3mf")}, {QStringLiteral("on_bed"), true}});
  insertSelectedBodies(command, armBodies, one, {QStringLiteral("O2"), QString(), QStringLiteral("O2")});
  CHECK(command.value(QStringLiteral("whole")).toArray() == QJsonArray{QStringLiteral("O2")});
  CHECK(command.contains(QStringLiteral("occurrences")));
  command = exportOf({{QStringLiteral("format"), QStringLiteral("3mf")}});
  insertSelectedBodies(command, armBodies, one, {QStringLiteral("O2")});
  CHECK(!command.contains(QStringLiteral("whole")) && command.contains(QStringLiteral("occurrences")));
  return failures;
}
MITCAD_UNIT_TEST(saveAsMeshTests);
