// SPDX-License-Identifier: MIT
#pragma once

// An order list for one supplier as the window shows and saves it
// (mitcad#6166, app/COMMANDS.md "Order List"): the model's answer
// (`order_list`, core/model-api/src/reference/linked-designs.md "Order
// lists") read into rows, its CSV, what it leaves out in words, and the
// commands that keep a chosen article with the design. Which article a
// part is ordered by, the sums, the packs and the suppliers' upload files
// are the model's. Plain Qt Core, read by the unit test order_list; the
// window is OrderListDialog.hpp.

#include <QJsonArray>
#include <QJsonObject>
#include <QPair>
#include <QString>
#include <QStringList>
#include <QVector>

namespace mitcad::build {

// An article to choose for a part.
struct OrderArticleChoice {
  QString partNumber; // as the library writes it: what the design keeps
  QString text;       // for people: "00846  20 (8.8 zinc-plated)"
};

// A row of the list: an article, or a part that waits for one.
struct OrderRow {
  QString partNumber; // in the shop's own form; empty while unresolved
  QString designation;
  QString material;
  int pieces = 0;
  int packs = 0; // to order, where the part number means a pack; 0: not known
  int pack = 0;  // the pieces in a pack by My Part Numbers; 0: not known
  QString productUrl;
  QStringList parts; // the parts counted, for the tooltip
  bool unresolved = false; // a part that waits for its article
  bool needsPacks = false; // an article that waits for its packs
  // The parts whose article is one of several (the answer's `choices`),
  // the articles to choose from, and the chosen one's index (-1: none).
  QJsonArray choices;
  QVector<OrderArticleChoice> articles;
  int chosen = -1;
};

// A part to buy that the list leaves out.
struct OrderLeftOut {
  QString designation;
  int pieces = 0;
  QString supplier;
  QString partNumber;
  QString why; // in words
  QStringList parts;
  // The machining codes a profile cut to length is ordered with
  // (mitcad#7472): "4 × D17", one each.
  QStringList codes;
};

struct OrderSupplierChoice {
  QString id;
  QString name;
};

struct OrderUploadForm {
  QString id;
  QString name;
  QString extension;
};

struct OrderListData {
  QString supplier; // its id; empty when no supplier sells any of the parts
  QString supplierName;
  // Its part numbers mean packs (mitcad#6313): packs are ordered, not pieces.
  bool numbersArePacks = false;
  QVector<OrderSupplierChoice> suppliers;
  QVector<OrderRow> rows; // the parts that wait for a choice first
  QVector<OrderLeftOut> leftOut;
  QVector<OrderUploadForm> forms;
  int unresolved = 0;   // the parts that wait for an article
  int withoutPacks = 0; // the articles that wait for their packs

  // The rows ready to order.
  int lines() const { return static_cast<int>(rows.size()) - unresolved - withoutPacks; }
};

OrderListData orderListData(const QJsonObject& answer);

// What the list leaves out, each as a sentence: the parts without a chosen
// article, the articles without their packs, and the purchased parts the
// supplier does not sell. Empty when nothing is.
QStringList orderNotes(const OrderListData& list);

// The list as CSV: a heading row, then the part number, the pieces (the
// packs, and the heading Packs, where the part numbers mean packs) and the
// designation of each article ready to order; every line ends in CRLF. A
// part number is written character by character, its leading zeros and
// double spaces too, and it and the texts are always quoted: text, where
// the reader tells quoted fields from numbers. What is left out follows as rows with only a
// text (orderNotes).
QString orderCsv(const OrderListData& list);

// The commands that keep the article `partNumber` for `choices`, per
// design (a row's `design_path` in the Project scope, else empty);
// an empty part number: that take the choice away.
QVector<QPair<QString, QJsonArray>> orderChoiceCommands(const QJsonArray& choices, const QString& partNumber);

} // namespace mitcad::build
