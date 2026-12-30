// SPDX-License-Identifier: MIT
// What a library says of a size (library/RowDetails.hpp): the designation
// and articles of the row on Place Component's card, and the size that comes
// with a choice in Insert from Library (mitcad#6923): a search that names
// one row by its size or an article's number, one of those a size searched
// for found (mitcad#7929), or the one row with a star.
#include "UnitTests.hpp"
#include "library/RowDetails.hpp"

#include <cstdio>

#include <QByteArray>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QList>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "row_details.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

QJsonObject object(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

// A screw's sizes, as library_show gives them.
QJsonObject screwTable() {
  return object(R"({"default": "M5x16", "rows": [
    {"name": "M5x16", "select": {"Size": "M5", "Length": "16"},
     "supplier_parts": [{"supplier": "a", "part_number": "0084 5 16"}, {"supplier": "b", "part_number": "55-1"}]},
    {"name": "M5x20", "select": {"Size": "M5", "Length": "20"}, "part_number": "OWN-20",
     "supplier_parts": [{"supplier": "a", "part_number": "0084 5 20"}, {"supplier": "b", "part_number": "55-1"}]},
    {"name": "M6x20", "select": {"Size": "M6", "Length": "20"}, "supplier_url": "https://example.org/m6x20"}]})");
}

QString found(const char* text) { return mitcad::rowOfSearch(screwTable(), QString::fromUtf8(text)); }

} // namespace

