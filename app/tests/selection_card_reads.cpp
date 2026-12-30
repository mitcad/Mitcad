// SPDX-License-Identifier: MIT
// The selection card's model reads (mitcad#4944, MitCad Cloud feedback
// report 1932: picking a large body held the whole window for seconds while
// the card measured its area and volume). What a pick asks for the lines
// the card shows: a body with Area and Volume off (and no Mass, Material or
// totals shown) asks nothing, a face and an edge are measured for their
// always shown lines, the totals ask only what a shown total needs. And
// the reads off the UI thread with a slow model, which here answers only
// when the test says: the card is built at once with its reads wanted and
// none read, the same read is wanted once, one batch runs at a time, its
// answers are kept for the card built again, a refused read says so, a
// newer selection drops an older batch's answers, and a batch stopped part
// way keeps what it read and asks the rest again.
#include "UnitTests.hpp"
#include "framework/SelectionCardFields.hpp"
#include "framework/SelectionCardReads.hpp"

#include <cstdio>

#include <QHash>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "selection_card_reads.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

CardPickReads reads(bool measure, bool properties) {
  CardPickReads wanted;
  wanted.measure = measure;
  wanted.properties = properties;
  return wanted;
}

QJsonObject measureRequest(const QString& body) {
  return {{QStringLiteral("query"), QStringLiteral("measure")},
          {QStringLiteral("a"), QJsonObject{{QStringLiteral("body"), body}}}};
}

void pickTests() {
  // The defaults: a body is measured for its Area and Volume lines; no
  // properties (Mass and Material are off).
  const SelectionCardFields defaults;
  CHECK(cardPickReads(SelectKind::Body, false, defaults) == reads(true, false));
  // The reporter's choice: Area and Volume off. Nothing is asked of the
  // body at all.
  SelectionCardFields quiet;
  quiet.area = false;
  quiet.volume = false;
  CHECK(cardPickReads(SelectKind::Body, false, quiet) == reads(false, false));
  // Either line on asks the measure again.
  SelectionCardFields areaOnly = quiet;
  areaOnly.area = true;
  CHECK(cardPickReads(SelectKind::Body, false, areaOnly) == reads(true, false));
  SelectionCardFields volumeOnly = quiet;
  volumeOnly.volume = true;
  CHECK(cardPickReads(SelectKind::Body, false, volumeOnly) == reads(true, false));
  // Mass or Material: the properties of the placement, no measure.
  SelectionCardFields mass = quiet;
  mass.mass = true;
  CHECK(cardPickReads(SelectKind::Body, false, mass) == reads(false, true));
  SelectionCardFields material = quiet;
  material.material = true;
  CHECK(cardPickReads(SelectKind::Body, false, material) == reads(false, true));
  CHECK(cardPickReads(SelectKind::Component, false, material) == reads(false, true));
  CHECK(cardPickReads(SelectKind::Component, false, defaults) == reads(false, false));
  // A face's Radius, Diameter and ring lines show whatever Area says; an
  // edge's Length always, a single free edge's too (mitcad#6374); a whole
  // opening is no pick the measure query takes.
  CHECK(cardPickReads(SelectKind::Face, false, quiet) == reads(true, false));
  CHECK(cardPickReads(SelectKind::Face, false, defaults) == reads(true, false));
  CHECK(cardPickReads(SelectKind::Edge, false, quiet) == reads(true, false));
  CHECK(cardPickReads(SelectKind::Edge, true, defaults) == reads(false, false));
  // Items the card names without the measure or properties queries.
  CHECK(cardPickReads(SelectKind::Vertex, false, defaults) == reads(false, false));
  CHECK(cardPickReads(SelectKind::Sketch, false, defaults) == reads(false, false));
  CHECK(cardPickReads(SelectKind::Profile, false, defaults) == reads(false, false));
}

