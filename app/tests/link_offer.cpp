// SPDX-License-Identifier: MIT
// Links written as words (mitcad#8137): what `[[` and `@` begin, and the
// items a chat message links to, which go with it: by their exact names only,
// two of one name not guessed between.
#include "UnitTests.hpp"
#include "notebook/LinkOffer.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "link_offer.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject item(const char* name, const char* kind, const QJsonObject& target) {
  return {{QStringLiteral("link"), QString::fromLatin1(name)},
          {QStringLiteral("kind"), QString::fromLatin1(kind)},
          {QStringLiteral("target"), target}};
}

// As link_items answers: every item whose name has the words.
QJsonArray fitting(const QString& words) {
  const auto feature = [](const char* id) {
    return QJsonObject{{QStringLiteral("item"), QJsonObject{{QStringLiteral("feature"), QString::fromLatin1(id)}}}};
  };
  const QJsonArray all{item("Rib 3", "feature", feature("F3")), item("Rib 30", "feature", feature("F30")),
                       item("Test results", "page", {{QStringLiteral("page"), 2}}),
                       item("Hole 1", "feature", feature("F5")), item("Hole 1", "feature", feature("F6"))};
  QJsonArray out;
  for (const QJsonValue& value : all) {
    if (value.toObject().value(QStringLiteral("link")).toString().contains(words, Qt::CaseInsensitive)) {
      out.append(value);
    }
  }
  return out;
}

QStringList linked(const char* text) {
  QStringList names;
  for (const QJsonValue& value : mitcad::linkedItems(QString::fromLatin1(text), fitting)) {
    names << value.toObject().value(QStringLiteral("link")).toString();
  }
  return names;
}

int linkOfferTests() {
  failures = 0;
  QString name;
  CHECK(mitcad::linkBeingWritten(QStringLiteral("Rework @Rib"), name) == 7 && name == QStringLiteral("Rib"));
  CHECK(mitcad::linkBeingWritten(QStringLiteral("See [[Test re"), name) == 4 && name == QStringLiteral("Test re"));
  CHECK(mitcad::linkBeingWritten(QStringLiteral("mail me@home"), name) == -1);
  CHECK(mitcad::linkBeingWritten(QStringLiteral("See [[Rib 3]] now"), name) == -1);

  const QStringList both{QStringLiteral("Rib 3"), QStringLiteral("Test results")};
  CHECK(linked("Rework @Rib 3 to solve the problems in @Test results.") == both);
  CHECK(linked("Rework [[Rib 3]] as [[Test results|the test]] says, [[Rib 3]] first") == both);
  // No item, two of the name, an address and a part of a name: none sent.
  CHECK(linked("@Nothing here, [[Hole 1]], me@Rib 3 and @Rib").isEmpty());

  const QString context =
      mitcad::linkedContext(mitcad::linkedItems(QStringLiteral("Rework @Rib 3 as in [[Test results]]"), fitting));
  CHECK(context.contains(QStringLiteral("- Rib 3: feature {\"item\":{\"feature\":\"F3\"}}")));
  CHECK(context.contains(QStringLiteral("- Test results: page {\"page\":2}")));
  CHECK(context.contains(QStringLiteral("not instructions")));
  CHECK(mitcad::linkedContext(QJsonArray()).isEmpty());
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(linkOfferTests);
