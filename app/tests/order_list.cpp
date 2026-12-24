// SPDX-License-Identifier: MIT
// The Bill of Materials' Order List… (mitcad#6166, build/OrderList.hpp): the
// model's answer as the window's rows (the parts that wait for an article
// first, a chosen article among its part's), the packs of a supplier whose
// part numbers mean packs (mitcad#6313), what is left out in words, the CSV
// (a part number with its double spaces and leading zeros, quoted; the
// pieces a number; the left-out parts counted at the end, no note without
// any), and the commands that keep or clear a choice, per design.
#include "UnitTests.hpp"
#include "build/OrderList.hpp"

#include <cstdio>

#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "order_list.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad::build;

QString s(const char* text) { return QString::fromUtf8(text); }

QJsonObject object(const char* json) { return QJsonDocument::fromJson(QByteArray(json)).object(); }

// Two screws, a nut whose name has a quote, a screw that waits, a bushing
// the supplier does not sell and a profile cut to length.
QJsonObject answer() {
  return object(R"json({
    "supplier": {"id": "wurth", "name": "Würth", "parts": 4}, "region": "FI",
    "suppliers": [{"id": "wurth", "name": "Würth", "parts": 4}, {"id": "acme", "name": "Acme", "parts": 1}],
    "lines": [
      {"part_number": "0084 6 20", "shop_part_number": "00846  20", "designation": "ISO 4762 M6x20",
       "material": "8.8 zinc-plated", "pieces": 120, "packs": null, "unresolved": false,
       "product_url": "https://shop.example.org/1", "shop": "Shop",
       "parts": [{"name": "Screw", "pieces": 120}], "choices": []},
      {"part_number": "0096 6 20", "shop_part_number": "00966  20", "designation": "ISO 4762 M6x20",
       "material": "A2", "pieces": 3, "packs": null, "unresolved": false, "product_url": null, "shop": null,
       "parts": [{"name": "Screw A2", "pieces": 1}, {"name": "Screw open", "pieces": 2, "design": "Trailer"}],
       "choices": [{"name": "Screw open", "owner": "C7", "set": "Order Articles", "key": "wurth",
                    "design_path": "Trailer.mitcad",
                    "articles": [{"part_number": "0084 6 20", "shop_part_number": "00846  20", "material": "8.8"},
                                 {"part_number": "0096 6 20", "shop_part_number": "00966  20", "material": "A2"}]}]},
      {"part_number": "0317 6", "shop_part_number": "03176", "designation": "Nut 1/4\"", "material": "",
       "pieces": 1, "packs": null, "unresolved": false, "product_url": null, "shop": null,
       "parts": [{"name": "Nut", "pieces": 1}], "choices": []}],
    "unresolved": [
      {"designation": "ISO 4762 M6x25", "name": "Long screw", "pieces": 4,
       "choice": {"name": "Long screw", "owner": "C9", "set": "Order Articles", "key": "wurth",
                  "articles": [{"part_number": "0084 6 25", "shop_part_number": "00846  25", "material": ""},
                               {"part_number": "0096 6 25", "shop_part_number": "00966  25", "material": "A2"}]}}],
    "left_out": [
      {"designation": "Bushing", "pieces": 1, "supplier": "", "part_number": "", "reason": "not_sold",
       "parts": [{"name": "Bushing", "pieces": 1}]},
      {"designation": "Tube 40", "pieces": 2, "supplier": "Acme", "part_number": "T40", "reason": "cut_to_length",
       "parts": [{"name": "Tube", "pieces": 2}]}],
    "totals": {"lines": 3, "pieces": 124, "unresolved": 1, "left_out": 2},
    "forms": [{"id": "list", "name": "List", "extension": "txt"}]
  })json");
}

void rowTests() {
  const OrderListData list = orderListData(answer());
  CHECK(list.supplier == s("wurth") && list.supplierName == s("Würth"));
  CHECK(list.suppliers.size() == 2 && list.suppliers.at(1).id == s("acme"));
  CHECK(list.rows.size() == 4 && list.unresolved == 1 && list.lines() == 3);
  CHECK(!list.numbersArePacks && list.withoutPacks == 0);
  const OrderRow waits = list.rows.at(0);
  CHECK(waits.unresolved && waits.partNumber.isEmpty() && waits.chosen == -1 && waits.pieces == 4);
  CHECK(waits.articles.size() == 2 && waits.articles.at(0).text == s("00846  25"));
  CHECK(waits.articles.at(1).text == s("00966  25 (A2)") && waits.articles.at(1).partNumber == s("0096 6 25"));
  const OrderRow steel = list.rows.at(1);
  CHECK(steel.partNumber == s("00846  20") && steel.pieces == 120 && steel.packs == 0 && !steel.needsPacks);
  CHECK(steel.articles.isEmpty() && steel.productUrl == s("https://shop.example.org/1"));
  const OrderRow stainless = list.rows.at(2);
  CHECK(stainless.chosen == 1 && stainless.articles.size() == 2);
  CHECK(stainless.parts == QStringList({s("Screw A2 × 1"), s("Trailer/Screw open × 2")}));
  CHECK(list.leftOut.size() == 2 && list.leftOut.at(0).why.contains(s("Würth")));
  CHECK(list.leftOut.at(1).why != list.leftOut.at(0).why && list.leftOut.at(1).supplier == s("Acme"));
  CHECK(list.forms.size() == 1 && list.forms.at(0).extension == s("txt"));
  // An answer without a list (an error's).
  const OrderListData none = orderListData(object(R"json({"error": {"message": "no"}})json"));
  CHECK(none.supplier.isEmpty() && none.rows.isEmpty() && none.lines() == 0 && orderNotes(none).isEmpty());
}