void totalTests() {
  const SelectionCardFields defaults;
  // One pick of a scope adds nothing up.
  CHECK(cardTotalReads(SelectKind::Edge, false, 1, defaults, false) == reads(false, false));
  CHECK(cardTotalReads(SelectKind::Edge, false, 2, defaults, false) == reads(true, false));
  CHECK(cardTotalReads(SelectKind::Edge, true, 2, defaults, false) == reads(false, false));
  CHECK(cardTotalReads(SelectKind::Face, false, 2, defaults, false) == reads(true, false));
  CHECK(cardTotalReads(SelectKind::Body, false, 2, defaults, false) == reads(true, false));
  // A component picked too: the placements from the properties.
  CHECK(cardTotalReads(SelectKind::Body, false, 2, defaults, true) == reads(true, true));
  CHECK(cardTotalReads(SelectKind::Component, false, 2, defaults, true) == reads(false, true));
  // Totals off: nothing for them.
  SelectionCardFields noTotals;
  noTotals.totals = false;
  CHECK(cardTotalReads(SelectKind::Body, false, 5, noTotals, true) == reads(false, false));
  CHECK(cardTotalReads(SelectKind::Edge, false, 5, noTotals, false) == reads(false, false));
  // Area and Volume off: no body or face total measures; Total mass only
  // asks the properties.
  SelectionCardFields quiet;
  quiet.area = false;
  quiet.volume = false;
  CHECK(cardTotalReads(SelectKind::Body, false, 3, quiet, false) == reads(false, false));
  CHECK(cardTotalReads(SelectKind::Component, false, 3, quiet, true) == reads(false, false));
  CHECK(cardTotalReads(SelectKind::Face, false, 3, quiet, false) == reads(false, false));
  CHECK(cardTotalReads(SelectKind::Edge, false, 3, quiet, false) == reads(true, false));
  SelectionCardFields mass = quiet;
  mass.mass = true;
  CHECK(cardTotalReads(SelectKind::Body, false, 3, mass, false) == reads(false, true));
  CHECK(cardTotalReads(SelectKind::Component, false, 3, mass, true) == reads(false, true));
}

// The window's card for one body pick as MainWindow::updateIdleCard asks
// it: the measure only where cardPickReads says. Returns whether the card
// shows a value now (false: its lines wait).
bool buildBodyCard(SelectionCardReads& cardReads, const SelectionCardFields& fields, QString& shown) {
  shown.clear();
  if (!cardPickReads(SelectKind::Body, false, fields).measure) {
    return true; // nothing asked: the heading and owner lines alone
  }
  const QJsonObject request = measureRequest(QStringLiteral("F1.b0"));
  return cardReads.answer(QStringLiteral("measure:F1.b0"), request, shown);
}

void slowModelTests() {
  QHash<QString, QString> store;
  SelectionCardReads cardReads(store);
  const SelectionCardFields defaults;

  // The card is built at once: the read is wanted, nothing is read yet.
  QString shown;
  CHECK(!buildBodyCard(cardReads, defaults, shown));
  CHECK(cardReads.wanted());
  CHECK(cardReads.pending());
  CHECK(!cardReads.running());
  CHECK(cardReads.asked() == 0);
  // Built again before the batch starts (a preference changed): still one.
  CHECK(!buildBodyCard(cardReads, defaults, shown));
  SelectionCardReads::Batch batch = cardReads.take();
  CHECK(batch.keys.size() == 1);
  CHECK(batch.requests.size() == 1);
  CHECK(batch.requests.value(0) == measureRequest(QStringLiteral("F1.b0")));
  CHECK(cardReads.asked() == 1);
  CHECK(cardReads.running());
  CHECK(!cardReads.wanted());
  // While the slow model reads: the card is built again without asking
  // again, and no second batch starts.
  CHECK(!buildBodyCard(cardReads, defaults, shown));
  CHECK(!cardReads.wanted());
  CHECK(cardReads.take().isEmpty());
  CHECK(cardReads.pending());
  // The answer comes: kept, the card built with it, nothing waits.
  const QString answer = QStringLiteral("{\"a\":{\"area\":600,\"volume\":1000}}");
  CHECK(cardReads.give(batch, 0, answer));
  CHECK(cardReads.finish(batch, false));
  CHECK(!cardReads.running());
  CHECK(!cardReads.pending());
  CHECK(buildBodyCard(cardReads, defaults, shown));
  CHECK(shown == answer);
  CHECK(store.value(QStringLiteral("measure:F1.b0")) == answer);
  CHECK(cardReads.asked() == 1);

  // The reporter's choice on the next pick: Area and Volume off, nothing
  // asked and nothing waits.
  cardReads.clear();
  SelectionCardFields quiet;
  quiet.area = false;
  quiet.volume = false;
  CHECK(buildBodyCard(cardReads, quiet, shown));
  CHECK(!cardReads.wanted());
  CHECK(!cardReads.pending());
  CHECK(cardReads.take().isEmpty());
  CHECK(cardReads.asked() == 0);
  // A line turned back on asks then.
  CHECK(!buildBodyCard(cardReads, defaults, shown));
  CHECK(cardReads.wanted());
}

