// SPDX-License-Identifier: MIT
// The BUILD part an item of a nested assembly belongs to, as a context menu
// asks for its whole selection (build::PartFinder, mitcad#8052): the
// innermost BUILD part on the item's path, the same one at each of its
// places, none for an ordinary component beside it; the model read once for
// all of them, and its occurrences not at all without BUILD parts.
#include "UnitTests.hpp"
#include "build/BuildModel.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "build_part_finder.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandContext;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using mitcad::build::PartFinder;

QJsonObject occurrence(const char* uid, const char* component, const QJsonArray& children = {}) {
  return {{QStringLiteral("uid"), QString::fromLatin1(uid)},
          {QStringLiteral("component"), QString::fromLatin1(component)},
          {QStringLiteral("children"), children}};
}

// The subassembly C1 is placed twice (O1, O2). In it the BUILD part C2 (O3)
// with the BUILD part C3 (O4) and the ordinary C4 (O5) inside, and the
// ordinary C5 (O6) beside it.
class NestedModel : public CommandContext {
public:
  explicit NestedModel(bool withParts) : m_withParts(withParts) {}

  QJsonValue query(const QJsonObject& request) const override {
    const QString name = request.value(QStringLiteral("query")).toString();
    if (name == QStringLiteral("build_parts")) {
      ++m_partReads;
      QJsonArray parts;
      if (m_withParts) {
        parts = {QJsonObject{{QStringLiteral("component"), QStringLiteral("C2")}},
                 QJsonObject{{QStringLiteral("component"), QStringLiteral("C3")}}};
      }
      return QJsonObject{{QStringLiteral("parts"), parts}};
    }
    if (name == QStringLiteral("components")) {
      ++m_treeReads;
      const QJsonArray inside{occurrence("O3", "C2", {occurrence("O4", "C3"), occurrence("O5", "C4")}),
                              occurrence("O6", "C5")};
      return QJsonObject{{QStringLiteral("occurrences"),
                          QJsonArray{occurrence("O1", "C1", inside), occurrence("O2", "C1", inside)}}};
    }
    throw std::runtime_error("an unknown query");
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

  int partReads() const { return m_partReads; }
  int treeReads() const { return m_treeReads; }

private:
  bool m_withParts;
  mutable int m_partReads = 0;
  mutable int m_treeReads = 0;
};

SelectionItem faceIn(const char* path) {
  return {SelectKind::Face, QStringLiteral("F1.b0"), QStringLiteral("F1:end"), QStringLiteral("plane"),
          QString::fromLatin1(path)};
}

SelectionItem componentItem(const char* component) {
  return {SelectKind::Component, QString::fromLatin1(component), QString(), QString()};
}

// The found part's component; "none" without one.
QString found(PartFinder& finder, const SelectionItem& item) {
  const auto part = finder.partOf(item);
  return part ? part->component : QStringLiteral("none");
}

void nestedTests() {
  const NestedModel model(true);
  PartFinder finder(model);
  const QString none = QStringLiteral("none");
  CHECK(found(finder, faceIn("O1/O3/O4")) == QStringLiteral("C3")); // the innermost of the two
  CHECK(found(finder, faceIn("O1/O3")) == QStringLiteral("C2"));
  CHECK(found(finder, faceIn("O1/O3/O5")) == QStringLiteral("C2")); // an ordinary component in a part
  CHECK(found(finder, faceIn("O2/O3/O4")) == QStringLiteral("C3")); // the second placement
  CHECK(found(finder, faceIn("O2/O3")) == QStringLiteral("C2"));
  CHECK(found(finder, faceIn("O1/O6")) == none);
  CHECK(found(finder, faceIn("O1")) == none);
  CHECK(found(finder, faceIn("")) == none);
  // A component picked without a place.
  CHECK(found(finder, componentItem("C3")) == QStringLiteral("C3"));
  CHECK(found(finder, componentItem("C5")) == none);
  CHECK(model.partReads() == 1);
  CHECK(model.treeReads() == 1);
}

// Both placements of a part, the part inside it and an ordinary component.
void mixedTests() {
  const NestedModel model(true);
  const auto parts = mitcad::build::partsOf(
      {faceIn("O1/O6"), faceIn("O1/O3"), faceIn("O2/O3"), faceIn("O2/O3/O4")}, model);
  CHECK(parts.size() == 2);
  CHECK(!parts.isEmpty() && parts.first().component == QStringLiteral("C2"));
  CHECK(!parts.isEmpty() && parts.last().component == QStringLiteral("C3"));
  CHECK(model.partReads() == 1);
  CHECK(model.treeReads() == 1);
}

void withoutPartsTests() {
  const NestedModel model(false);
  PartFinder finder(model);
  CHECK(found(finder, faceIn("O1/O3/O4")) == QStringLiteral("none"));
  CHECK(found(finder, componentItem("C3")) == QStringLiteral("none"));
  CHECK(model.partReads() == 1);
  CHECK(model.treeReads() == 0);
}

} // namespace

int buildPartFinderTests() {
  failures = 0;
  nestedTests();
  mixedTests();
  withoutPartsTests();
  return failures;
}
MITCAD_UNIT_TEST(buildPartFinderTests);
