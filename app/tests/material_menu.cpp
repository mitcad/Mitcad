// SPDX-License-Identifier: MIT
// Material ▸ of the context menus (mitcad#1046): the design's materials
// and the targets' current one first, then the library materials assigned
// last that the design does not have (the newest first, at most eight);
// the recent list in the settings, the design's own materials never in it;
// the Replace Appearance question only for an appearance set by hand that
// the new material does not offer (mitcad#1067).
#include "UnitTests.hpp"
#include "print/MaterialMenuChoices.hpp"

#include <cstdio>

#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "material_menu.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::MaterialChoice;
using mitcad::MaterialMenuRows;

MaterialChoice choice(const char* key, bool inDesign) {
  MaterialChoice result;
  result.key = QString::fromLatin1(key);
  result.inDesign = inDesign;
  return result;
}

// As `library_items` lists them: the built-ins first, then by name.
QVector<MaterialChoice> items() {
  QVector<MaterialChoice> list;
  list.append(choice("mitcad/steel", false)); // 0: unused built-in
  list.append(choice("mitcad/abs", true));    // 1: a body uses it
  list.append(choice("mitcad/pla", false));   // 2
  list.append(choice("design/acme_petg", true)); // 3: the design's own
  list.append(choice("user/bench_pla", false));  // 4: in My library, not in the design
  list.append(choice("mitcad/petg", true));      // 5: the base library's, copied in
  list.append(choice("project/shop_asa", false)); // 6
  return list;
}

void rowTests() {
  // The design's in the items' order; the current one (default steel)
  // with them although no body names it.
  MaterialMenuRows rows = mitcad::materialMenuRows(items(), {QStringLiteral("mitcad/steel")}, {});
  CHECK(rows.design == (QVector<int>{0, 1, 3, 5}));
  CHECK(rows.recent.isEmpty());
  // Recent: the newest first; one in the design (petg, abs) and one gone
  // (nylon) left out.
  rows = mitcad::materialMenuRows(items(), {},
                                  {QStringLiteral("project/shop_asa"), QStringLiteral("mitcad/petg"),
                                   QStringLiteral("user/nylon"), QStringLiteral("user/bench_pla"),
                                   QStringLiteral("mitcad/abs"), QStringLiteral("mitcad/pla")});
  CHECK(rows.design == (QVector<int>{1, 3, 5}));
  CHECK(rows.recent == (QVector<int>{6, 4, 2}));
  // At most `limit` of them.
  rows = mitcad::materialMenuRows(items(), {},
                                  {QStringLiteral("project/shop_asa"), QStringLiteral("user/bench_pla"),
                                   QStringLiteral("mitcad/pla")},
                                  2);
  CHECK(rows.recent == (QVector<int>{6, 4}));
  // A recent one a target is made of is the design's, not recent.
  rows = mitcad::materialMenuRows(items(), {QStringLiteral("mitcad/pla")}, {QStringLiteral("mitcad/pla")});
  CHECK(rows.design == (QVector<int>{1, 2, 3, 5}));
  CHECK(rows.recent.isEmpty());
}

void recentListTests() {
  const QStringList list{QStringLiteral("a"), QStringLiteral("b"), QStringLiteral("c")};
  CHECK(mitcad::withRecentMaterial(list, QStringLiteral("c")) ==
        (QStringList{QStringLiteral("c"), QStringLiteral("a"), QStringLiteral("b")}));
  CHECK(mitcad::withRecentMaterial(list, QStringLiteral("d"), 3) ==
        (QStringList{QStringLiteral("d"), QStringLiteral("a"), QStringLiteral("b")}));
  QStringList many;
  for (int i = 0; i < 12; ++i) {
    many = mitcad::withRecentMaterial(many, QStringLiteral("user/m%1").arg(i));
  }
  CHECK(many.size() == mitcad::kRecentMaterials);
  CHECK(many.first() == QStringLiteral("user/m11"));
  CHECK(many.last() == QStringLiteral("user/m4"));

  CHECK(mitcad::isLibraryPlace(QStringLiteral("mitcad")));
  CHECK(mitcad::isLibraryPlace(QStringLiteral("user")));
  CHECK(mitcad::isLibraryPlace(QStringLiteral("project")));
  CHECK(!mitcad::isLibraryPlace(QStringLiteral("design")));
  CHECK(!mitcad::isLibraryPlace(QString()));

  // Kept in the settings and read back; the design's own are not kept.
  CHECK(mitcad::recentMaterials().isEmpty());
  mitcad::rememberRecentMaterial(QStringLiteral("mitcad"), QStringLiteral("mitcad/petg"));
  mitcad::rememberRecentMaterial(QStringLiteral("design"), QStringLiteral("design/acme_petg"));
  mitcad::rememberRecentMaterial(QStringLiteral("user"), QStringLiteral("user/bench_pla"));
  mitcad::rememberRecentMaterial(QStringLiteral("mitcad"), QStringLiteral("mitcad/petg"));
  CHECK(mitcad::recentMaterials() == (QStringList{QStringLiteral("mitcad/petg"), QStringLiteral("user/bench_pla")}));
  QSettings().remove(QStringLiteral("materials"));
}

