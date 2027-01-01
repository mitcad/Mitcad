// SPDX-License-Identifier: MIT
// The component an occurrence path belongs to among given ones, as a context
// menu asks for each selected item (build/OccurrenceComponents, mitcad#8052):
// nothing is read when there are none to look for, and one `components`
// answer serves every item at any depth; before, each step of each path read
// the whole tree again.
#include "UnitTests.hpp"
#include "build/OccurrenceComponents.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QSet>
#include <QString>
#include <QStringList>

#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "occurrence_components.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandContext;
using mitcad::SelectionItem;
using mitcad::build::OccurrenceComponents;

QJsonObject occurrence(const char* uid, const char* component, const QJsonArray& children = {}) {
  return {{QStringLiteral("uid"), QString::fromLatin1(uid)},
          {QStringLiteral("component"), QString::fromLatin1(component)},
          {QStringLiteral("children"), children}};
}

// C1 placed twice (O1, O2), in it C2 (O3), in that C3 (O4); C4 (O5) beside.
class NestedModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& request) const override {
    if (request.value(QStringLiteral("query")).toString() != QStringLiteral("components")) {
      throw std::runtime_error("an unknown query");
    }
    ++m_reads;
    const QJsonArray inside{occurrence("O3", "C2", {occurrence("O4", "C3")})};
    return QJsonObject{{QStringLiteral("occurrences"),
                        QJsonArray{occurrence("O1", "C1", inside), occurrence("O2", "C1", inside),
                                   occurrence("O5", "C4")}}};
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

  int reads() const { return m_reads; }

private:
  mutable int m_reads = 0;
};

} // namespace

int occurrenceComponentsTests() {
  failures = 0;
  const NestedModel model;
  OccurrenceComponents components(model);
  const QString deep = QStringLiteral("O1/O3/O4");
  CHECK(components.innermost(deep, {}).isEmpty());
  CHECK(components.innermost(QString(), {QStringLiteral("C1")}).isEmpty());
  CHECK(model.reads() == 0);

  const QSet<QString> nested{QStringLiteral("C1"), QStringLiteral("C2")};
  CHECK(components.innermost(deep, nested) == QStringLiteral("C2"));
  CHECK(components.innermost(QStringLiteral("O2/O3/O4"), nested) == QStringLiteral("C2"));
  CHECK(components.innermost(QStringLiteral("O2"), nested) == QStringLiteral("C1"));
  CHECK(components.innermost(QStringLiteral("O5"), nested).isEmpty());
  CHECK(components.innermost(QStringLiteral("O5/O4"), nested).isEmpty());
  CHECK(components.along(deep) ==
        QStringList({QStringLiteral("C1"), QStringLiteral("C2"), QStringLiteral("C3")}));
  CHECK(model.reads() == 1);
  return failures;
}
MITCAD_UNIT_TEST(occurrenceComponentsTests);