int rowDetailsTests() {
  using namespace mitcad;
  failures = 0;
  // One size, by its name or its options' values; the component's own words
  // count for nothing.
  CHECK(found("M5x16") == QLatin1String("M5x16"));
  CHECK(found("4762 m5X20") == QLatin1String("M5x20"));
  CHECK(found("screw M6") == QLatin1String("M6x20"));
  CHECK(found("  M5   20 ") == QLatin1String("M5x20"));
  // Several sizes, or none.
  CHECK(found("M5").isEmpty());
  CHECK(found("20").isEmpty());
  CHECK(found("M6 16").isEmpty());
  CHECK(found("4762").isEmpty());
  CHECK(found("").isEmpty());
  // An article's number, spaces in it too, and the row's own; one that two
  // sizes have names none.
  CHECK(found("0084 5 20") == QLatin1String("M5x20"));
  CHECK(found("own-20") == QLatin1String("M5x20"));
  CHECK(found("55-1").isEmpty());
  // Nothing to choose from: no table, or one size.
  CHECK(rowOfSearch(QJsonObject(), QStringLiteral("M5")).isEmpty());
  CHECK(rowOfSearch(object(R"({"rows": [{"name": "M5"}]})"), QStringLiteral("M5")).isEmpty());

  // The size a search starts with (mitcad#7929): the one it names, or of the
  // several found by "M5" the one most like the default, of which only the
  // thread was chosen. None when the search found no size.
  const FoundRow named = startRowOfSearch(screwTable(), QStringLiteral("M5x20"), {QStringLiteral("M5x20")});
  CHECK(named.row == QLatin1String("M5x20") && named.option.isEmpty());
  QJsonObject longScrew = screwTable();
  longScrew.insert(QStringLiteral("default"), QStringLiteral("M6x20"));
  longScrew.insert(QStringLiteral("selectors"), QJsonArray{QStringLiteral("Size"), QStringLiteral("Length")});
  const FoundRow thread =
      startRowOfSearch(longScrew, QStringLiteral("M5"), {QStringLiteral("M5x16"), QStringLiteral("M5x20")});
  CHECK(thread.row == QLatin1String("M5x20") && thread.option == QLatin1String("Size"));
  CHECK(startRowOfSearch(screwTable(), QStringLiteral("screw"), {}).row.isEmpty());

  // The one size with a star that this version has.
  const QString library = QStringLiteral("parts");
  const QString screw = QStringLiteral("screw");
  const PartStar whole{library, screw, QString()};
  const PartStar m5x20{library, screw, QStringLiteral("M5x20")};
  const PartStar m6x20{library, screw, QStringLiteral("M6x20")};
  const PartStar gone{library, screw, QStringLiteral("M8x20")};
  const PartStar other{library, QStringLiteral("nut"), QStringLiteral("M5x16")};
  CHECK(starredRow(screwTable(), {whole, other, m5x20, gone}, library, screw) == QLatin1String("M5x20"));
  CHECK(starredRow(screwTable(), {m5x20, m6x20}, library, screw).isEmpty());
  CHECK(starredRow(screwTable(), {whole, other, gone}, library, screw).isEmpty());

  // A row's designation and articles: asked once, with the row, the Standard
  // filter's standard and an open table's values.
  QList<QJsonObject> asked;
  QJsonObject answer = object(R"({"designation": "DIN 912 M6x20", "modeled_threads": false,
    "supplier_parts": [{"supplier": "a", "part_number": "0084 6 20"}]})");
  const JsonRunner run = [&asked, &answer](const QJsonObject& request) {
    asked << request;
    return answer;
  };
  RowDetailsRequest request;
  request.library = object(R"({"id": "parts", "url": "u", "rev": "r", "component": "screw", "config": "old"})");
  request.name = QStringLiteral("Socket screw");
  request.row = QStringLiteral("M6x20");
  request.standard = QStringLiteral("DIN 912");
  request.values = object(R"({"Length": "20 mm"})");
  request.component = object(R"({"supplier_url": "https://example.org/screw"})");
  request.suppliers = QJsonArray{object(R"({"id": "a"})")};
  request.tableRow = screwTable().value(QStringLiteral("rows")).toArray().at(2).toObject();
  RowDetails details = rowDetails(run, request);
  CHECK(asked.size() == 1);
  CHECK(asked.value(0) == object(R"({"cmd": "library_configure", "id": "parts", "url": "u", "rev": "r",
    "component": "screw", "config": "M6x20", "standard": "DIN 912", "values": {"Length": "20 mm"}})"));
  CHECK(details.designation == QLatin1String("DIN 912 M6x20"));
  CHECK(details.supplier.title == QLatin1String("DIN 912 M6x20"));
  CHECK(details.supplier.parts.size() == 1);
  CHECK(details.supplier.suppliers.size() == 1);
  CHECK(details.supplier.productPage == QLatin1String("https://example.org/m6x20"));
  CHECK(details.configured.value(QStringLiteral("modeled_threads")).isBool());
  CHECK(details.log.startsWith(QLatin1String("row M6x20: designation DIN 912 M6x20; supplier part numbers ")));

  // No size and no articles: nothing asked, nothing to show.
  asked.clear();
  request.row.clear();
  request.values.reset();
  details = rowDetails(run, request);
  CHECK(asked.isEmpty());
  CHECK(details.designation.isEmpty() && details.supplier.parts.isEmpty() && details.log.isEmpty());
  // The user's own numbers of a component without sizes, and of the values
  // chosen of one with options.
  request.component = object(R"({"suppliers": [{"id": "mine", "own": true}],
    "supplier_parts": [{"supplier": "mine", "part_number": "7"}]})");
  details = rowDetails(run, request);
  CHECK(asked.isEmpty());
  CHECK(details.supplier.parts.size() == 1);
  CHECK(details.supplier.title == QLatin1String("Socket screw"));
  request.component = object(R"({"suppliers": [{"id": "mine", "own": true}]})");
  request.values = object(R"({"Length": "300 mm"})");
  details = rowDetails(run, request);
  CHECK(asked.size() == 1);
  CHECK(!asked.value(0).contains(QStringLiteral("config")));
  CHECK(details.supplier.parts.size() == 1);
  return failures;
}

MITCAD_UNIT_TEST(rowDetailsTests);