QJsonObject bodyRow(const char* appearance, bool byHand) {
  QJsonObject row{{QStringLiteral("uid"), QStringLiteral("b1")}, {QStringLiteral("name"), QStringLiteral("Body1")}};
  if (appearance != nullptr) {
    row.insert(QStringLiteral("appearance"), QString::fromLatin1(appearance));
  }
  if (byHand) {
    row.insert(QStringLiteral("appearance_set_by_hand"), true);
  }
  return row;
}

// Replace Appearance (mitcad#1067): asked only for an appearance set by
// hand that the new material does not offer.
void replaceAppearanceTests() {
  // A material's list from its fields: the default first, once, whether
  // the list has it or not.
  const QJsonObject pla{{QStringLiteral("appearance"), QStringLiteral("bright_green")},
                        {QStringLiteral("appearances"),
                         QJsonArray{QStringLiteral("plastic_black"), QStringLiteral("translucent_blue")}}};
  const QStringList offered{QStringLiteral("bright_green"), QStringLiteral("plastic_black"),
                            QStringLiteral("translucent_blue")};
  CHECK(mitcad::materialAppearances(pla) == offered);
  const QJsonObject row{{QStringLiteral("appearance"), QStringLiteral("bright_green")},
                        {QStringLiteral("appearances"),
                         QJsonArray{QStringLiteral("bright_green"), QStringLiteral("plastic_black"),
                                    QStringLiteral("translucent_blue")}}};
  CHECK(mitcad::materialAppearances(row) == offered);
  CHECK(mitcad::materialAppearances(QJsonObject{{QStringLiteral("appearance"), QStringLiteral("steel")}}) ==
        QStringList{QStringLiteral("steel")});
  CHECK(mitcad::materialAppearances(QJsonObject()).isEmpty());

  // Set by hand: asked unless the material offers it, its default or
  // another of its list.
  CHECK(mitcad::asksToReplaceAppearance(bodyRow("paint_red", true), offered));
  CHECK(!mitcad::asksToReplaceAppearance(bodyRow("bright_green", true), offered));
  CHECK(!mitcad::asksToReplaceAppearance(bodyRow("translucent_blue", true), offered));
  // Not set by hand (the material's own): never asked.
  CHECK(!mitcad::asksToReplaceAppearance(bodyRow("paint_red", false), offered));
  CHECK(!mitcad::asksToReplaceAppearance(bodyRow(nullptr, false), offered));
  // A material that offers none: asked about any set by hand.
  CHECK(mitcad::asksToReplaceAppearance(bodyRow("translucent_blue", true), QStringList()));
}

