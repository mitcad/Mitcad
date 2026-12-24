// SPDX-License-Identifier: MIT
// What the BUILD commands read of the design after each part placed
// (build/DesignRead, mitcad#6088): a framed wall's 44 junctions take one
// `components`, one `build_parts` and one `build_junctions` query, not two
// `components` queries for each junction; the junctions named by their
// components; a query the model refuses leaves its part empty.
#include "UnitTests.hpp"
#include "build/DesignRead.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "build_design_read.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandContext;
using mitcad::SelectionItem;
using mitcad::build::DesignRead;
using mitcad::build::readDesign;

constexpr int kStuds = 22;

// A wall of two plates (C1, C2) and 22 studs, each stud meeting both; the
// first junction has a fastener, the last stud no name.
class WallModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject& request) const override {
    const QString name = request.value(QStringLiteral("query")).toString();
    m_asked << name;
    if (name == m_refused) {
      throw std::runtime_error("refused");
    }
    QJsonArray entries;
    if (name == QStringLiteral("components")) {
      entries.append(component(1, QStringLiteral("Bottom plate")));
      entries.append(component(2, QStringLiteral("Top plate")));
      for (int stud = 0; stud + 1 < kStuds; ++stud) {
        entries.append(component(3 + stud, QStringLiteral("Stud %1").arg(stud + 1)));
      }
      return QJsonObject{{QStringLiteral("components"), entries}};
    }
    if (name == QStringLiteral("build_parts")) {
      for (int part = 1; part <= kStuds + 2; ++part) {
        entries.append(QJsonObject{{QStringLiteral("component"), uid(part)}});
      }
      return QJsonObject{{QStringLiteral("parts"), entries}};
    }
    if (name == QStringLiteral("build_junctions")) {
      for (int stud = 0; stud < kStuds; ++stud) {
        for (int plate = 1; plate <= 2; ++plate) {
          const bool first = entries.isEmpty();
          entries.append(QJsonObject{
              {QStringLiteral("id"), QStringLiteral("J%1").arg(entries.size())},
              {QStringLiteral("kind"), QStringLiteral("T")},
              {QStringLiteral("a"), QJsonObject{{QStringLiteral("component"), uid(3 + stud)}}},
              {QStringLiteral("b"), QJsonObject{{QStringLiteral("component"), uid(plate)}}},
              {QStringLiteral("connectors"), first ? QJsonArray{uid(90)} : QJsonArray()}});
        }
      }
      return QJsonObject{{QStringLiteral("junctions"), entries}};
    }
    throw std::runtime_error("an unknown query");
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

  void refuse(const QString& name) { m_refused = name; }
  const QStringList& asked() const { return m_asked; }

private:
  static QString uid(int number) { return QStringLiteral("C%1").arg(number); }
  static QJsonObject component(int number, const QString& name) {
    return {{QStringLiteral("uid"), uid(number)}, {QStringLiteral("name"), name}};
  }
  QString m_refused;
  mutable QStringList m_asked;
};

void onceTests() {
  const WallModel model;
  const DesignRead read = readDesign(model);
  CHECK(model.asked().size() == 3);
  CHECK(model.asked().count(QStringLiteral("components")) == 1);
  CHECK(model.asked().count(QStringLiteral("build_parts")) == 1);
  CHECK(model.asked().count(QStringLiteral("build_junctions")) == 1);
  CHECK(read.parts.size() == kStuds + 2);
  CHECK(read.junctions.size() == 2 * kStuds);
  CHECK(read.junctionChoices.size() == 2 * kStuds);
}

void namesTests() {
  const WallModel model;
  const DesignRead read = readDesign(model);
  CHECK(read.junctionChoices.first().first == QStringLiteral("J0"));
  CHECK(read.junctionChoices.first().second ==
        QStringLiteral("T junction of Stud 1 and Bottom plate, connected"));
  CHECK(read.junctionChoices.at(1).second == QStringLiteral("T junction of Stud 1 and Top plate"));
  // A component the model does not list: its uid.
  CHECK(read.junctionChoices.last().second == QStringLiteral("T junction of C24 and Top plate"));
}

void refusedTests() {
  WallModel model;
  model.refuse(QStringLiteral("build_junctions"));
  const DesignRead read = readDesign(model);
  CHECK(read.junctions.isEmpty() && read.junctionChoices.isEmpty());
  CHECK(read.parts.size() == kStuds + 2);
  CHECK(!read.components.isEmpty());
}

} // namespace

int buildDesignReadTests() {
  failures = 0;
  onceTests();
  namesTests();
  refusedTests();
  return failures;
}
MITCAD_UNIT_TEST(buildDesignReadTests);