void selectionChangeTests() {
  QHash<QString, QString> store;
  SelectionCardReads cardReads(store);
  QString text;
  const QJsonObject first = measureRequest(QStringLiteral("F1.b0"));
  const QJsonObject second = measureRequest(QStringLiteral("F2.b0"));
  CHECK(!cardReads.answer(QStringLiteral("first"), first, text));
  const SelectionCardReads::Batch older = cardReads.take();
  CHECK(older.keys.size() == 1);
  // A new pick while the slow read runs: the old answer is dropped, the new
  // read waits for the old batch to end (the window asks it to stop).
  cardReads.clear();
  CHECK(cardReads.runningStale());
  CHECK(!cardReads.pending());
  CHECK(!cardReads.answer(QStringLiteral("second"), second, text));
  CHECK(cardReads.pending());
  CHECK(cardReads.take().isEmpty());
  CHECK(!cardReads.give(older, 0, QStringLiteral("{}")));
  CHECK(!store.contains(QStringLiteral("first")));
  CHECK(cardReads.finish(older, true));
  CHECK(!cardReads.running());
  // The old pick's read is not asked again; the new one is.
  const SelectionCardReads::Batch newer = cardReads.take();
  CHECK(newer.keys.size() == 1);
  CHECK(newer.keys.value(0) == QStringLiteral("second"));
  CHECK(newer.generation == cardReads.generation());
  CHECK(newer.generation != older.generation);
  CHECK(cardReads.give(newer, 0, QStringLiteral("{\"a\":{}}")));
  CHECK(cardReads.finish(newer, false));
  CHECK(cardReads.answer(QStringLiteral("second"), second, text));
  // A batch's end told twice changes nothing.
  CHECK(!cardReads.finish(newer, false));
}

void stopAndFailureTests() {
  QHash<QString, QString> store;
  SelectionCardReads cardReads(store);
  QString text;
  CHECK(!cardReads.answer(QStringLiteral("a"), measureRequest(QStringLiteral("A")), text));
  CHECK(!cardReads.answer(QStringLiteral("b"), measureRequest(QStringLiteral("B")), text));
  CHECK(!cardReads.answer(QStringLiteral("c"), measureRequest(QStringLiteral("C")), text));
  SelectionCardReads::Batch batch = cardReads.take();
  CHECK(batch.keys.size() == 3);
  CHECK(cardReads.asked() == 3);
  // The model refused the first (an empty text: Measurements unavailable),
  // read the second, and the job gave way to the UI thread before the
  // third: what it read is kept, the third is asked again.
  CHECK(cardReads.give(batch, 0, QString()));
  CHECK(cardReads.give(batch, 1, QStringLiteral("{\"a\":{\"length\":5}}")));
  CHECK(!cardReads.give(batch, 7, QStringLiteral("{}"))); // no such read
  CHECK(cardReads.finish(batch, true));
  CHECK(cardReads.answer(QStringLiteral("a"), measureRequest(QStringLiteral("A")), text));
  CHECK(text.isEmpty());
  CHECK(cardReads.answer(QStringLiteral("b"), measureRequest(QStringLiteral("B")), text));
  CHECK(text == QStringLiteral("{\"a\":{\"length\":5}}"));
  CHECK(cardReads.wanted());
  batch = cardReads.take();
  CHECK(batch.keys.size() == 1);
  CHECK(batch.keys.value(0) == QStringLiteral("c"));
  CHECK(batch.requests.value(0) == measureRequest(QStringLiteral("C")));
  // The job failed as a whole: its reads not answered say so.
  CHECK(cardReads.finish(batch, false));
  CHECK(cardReads.answer(QStringLiteral("c"), measureRequest(QStringLiteral("C")), text));
  CHECK(text.isEmpty());
  CHECK(!cardReads.pending());
  // The job gave way as its last read was answered (mitcad#7910): the
  // answer is kept and nothing is asked again.
  CHECK(!cardReads.answer(QStringLiteral("d"), measureRequest(QStringLiteral("D")), text));
  batch = cardReads.take();
  CHECK(cardReads.give(batch, 0, QStringLiteral("{\"a\":{\"area\":7}}")));
  CHECK(cardReads.finish(batch, true));
  CHECK(!cardReads.pending());
  CHECK(cardReads.answer(QStringLiteral("d"), measureRequest(QStringLiteral("D")), text));
  CHECK(text == QStringLiteral("{\"a\":{\"area\":7}}"));
  // A text derived from answers is kept beside them until the selection
  // changes.
  cardReads.keep(QStringLiteral("block"), QStringLiteral("<b>Profile of Sketch1</b>"));
  CHECK(cardReads.kept(QStringLiteral("block"), text));
  cardReads.clear();
  CHECK(!cardReads.kept(QStringLiteral("block"), text));
  CHECK(store.isEmpty());
}

} // namespace

int selectionCardReadsTests() {
  pickTests();
  totalTests();
  slowModelTests();
  selectionChangeTests();
  stopAndFailureTests();
  return failures;
}

MITCAD_UNIT_TEST(selectionCardReadsTests);