// Appearance ▸ (mitcad#4924): the design's appearances (its own and the
// library's it uses, in the query's order), then the recent ones not among
// them, the newest first, at most five; the library's others are left to
// the class submenus.
void appearanceRowTests() {
  const auto look = [](const char* id, bool library) {
    mitcad::AppearanceChoice result;
    result.id = QString::fromLatin1(id);
    result.library = library;
    return result;
  };
  // As the `appearances` query lists them: the library's, then the design's.
  const QVector<mitcad::AppearanceChoice> known{look("steel_satin", true),    look("brass_polished", true),
                                                look("paint_red", true),      look("paint_blue", true),
                                                look("filament_black", true), look("red_copy", false)};
  // A fresh profile: no recent ones; the used one and the design's own.
  mitcad::AppearanceMenuRows rows = mitcad::appearanceMenuRows(known, {QStringLiteral("steel_satin")}, {});
  CHECK(rows.design == (QStringList{QStringLiteral("steel_satin"), QStringLiteral("red_copy")}));
  CHECK(rows.recent.isEmpty());
  // Recent: one in the design (red_copy) and one gone (gone_look) left out.
  rows = mitcad::appearanceMenuRows(known, {QStringLiteral("steel_satin")},
                                    {QStringLiteral("paint_blue"), QStringLiteral("red_copy"),
                                     QStringLiteral("gone_look"), QStringLiteral("brass_polished")});
  CHECK(rows.design == (QStringList{QStringLiteral("steel_satin"), QStringLiteral("red_copy")}));
  CHECK(rows.recent == (QStringList{QStringLiteral("paint_blue"), QStringLiteral("brass_polished")}));
  // At most `limit`.
  rows = mitcad::appearanceMenuRows(known, {}, {QStringLiteral("paint_blue"), QStringLiteral("brass_polished")}, 1);
  CHECK(rows.recent == QStringList{QStringLiteral("paint_blue")});
  // Used ones in the query's order, each once.
  rows = mitcad::appearanceMenuRows(known, {QStringLiteral("paint_red"), QStringLiteral("steel_satin"),
                                            QStringLiteral("paint_red")},
                                    {QStringLiteral("paint_red")});
  CHECK(rows.design ==
        (QStringList{QStringLiteral("steel_satin"), QStringLiteral("paint_red"), QStringLiteral("red_copy")}));
  CHECK(rows.recent.isEmpty());

  // What the design uses: the bodies' and the faces' own, the default and
  // the components' appearances of the materials it has; an unused
  // built-in's left out.
  const QJsonArray bodies{
      QJsonObject{{QStringLiteral("uid"), QStringLiteral("F1.b0")},
                  {QStringLiteral("appearance"), QStringLiteral("paint_red")}},
      QJsonObject{{QStringLiteral("uid"), QStringLiteral("F2.b0")},
                  {QStringLiteral("face_appearances"),
                   QJsonArray{QJsonObject{{QStringLiteral("face"), QStringLiteral("F2:end(c1)")},
                                          {QStringLiteral("appearance"), QStringLiteral("brass_polished")},
                                          {QStringLiteral("faces"), QJsonArray{QStringLiteral("F2:end(c1)")}}}}}}};
  const QJsonArray materials{
      QJsonObject{{QStringLiteral("id"), QStringLiteral("steel")},
                  {QStringLiteral("built_in"), true},
                  {QStringLiteral("appearance"), QStringLiteral("steel_satin")}},
      QJsonObject{{QStringLiteral("id"), QStringLiteral("abs")},
                  {QStringLiteral("built_in"), true},
                  {QStringLiteral("appearance"), QStringLiteral("plastic_white")},
                  {QStringLiteral("components"), QJsonArray{QStringLiteral("C1")}},
                  {QStringLiteral("component_appearances"),
                   QJsonObject{{QStringLiteral("C1"), QStringLiteral("paint_blue")}}}},
      QJsonObject{{QStringLiteral("id"), QStringLiteral("acme_petg")},
                  {QStringLiteral("built_in"), false},
                  {QStringLiteral("appearance"), QStringLiteral("paint_red")}}};
  CHECK(mitcad::usedAppearances(bodies, materials) ==
        (QStringList{QStringLiteral("paint_red"), QStringLiteral("brass_polished"), QStringLiteral("plastic_white"),
                     QStringLiteral("paint_blue")}));
  CHECK(mitcad::usedAppearances(QJsonArray(), QJsonArray()).isEmpty());

  // What a target shows: a face its own, else the body's, else the
  // material's; a face by its name as assigned or as found now.
  const QJsonObject painted = bodies.at(1).toObject();
  CHECK(mitcad::targetAppearance(painted, QStringLiteral("F2:end(c1)"), QStringLiteral("steel_satin")) ==
        QStringLiteral("brass_polished"));
  CHECK(mitcad::targetAppearance(painted, QStringLiteral("F2:side(c2)"), QStringLiteral("steel_satin")) ==
        QStringLiteral("steel_satin"));
  CHECK(mitcad::targetAppearance(painted, QString(), QStringLiteral("steel_satin")) ==
        QStringLiteral("steel_satin"));
  CHECK(mitcad::targetAppearance(bodies.at(0).toObject(), QStringLiteral("F1:end(c1)"),
                                 QStringLiteral("steel_satin")) == QStringLiteral("paint_red"));
  CHECK(mitcad::targetAppearance(QJsonObject(), QString(), QString()).isEmpty());
  // The check mark: one appearance shown by all targets only.
  CHECK(mitcad::commonMaterial({QStringLiteral("paint_red"), QStringLiteral("paint_red")}) ==
        QStringLiteral("paint_red"));
  CHECK(mitcad::commonMaterial({QStringLiteral("paint_red"), QStringLiteral("steel_satin")}).isEmpty());
}

