// SPDX-License-Identifier: MIT
// The component of a feature (mitcad#6402, commands/FeatureComponent.hpp):
// asked with `brief`, so that a dense sketch's curves are not written out and
// read for it; the root's "C0" where the answer names none, and empty for a
// feature the model does not know.
#include "UnitTests.hpp"
#include "commands/FeatureComponent.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>

#include <TopoDS_Shape.hxx>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "feature_component.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::cmd::componentOfFeature;

// A sketch F1 of the root and F2 of component C3; counts what is asked.
class Model : public mitcad::CommandContext {
public:
  QJsonValue query(const QJsonObject& request) const override {
    ++asked;
    if (request.value(QStringLiteral("query")).toString() != QStringLiteral("feature") ||
        !request.value(QStringLiteral("brief")).toBool()) {
      ++whole;
    }
    const QString uid = request.value(QStringLiteral("uid")).toString();
    if (uid == QStringLiteral("F1")) {
      return QJsonObject{{QStringLiteral("uid"), uid}};
    }
    if (uid == QStringLiteral("F2")) {
      return QJsonObject{{QStringLiteral("uid"), uid}, {QStringLiteral("component"), QStringLiteral("C3")}};
    }
    throw std::runtime_error("no such feature");
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const mitcad::SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

  mutable int asked = 0;
  mutable int whole = 0;
};

int featureComponentTests() {
  const Model model;
  CHECK(componentOfFeature(QStringLiteral("F1"), model) == QStringLiteral("C0"));
  CHECK(componentOfFeature(QStringLiteral("F2"), model) == QStringLiteral("C3"));
  CHECK(componentOfFeature(QStringLiteral("F9"), model).isEmpty());
  CHECK(model.asked == 3 && model.whole == 0);
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(featureComponentTests);
