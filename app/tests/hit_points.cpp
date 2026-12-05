// SPDX-License-Identifier: MIT
// Where a click hit a picked entity kept with it (mitcad#3410, GitHub
// mitcad/Mitcad#1152; view/HitPoints.hpp), as the context menu and the
// leader annotations' Pick use it:
// - fillHitPoint: a right click on a face selected before without a point
//   (a Browser pick, a window) gives it the click's point; a point it has
//   is kept; the same face of another occurrence, the body or component
//   selected whole, another face and a click without a point fill
//   nothing; the selection's members and order stay as they were;
// - moveHitPoint: a leader's pick clicked again takes the new click's
//   point (a missing one or another), on its own entity only; a click
//   without a point changes nothing.
#include "UnitTests.hpp"

#include <array>
#include <cstdio>
#include <optional>

#include <QString>

#include "framework/Selection.hpp"
#include "view/HitPoints.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "hit_points.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

using Point = std::optional<std::array<double, 3>>;

SelectionItem face(const QString& name, const QString& occurrence = QString(), Point at = std::nullopt) {
  SelectionItem item;
  item.kind = SelectKind::Face;
  item.owner = QStringLiteral("F4.b0");
  item.name = name;
  item.geometry = QStringLiteral("other");
  item.occurrence = occurrence;
  item.at = at;
  return item;
}

SelectionItem body(const QString& occurrence = QString()) {
  SelectionItem item;
  item.kind = SelectKind::Body;
  item.owner = QStringLiteral("F4.b0");
  item.occurrence = occurrence;
  return item;
}

const QString kSide = QStringLiteral("F4:side(c1)");
const QString kEnd = QStringLiteral("F4:end(r{c1})");
const Point kHit = std::array<double, 3>{3.5, -2.25, 12.0};
const Point kEarlier = std::array<double, 3>{-4.0, 1.0, 20.0};

void fillTests() {
  // The face selected without a point: the right click's point fills it.
  {
    Selection selection{face(kSide)};
    CHECK(fillHitPoint(selection, face(kSide, QString(), kHit)));
    CHECK(selection.size() == 1);
    CHECK(selection.first().at == kHit);
    CHECK(selection.first().name == kSide);
  }
  // On a placed occurrence the same: its point is the component's, as the
  // view gives it.
  {
    Selection selection{face(kSide, QStringLiteral("O1"))};
    CHECK(fillHitPoint(selection, face(kSide, QStringLiteral("O1"), kHit)));
    CHECK(selection.first().at == kHit);
  }
  // A point it has is kept.
  {
    Selection selection{face(kSide, QString(), kEarlier)};
    CHECK(!fillHitPoint(selection, face(kSide, QString(), kHit)));
    CHECK(selection.first().at == kEarlier);
  }
  // A right click without a point (none hit) fills nothing.
  {
    Selection selection{face(kSide)};
    CHECK(!fillHitPoint(selection, face(kSide)));
    CHECK(!selection.first().at);
  }
  // Another entity: the same face of another occurrence or of the root,
  // another face, the body selected whole.
  {
    Selection selection{face(kSide, QStringLiteral("O1")), face(kEnd), body()};
    CHECK(!fillHitPoint(selection, face(kSide, QStringLiteral("O2"), kHit)));
    CHECK(!fillHitPoint(selection, face(kSide, QString(), kHit)));
    for (const SelectionItem& item : selection) {
      CHECK(!item.at);
    }
  }
  // In a selection of several, only its own entry; members and order kept.
  {
    Selection selection{face(kEnd), face(kSide), body(QStringLiteral("O1"))};
    const Selection before = selection;
    CHECK(fillHitPoint(selection, face(kSide, QString(), kHit)));
    CHECK(selection == before);
    CHECK(!selection.at(0).at);
    CHECK(selection.at(1).at == kHit);
    CHECK(!selection.at(2).at);
  }
  // An invalid target (nothing under the right click).
  {
    Selection selection{face(kSide)};
    SelectionItem nothing;
    nothing.at = kHit;
    CHECK(!fillHitPoint(selection, nothing));
    CHECK(!selection.first().at);
  }
}

void moveTests() {
  // A pick made without a point gets the repick's.
  {
    Selection entries{face(kSide)};
    CHECK(moveHitPoint(entries, face(kSide, QString(), kHit)));
    CHECK(entries.size() == 1);
    CHECK(entries.first().at == kHit);
  }
  // A pick with a point takes the new click's: the arrow moves there.
  {
    Selection entries{face(kSide, QString(), kEarlier)};
    CHECK(moveHitPoint(entries, face(kSide, QString(), kHit)));
    CHECK(entries.first().at == kHit);
    // The same click again changes nothing.
    CHECK(!moveHitPoint(entries, face(kSide, QString(), kHit)));
    CHECK(entries.first().at == kHit);
  }
  // A click without a point keeps the one there is.
  {
    Selection entries{face(kSide, QString(), kEarlier)};
    CHECK(!moveHitPoint(entries, face(kSide)));
    CHECK(entries.first().at == kEarlier);
  }
  // Another entity's click moves nothing: another occurrence, another
  // face, a face of a body picked whole.
  {
    Selection entries{face(kSide, QStringLiteral("O1"), kEarlier)};
    CHECK(!moveHitPoint(entries, face(kSide, QStringLiteral("O2"), kHit)));
    CHECK(!moveHitPoint(entries, face(kEnd, QStringLiteral("O1"), kHit)));
    CHECK(entries.first().at == kEarlier);
    Selection whole{body()};
    CHECK(!moveHitPoint(whole, face(kSide, QString(), kHit)));
    CHECK(!whole.first().at);
  }
  // A body picked where clicked (Note, Material Note) moves with a click on
  // the body again.
  {
    SelectionItem clicked = body();
    clicked.at = kHit;
    Selection entries{body()};
    CHECK(moveHitPoint(entries, clicked));
    CHECK(entries.first().at == kHit);
  }
}

} // namespace

int hitPointsTests() {
  failures = 0;
  fillTests();
  moveTests();
  return failures;
}
MITCAD_UNIT_TEST(hitPointsTests);
