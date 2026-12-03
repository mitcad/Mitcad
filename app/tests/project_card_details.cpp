// SPDX-License-Identifier: MIT
// The Start page's project card's details (mitcad#2387, cloud/SpaceData.hpp,
// cloud/CloudSpaces.hpp): a project's description read and set (trimmed,
// cleared), a design's tags set by its file id with the design named in
// the words, the designs of a public page found by their paths in the
// project (or their one file name), Draft and Published from the page's
// state (and from its publications for a service before drafts), and
// Publish… sending the designs' .glb files for the 3D view only when there
// are some; against a stand-in for the core's commands.
#include "UnitTests.hpp"
#include "cloud/CloudSpaces.hpp"
#include "cloud/SpaceData.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "project_card_details.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The core's answers: one personal space holding the project Terrace.
struct CardStandIn {
  QVector<QJsonObject> commands;
  QString description = QStringLiteral("A deck.");
  QString refuse; // the error class to answer with ("" none)

  QJsonObject terrace() const {
    return {{QStringLiteral("id"), QStringLiteral("t")},
            {QStringLiteral("kind"), QStringLiteral("project")},
            {QStringLiteral("name"), QStringLiteral("Terrace")},
            {QStringLiteral("parent_id"), QStringLiteral("s1")},
            {QStringLiteral("space_id"), QStringLiteral("s1")},
            {QStringLiteral("access"), QStringLiteral("manager")},
            {QStringLiteral("licence"), QStringLiteral("CC-BY-4.0")},
            {QStringLiteral("description"), description}};
  }

  QJsonObject answer(const QJsonObject& command) {
    commands << command;
    const QString cmd = command.value(QStringLiteral("cmd")).toString();
    QJsonObject out{{QStringLiteral("error"), QJsonValue()}, {QStringLiteral("session"), QJsonValue()}};
    if (!refuse.isEmpty()) {
      out.insert(QStringLiteral("error"), QJsonObject{{QStringLiteral("class"), refuse},
                                                      {QStringLiteral("message"), QStringLiteral("refused")}});
      return out;
    }
    if (cmd == QLatin1String("spaces")) {
      out.insert(QStringLiteral("plan"), QStringLiteral("community"));
      out.insert(QStringLiteral("spaces"), QJsonArray{QJsonObject{{QStringLiteral("id"), QStringLiteral("s1")},
                                                                  {QStringLiteral("kind"), QStringLiteral("personal")},
                                                                  {QStringLiteral("name"), QStringLiteral("Ada")},
                                                                  {QStringLiteral("root_id"), QStringLiteral("s1")},
                                                                  {QStringLiteral("role"), QStringLiteral("manager")},
                                                                  {QStringLiteral("usage"), QJsonValue()}}});
    } else if (cmd == QLatin1String("children")) {
      out.insert(QStringLiteral("items"), QJsonArray{terrace()});
    } else if (cmd == QLatin1String("resource_description")) {
      description = command.value(QStringLiteral("description")).toString();
      QJsonObject resource = terrace();
      if (description.isEmpty()) {
        resource.remove(QStringLiteral("description"));
      }
      out.insert(QStringLiteral("resource"), resource);
    } else if (cmd == QLatin1String("resource_tags")) {
      out.insert(QStringLiteral("resource"),
                 QJsonObject{{QStringLiteral("id"), command.value(QStringLiteral("id"))},
                             {QStringLiteral("kind"), QStringLiteral("file")},
                             {QStringLiteral("name"), QStringLiteral("deck.mitcad")},
                             {QStringLiteral("tags"), command.value(QStringLiteral("tags"))}});
    } else if (cmd == QLatin1String("publish")) {
      out.insert(QStringLiteral("publication"), QJsonObject{{QStringLiteral("short_id"), QStringLiteral("p1")}});
    }
    return out;
  }
};

struct CardFixture {
  CardStandIn standIn;
  CloudSpaces spaces;

  CardFixture() : spaces(host()) {}

  CloudSpaces::Host host() {
    CloudSpaces::Host host;
    host.enabled = [] { return true; };
    host.account = [] { return true; };
    host.service = [] { return QStringLiteral("https://cloud.example"); };
    host.run = [this](const QJsonObject& command, const CloudSpaces::Answer& done) { done(standIn.answer(command)); };
    return host;
  }
};

QJsonObject file(const QString& id, const QString& path, const QStringList& tags) {
  return {{QStringLiteral("file_id"), id},
          {QStringLiteral("path"), path},
          {QStringLiteral("tags"), QJsonArray::fromStringList(tags)}};
}