// Material ▸'s library groups (mitcad#4924): MitCad's library materials
// the design has left out, by group in the groups' order; an unknown
// group is Other; items not offered there and empty groups left out.
void materialGroupTests() {
  const auto grouped = [](const char* key, bool inDesign, const char* group, bool offered) {
    MaterialChoice result = choice(key, inDesign);
    result.group = QString::fromLatin1(group);
    result.grouped = offered;
    return result;
  };
  const QVector<MaterialChoice> list{
      grouped("mitcad/steel", false, "metals", true),           // 0
      grouped("mitcad/abs", true, "plastics", true),            // 1: in the design
      grouped("mitcad/pla", false, "fdm_plastics", true),       // 2
      grouped("design/acme_petg", true, "fdm_plastics", false), // 3: the design's own
      grouped("user/bench_pla", false, "fdm_plastics", false),  // 4: My library
      grouped("mitcad/brass", false, "metals", true),           // 5
      grouped("mitcad/odd", false, "", true)};                  // 6: no group
  const QStringList groups{QStringLiteral("metals"), QStringLiteral("plastics"), QStringLiteral("fdm_plastics"),
                           QStringLiteral("resins"), QStringLiteral("wood"), QStringLiteral("other")};
  const MaterialMenuRows rows = mitcad::materialMenuRows(list, {}, {});
  CHECK(rows.design == (QVector<int>{1, 3}));
  const QVector<mitcad::MaterialGroupRows> result = mitcad::materialLibraryGroups(list, rows, groups);
  CHECK(result.size() == 3);
  if (result.size() == 3) {
    CHECK(result[0].group == QStringLiteral("metals"));
    CHECK(result[0].items == (QVector<int>{0, 5}));
    CHECK(result[1].group == QStringLiteral("fdm_plastics"));
    CHECK(result[1].items == QVector<int>{2});
    CHECK(result[2].group == QStringLiteral("other"));
    CHECK(result[2].items == QVector<int>{6});
  }
  // A target's material is the design's row, not a group's.
  const MaterialMenuRows current = mitcad::materialMenuRows(list, {QStringLiteral("mitcad/steel")}, {});
  const QVector<mitcad::MaterialGroupRows> withSteel = mitcad::materialLibraryGroups(list, current, groups);
  CHECK(!withSteel.isEmpty() && withSteel.first().items == QVector<int>{5});
}

