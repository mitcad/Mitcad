// SPDX-License-Identifier: MIT
// A component's origins hidden for it alone (mitcad#3997): the `document`
// query's display.folders.<component>.origins read into the snapshot; the
// component's joint origins (a library component's mount frames) are then
// a hidden kind, as View › Show › Origins makes every joint origin, while
// another component's stay shown; the folder's model name. The model's
// side: core/model-tests/joints/src/mount_system_3997_tests.rs.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"

#include <cstdio>
#include <memory>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "origins_folder.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// A model of two components' joint origins, F1 in C1 (a library
// component whose origins are hidden) and F2 in C2; `folders` the
// document's display.folders.
class OriginsModel : public CommandContext {
public:
  explicit OriginsModel(QJsonObject folders) : m_folders(std::move(folders)) {}

  QJsonValue query(const QJsonObject& query) const override {
    const QString name = query.value(QStringLiteral("query")).toString();
    if (name == QStringLiteral("timeline")) {
      QJsonArray features;
      for (const auto& [uid, component] : {std::pair{"F1", "C1"}, std::pair{"F2", "C2"}}) {
        features.append(QJsonObject{{QStringLiteral("uid"), QString::fromLatin1(uid)},
                                    {QStringLiteral("name"), QStringLiteral("mount:LeftEdge")},
                                    {QStringLiteral("type"), QStringLiteral("joint_origin")},
                                    {QStringLiteral("status"), QStringLiteral("ok")},
                                    {QStringLiteral("component"), QString::fromLatin1(component)}});
      }
      return QJsonObject{{QStringLiteral("features"), features}, {QStringLiteral("marker"), 2}};
    }
    if (name == QStringLiteral("document") && !m_folders.isEmpty()) {
      return QJsonObject{{QStringLiteral("display"), QJsonObject{{QStringLiteral("folders"), m_folders}}}};
    }
    return QJsonValue();
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  QJsonObject m_folders;
};

} // namespace

int originsFolderTests() {
  using Folder = DocumentSnapshot::Folder;
  CHECK(DocumentSnapshot::folderKey(Folder::Origins) == QStringLiteral("origins"));
  // C1's origins hidden, its other folders shown.
  const QJsonObject hidden{{QStringLiteral("C1"),
                            QJsonObject{{QStringLiteral("bodies"), true},
                                        {QStringLiteral("sketches"), true},
                                        {QStringLiteral("construction"), true},
                                        {QStringLiteral("origins"), false}}}};
  const DocumentSnapshot snapshot = DocumentSnapshot::read(OriginsModel(hidden));
  CHECK(!snapshot.folderShown(QStringLiteral("C1"), Folder::Origins));
  CHECK(snapshot.folderShown(QStringLiteral("C1"), Folder::Bodies));
  CHECK(snapshot.folderShown(QStringLiteral("C2"), Folder::Origins));
  const DocumentSnapshot::Feature* own = snapshot.feature(QStringLiteral("F1"));
  const DocumentSnapshot::Feature* other = snapshot.feature(QStringLiteral("F2"));
  CHECK(own != nullptr && other != nullptr);
  if (own != nullptr && other != nullptr) {
    CHECK(own->component == QStringLiteral("C1"));
    CHECK(snapshot.kindHidden(*own));
    CHECK(!snapshot.kindHidden(*other));
  }
  // A design without the setting (an older file): every joint origin shown.
  const DocumentSnapshot plain = DocumentSnapshot::read(OriginsModel(QJsonObject()));
  CHECK(plain.folderShown(QStringLiteral("C1"), Folder::Origins));
  CHECK(!plain.kindHidden(QStringLiteral("F1")));
  // View › Show › Origins off hides them all, as before.
  DocumentSnapshot shownOff = plain;
  shownOff.showOrigins = false;
  CHECK(shownOff.kindHidden(QStringLiteral("F2")));
  return failures;
}
MITCAD_UNIT_TEST(originsFolderTests);