void designTests() {
  const QJsonObject page{
      {QStringLiteral("files"),
       QJsonArray{file(QStringLiteral("f1"), QStringLiteral("deck.mitcad"), {QStringLiteral("outdoor")}),
                  file(QStringLiteral("f2"), QStringLiteral("parts/rail.mitcad"), {}),
                  file(QStringLiteral("f3"), QStringLiteral("other/rail.mitcad"), {}),
                  file(QStringLiteral("f4"), QStringLiteral(".mitcad/project.json"), {}),
                  file(QStringLiteral("f5"), QStringLiteral("notes.txt"), {})}}};
  const QVector<spaces::Design> designs = spaces::readDesigns(page);
  // The designs only: no project marker, no other files.
  CHECK(designs.size() == 3);
  const spaces::Design* deck = spaces::findDesign(designs, QStringLiteral("deck.mitcad"));
  CHECK(deck != nullptr && deck->fileId == QLatin1String("f1"));
  CHECK(deck != nullptr && deck->tags == QStringList{QStringLiteral("outdoor")});
  const spaces::Design* rail = spaces::findDesign(designs, QStringLiteral("parts/rail.mitcad"));
  CHECK(rail != nullptr && rail->fileId == QLatin1String("f2"));
  // By its file name only when one design has it.
  CHECK(spaces::findDesign(designs, QStringLiteral("old/rail.mitcad")) == nullptr);
  const spaces::Design* moved = spaces::findDesign(designs, QStringLiteral("old/deck.mitcad"));
  CHECK(moved != nullptr && moved->fileId == QLatin1String("f1"));
  CHECK(spaces::findDesign(designs, QStringLiteral("shed.mitcad")) == nullptr);

  // Draft from the first save, published by Publish.
  CHECK(!spaces::publishedProject({{QStringLiteral("state"), QStringLiteral("draft")}}));
  CHECK(spaces::publishedProject({{QStringLiteral("state"), QStringLiteral("published")}}));
  // A service before drafts: published once it has a publication.
  CHECK(!spaces::publishedProject({{QStringLiteral("publications"), QJsonArray{}}}));
  CHECK(spaces::publishedProject(
      {{QStringLiteral("publications"), QJsonArray{QJsonObject{{QStringLiteral("short_id"), QStringLiteral("p1")}}}}}));

  const QJsonObject command =
      spaces::descriptionCommand(QStringLiteral("https://cloud.example"), QStringLiteral("t"), QStringLiteral("  Hi\n"));
  CHECK(command.value(QStringLiteral("cmd")).toString() == QLatin1String("resource_description"));
  CHECK(command.value(QStringLiteral("description")).toString() == QLatin1String("Hi"));
}

void controllerTests() {
  CardFixture f;
  f.spaces.load();
  const spaces::Item* terrace = f.spaces.item(QStringLiteral("t"));
  CHECK(terrace != nullptr && terrace->description == QLatin1String("A deck."));

  // The description set and cleared, the listing following.
  QString error = QStringLiteral("unset");
  int changes = 0;
  QObject::connect(&f.spaces, &CloudSpaces::changed, [&changes] { ++changes; });
  f.spaces.setDescription(QStringLiteral("t"), QStringLiteral(" A deck for the garden. "),
                          [&error](const QString& e, bool) { error = e; });
  CHECK(error.isEmpty());
  CHECK(f.standIn.commands.last().value(QStringLiteral("description")).toString() ==
        QLatin1String("A deck for the garden."));
  CHECK(f.spaces.item(QStringLiteral("t"))->description == QLatin1String("A deck for the garden."));
  CHECK(changes == 1);
  f.spaces.setDescription(QStringLiteral("t"), QString(), [&error](const QString& e, bool) { error = e; });
  CHECK(error.isEmpty());
  CHECK(f.spaces.item(QStringLiteral("t"))->description.isEmpty());

  // A design's tags by its file id; a refusal names the design.
  f.spaces.setTags(QStringLiteral("f1"), {QStringLiteral("outdoor")}, [&error](const QString& e, bool) { error = e; },
                   QStringLiteral("deck.mitcad"));
  CHECK(error.isEmpty());
  CHECK(f.standIn.commands.last().value(QStringLiteral("id")).toString() == QLatin1String("f1"));
  f.standIn.refuse = QStringLiteral("forbidden");
  f.spaces.setTags(QStringLiteral("f1"), {}, [&error](const QString& e, bool) { error = e; },
                   QStringLiteral("deck.mitcad"));
  CHECK(error == QStringLiteral("Could not change the tags of deck.mitcad: you do not have the right for this."));
  f.spaces.setDescription(QStringLiteral("t"), QStringLiteral("x"), [&error](const QString& e, bool) { error = e; });
  CHECK(error.startsWith(QStringLiteral("Could not change the description of Terrace")));
  f.standIn.refuse.clear();

  // Publish… with the 3D view's files only when there are some.
  QString published;
  const QJsonObject fields{{QStringLiteral("title"), QStringLiteral("Terrace")},
                           {QStringLiteral("category"), QStringLiteral("Household")},
                           {QStringLiteral("licence"), QStringLiteral("CC-BY-4.0")}};
  f.spaces.publish(QStringLiteral("t"), fields, {}, {QStringLiteral("/copies/deck.glb")},
                   [&published](const QString&, const QJsonObject& p) {
                     published = p.value(QStringLiteral("short_id")).toString();
                   });
  CHECK(published == QLatin1String("p1"));
  CHECK(f.standIn.commands.last().value(QStringLiteral("viewer")).toArray() ==
        QJsonArray{QStringLiteral("/copies/deck.glb")});
  CHECK(f.standIn.commands.last().value(QStringLiteral("space_id")).toString() == QLatin1String("s1"));
  f.spaces.publish(QStringLiteral("t"), fields, {}, {}, [](const QString&, const QJsonObject&) {});
  CHECK(!f.standIn.commands.last().contains(QStringLiteral("viewer")));
}

} // namespace

int projectCardDetailsTests() {
  designTests();
  controllerTests();
  return failures;
}
MITCAD_UNIT_TEST(projectCardDetailsTests);