// Material ▸ My Library ▸ (mitcad#8222): all of My library's materials by
// group, one neither in the design nor assigned lately too; a pick of one
// of its appearances is one command per body, material and appearance
// together, so one undo step.
void myLibraryTests() {
  const auto mine = [](const char* key, bool inDesign, const char* group) {
    MaterialChoice result = choice(key, inDesign);
    result.group = QString::fromLatin1(group);
    result.mine = result.key.startsWith(QStringLiteral("user/"));
    result.grouped = result.key.startsWith(QStringLiteral("mitcad/"));
    return result;
  };
  const QVector<MaterialChoice> list{
      mine("mitcad/steel", true, "metals"),         // 0
      mine("mitcad/brass", false, "metals"),        // 1
      mine("user/bench_pla", true, "fdm_plastics"), // 2: in the design too
      mine("user/shop_brass", false, "metals"),     // 3: neither there nor recent
      mine("project/shop_asa", false, "fdm_plastics")}; // 4: the project's
  const QStringList groups{QStringLiteral("metals"), QStringLiteral("plastics"), QStringLiteral("fdm_plastics"),
                           QStringLiteral("other")};
  const MaterialMenuRows rows = mitcad::materialMenuRows(list, {}, {});
  CHECK(!rows.design.contains(3) && !rows.recent.contains(3));
  const QVector<mitcad::MaterialGroupRows> result = mitcad::myLibraryGroups(list, groups);
  CHECK(result.size() == 2);
  if (result.size() == 2) {
    CHECK(result[0].group == QStringLiteral("metals"));
    CHECK(result[0].items == QVector<int>{3});
    CHECK(result[1].group == QStringLiteral("fdm_plastics"));
    CHECK(result[1].items == QVector<int>{2});
  }
  // MitCad's groups are as before, without My library's.
  const QVector<mitcad::MaterialGroupRows> library = mitcad::materialLibraryGroups(list, rows, groups);
  CHECK(library.size() == 1 && library.first().items == QVector<int>{1});
  CHECK(mitcad::myLibraryGroups({list[0], list[4]}, groups).isEmpty());

  const QJsonObject named{{QStringLiteral("material"), QStringLiteral("shop_brass")},
                          {QStringLiteral("library"), QStringLiteral("user")}};
  const QJsonArray commands =
      mitcad::materialLookCommands({QStringLiteral("F1.b0")}, named, QStringLiteral("brass_turned"));
  CHECK(commands == (QJsonArray{QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_body_material")},
                                            {QStringLiteral("uid"), QStringLiteral("F1.b0")},
                                            {QStringLiteral("material"), QStringLiteral("shop_brass")},
                                            {QStringLiteral("library"), QStringLiteral("user")},
                                            {QStringLiteral("appearance_id"), QStringLiteral("brass_turned")}}}));
}