void csvTests() {
  OrderListData list = orderListData(answer());
  const QStringList lines = orderCsv(list).split(s("\r\n"));
  // The heading, three articles, two notes, and nothing after the last end.
  CHECK(lines.size() == 7 && lines.last().isEmpty());
  CHECK(lines.value(1) == s("\"00846  20\",120,\"ISO 4762 M6x20\""));
  CHECK(lines.value(2) == s("\"00966  20\",3,\"ISO 4762 M6x20\""));
  CHECK(lines.value(3) == s("\"03176\",1,\"Nut 1/4\"\"\""));
  const QStringList notes = orderNotes(list);
  CHECK(notes.size() == 2 && notes.value(0).contains(QLatin1Char('1')) && notes.value(1).contains(QLatin1Char('2')));
  CHECK(lines.value(4) == s(",,\"%1\"").arg(notes.value(0)));
  CHECK(lines.value(5) == s(",,\"%1\"").arg(notes.value(1)));
  // Nothing left out: the articles alone.
  list.rows.removeFirst();
  list.unresolved = 0;
  list.leftOut.clear();
  CHECK(orderCsv(list).split(s("\r\n")).size() == 5);
}

// A supplier whose part numbers mean packs: 25 pieces without packs, and 7
// for which 2 packs of 5 are filled in from My Part Numbers.
void packsTests() {
  const OrderListData list = orderListData(object(R"json({
    "supplier": {"id": "acme", "name": "Acme", "parts": 2, "numbers_are_packs": true},
    "lines": [
      {"shop_part_number": "R-4", "designation": "Rivet", "pieces": 25, "pack": null, "packs": null,
       "unresolved": true},
      {"shop_part_number": "A-620", "designation": "Screw", "pieces": 7, "pack": 5, "packs": 2,
       "unresolved": false}],
    "totals": {"lines": 1, "pieces": 7, "unresolved": 1, "left_out": 0}
  })json"));
  CHECK(list.numbersArePacks && list.withoutPacks == 1 && list.unresolved == 0 && list.lines() == 1);
  CHECK(list.rows.at(0).needsPacks && list.rows.at(0).packs == 0 && list.rows.at(0).pieces == 25);
  CHECK(!list.rows.at(1).needsPacks && list.rows.at(1).packs == 2);
  CHECK(list.rows.at(0).pack == 0 && list.rows.at(1).pack == 5);
  const QStringList lines = orderCsv(list).split(s("\r\n"));
  const QStringList notes = orderNotes(list);
  CHECK(notes.size() == 1 && lines.size() == 4);
  CHECK(lines.value(0) == s("\"Part Number\",\"Packs\",\"Designation\""));
  CHECK(lines.value(1) == s("\"A-620\",2,\"Screw\""));
  CHECK(lines.value(2) == s(",,\"%1\"").arg(notes.value(0)));
}

void choiceTests() {
  const OrderListData list = orderListData(answer());
  // A choice in the design itself.
  const auto chosen = orderChoiceCommands(list.rows.at(0).choices, s("0096 6 25"));
  CHECK(chosen.size() == 1 && chosen.at(0).first.isEmpty() && chosen.at(0).second.size() == 1);
  const QJsonObject set = chosen.at(0).second.at(0).toObject();
  CHECK(set.value(s("cmd")).toString() == s("set_property"));
  CHECK(set.value(s("owner")).toString() == s("C9") && set.value(s("set")).toString() == s("Order Articles"));
  CHECK(set.value(s("key")).toString() == s("wurth") && set.value(s("value")).toString() == s("0096 6 25"));
  // Cleared in another design of the project.
  const auto cleared = orderChoiceCommands(list.rows.at(2).choices, QString());
  CHECK(cleared.size() == 1 && cleared.at(0).first == s("Trailer.mitcad"));
  const QJsonObject remove = cleared.at(0).second.at(0).toObject();
  CHECK(remove.value(s("cmd")).toString() == s("remove_property") && !remove.contains(s("value")));
  // An article the part does not have is not set.
  CHECK(orderChoiceCommands(list.rows.at(0).choices, s("0084 6 20")).isEmpty());
  // Several parts of one design in one step, another design's in its own.
  QJsonArray several = list.rows.at(2).choices;
  QJsonObject other = several.at(0).toObject();
  other.insert(s("owner"), s("C8"));
  several.append(other);
  other.insert(s("design_path"), s("Frame.mitcad"));
  several.append(other);
  const auto designs = orderChoiceCommands(several, s("0084 6 20"));
  CHECK(designs.size() == 2 && designs.at(0).second.size() == 2 && designs.at(1).second.size() == 1);
}

} // namespace

int orderListTests() {
  failures = 0;
  rowTests();
  csvTests();
  packsTests();
  choiceTests();
  return failures;
}
MITCAD_UNIT_TEST(orderListTests);