// Appearance ▸'s Clear Face Appearances (mitcad#5475): a body target with
// faces of their own loses them all; a face target only its own, by the
// name it was picked by; a body without any adds nothing, and
// with nothing at all the entry is not shown.
void clearFaceAppearanceTests() {
  const auto own = [](const char* face, const char* appearance, const QStringList& found) {
    return QJsonObject{{QStringLiteral("face"), QString::fromLatin1(face)},
                       {QStringLiteral("appearance"), QString::fromLatin1(appearance)},
                       {QStringLiteral("faces"), QJsonArray::fromStringList(found)}};
  };
  const QJsonArray bodies{
      // Every face of its own.
      QJsonObject{{QStringLiteral("uid"), QStringLiteral("F1.b0")},
                  {QStringLiteral("face_appearances"),
                   QJsonArray{own("F1:top", "steel_polished", {QStringLiteral("F1:top")}),
                              own("F1:bottom", "steel_polished", {QStringLiteral("F1:bottom")}),
                              // Renamed since it was given: found by another name now.
                              own("F1:side(c1[c4,c2])", "steel_polished", {QStringLiteral("F1:side(c1[c4,c5])")})}}},
      // None of its own, an appearance of the body's.
      QJsonObject{{QStringLiteral("uid"), QStringLiteral("F2.b0")},
                  {QStringLiteral("appearance"), QStringLiteral("brass_polished")}},
      // A binding only.
      QJsonObject{{QStringLiteral("uid"), QStringLiteral("F3.b0")},
                  {QStringLiteral("face_appearance_exprs"),
                   QJsonObject{{QStringLiteral("F3:top"), QStringLiteral("if(A; 'paint_red'; 'paint_blue')")}}}}};
  const auto body = [](const char* uid) { return mitcad::AppearanceTarget{QString::fromLatin1(uid), QString()}; };
  const auto face = [](const char* uid, const char* name) {
    return mitcad::AppearanceTarget{QString::fromLatin1(uid), QString::fromLatin1(name)};
  };

  // A body with faces of their own, one without: the first only.
  mitcad::FaceAppearanceClearing clearing = mitcad::faceAppearanceClearing(bodies, {body("F1.b0"), body("F2.b0")});
  CHECK(clearing.bodies == QStringList{QStringLiteral("F1.b0")});
  CHECK(clearing.faces.isEmpty());
  CHECK(clearing.pickedFaces == 0);
  CHECK(!clearing.isEmpty());
  // A body without any: nothing, the entry is not shown.
  clearing = mitcad::faceAppearanceClearing(bodies, {body("F2.b0")});
  CHECK(clearing.isEmpty());
  CHECK(mitcad::faceAppearanceClearing(QJsonArray(), {body("F1.b0")}).isEmpty());
  CHECK(mitcad::faceAppearanceClearing(bodies, {}).isEmpty());
  // A binding counts as a face's own.
  clearing = mitcad::faceAppearanceClearing(bodies, {body("F3.b0")});
  CHECK(clearing.bodies == QStringList{QStringLiteral("F3.b0")});

  // Faces: their own only, each once by the name it was picked by (a
  // renamed one by the name it has now, which the model finds its look by);
  // a face without one adds nothing.
  clearing = mitcad::faceAppearanceClearing(
      bodies, {face("F1.b0", "F1:top"), face("F1.b0", "F1:side(c1[c4,c5])"), face("F1.b0", "F1:top"),
               face("F1.b0", "F1:side0"), face("F3.b0", "F3:top")});
  CHECK(clearing.bodies.isEmpty());
  CHECK(clearing.pickedFaces == 3);
  CHECK(clearing.faces.size() == 2);
  if (clearing.faces.size() == 2) {
    CHECK(clearing.faces[0].body == QStringLiteral("F1.b0"));
    CHECK(clearing.faces[0].faces == (QStringList{QStringLiteral("F1:top"), QStringLiteral("F1:side(c1[c4,c5])")}));
    CHECK(clearing.faces[1].body == QStringLiteral("F3.b0"));
    CHECK(clearing.faces[1].faces == QStringList{QStringLiteral("F3:top")});
  }
  // Faces without their own only: the entry is not shown.
  CHECK(mitcad::faceAppearanceClearing(bodies, {face("F1.b0", "F1:side0"), face("F2.b0", "F2:top")}).isEmpty());
  // A body targeted as a whole takes its faces along: no face command.
  clearing = mitcad::faceAppearanceClearing(bodies, {face("F1.b0", "F1:top"), body("F1.b0")});
  CHECK(clearing.bodies == QStringList{QStringLiteral("F1.b0")});
  CHECK(clearing.faces.isEmpty());
  CHECK(clearing.pickedFaces == 0);

  // An appearance that follows a feature's faces (mitcad#5754) is no face's
  // own: Clear Face Appearances is not offered for it alone (it keeps it),
  // and the face shows it.
  const QJsonArray linked{QJsonObject{
      {QStringLiteral("uid"), QStringLiteral("F4.b0")},
      {QStringLiteral("face_appearances"),
       QJsonArray{QJsonObject{{QStringLiteral("feature"), QStringLiteral("F5")},
                              {QStringLiteral("appearance"), QStringLiteral("paint_red")},
                              {QStringLiteral("faces"), QJsonArray{QStringLiteral("F5:top")}}}}}}};
  CHECK(mitcad::faceAppearanceClearing(linked, {body("F4.b0")}).isEmpty());
  CHECK(mitcad::faceAppearanceClearing(linked, {face("F4.b0", "F5:top")}).isEmpty());
  CHECK(mitcad::targetAppearance(linked.first().toObject(), QStringLiteral("F5:top"),
                                 QStringLiteral("steel_satin")) == QStringLiteral("paint_red"));
  CHECK(mitcad::targetAppearance(linked.first().toObject(), QStringLiteral("F4:side0"),
                                 QStringLiteral("steel_satin")) == QStringLiteral("steel_satin"));
}

} // namespace

int materialMenuTests() {
  rowTests();
  replaceAppearanceTests();
  appearanceRowTests();
  materialGroupTests();
  myLibraryTests();
  clearFaceAppearanceTests();
  // The settings in a folder of the test's own, never the user's.
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("material_menu"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  CHECK(QSettings().fileName().startsWith(directory.path()));
  recentListTests();
  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}
MITCAD_UNIT_TEST(materialMenuTests);
