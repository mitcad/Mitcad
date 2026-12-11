// SPDX-License-Identifier: MIT
// What Pattern's Pattern to Follow takes (mitcad#4206, follow-up of
// mitcad#4158; commands/PatternFollow.hpp): a pattern picked in the
// timeline or through a face it made is taken; a face whose name points at
// a feature the design does not have, or a pattern deleted after the input
// was filled, is not offered to follow, and the model's refusal of the
// `feature` query does not leave the check (on hover and pick it ended the
// application). The model's refusal is a rust::Error, a std::exception; the
// stand-in model throws a std::exception with the model's words, as the
// unit tests without the bridge do.
#include "UnitTests.hpp"
#include "commands/PatternFollow.hpp"

#include <cstdio>
#include <exception>
#include <memory>
#include <stdexcept>
#include <utility>

#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QStringList>

#include <TopoDS_Shape.hxx>

#include "framework/Command.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "pattern_follow.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::CommandContext;
using mitcad::SelectionItem;
using mitcad::SelectKind;
using mitcad::cmd::followablePattern;
using mitcad::cmd::followablePick;
using mitcad::cmd::followedFeature;

// A model with features by uid and type: its `feature` query answers for
// the ones it has and refuses any other as the model does (it throws), and
// a feature can be deleted after a pick was made. It records the uids the
// `feature` query was asked for.
class FollowModel : public CommandContext {
public:
  explicit FollowModel(QJsonObject types) : m_types(std::move(types)) {}

  QJsonValue query(const QJsonObject& request) const override {
    if (request.value(QStringLiteral("query")).toString() != QStringLiteral("feature")) {
      return QJsonValue();
    }
    const QString uid = request.value(QStringLiteral("uid")).toString();
    m_asked << uid;
    if (!m_types.contains(uid)) {
      throw std::runtime_error("There is no such feature in the design.");
    }
    return QJsonObject{{QStringLiteral("uid"), uid}, {QStringLiteral("type"), m_types.value(uid)}};
  }
  std::shared_ptr<mitcad::geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

  void remove(const QString& uid) { m_types.remove(uid); }
  const QStringList& asked() const { return m_asked; }

private:
  QJsonObject m_types;
  mutable QStringList m_asked;
};

SelectionItem feature(const char* uid) {
  return {SelectKind::Feature, QString::fromLatin1(uid), QString(), QString(), QString()};
}

SelectionItem face(const char* body, const char* name, const char* occurrence = "") {
  return {SelectKind::Face, QString::fromLatin1(body), QString::fromLatin1(name), QStringLiteral("cylinder"),
          QString::fromLatin1(occurrence)};
}

// followablePick's answer; false with a failed check when the refusal
// leaves it.
bool takes(const SelectionItem& item, const CommandContext& model) {
  try {
    return followablePick(item, model);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "pattern_follow.cpp: the Pattern to Follow check threw: %s\n", e.what());
    ++failures;
    return false;
  }
}

FollowModel design() {
  return FollowModel(QJsonObject{{QStringLiteral("F2"), QStringLiteral("extrude")},
                                 {QStringLiteral("F3"), QStringLiteral("rectangular_pattern")},
                                 {QStringLiteral("F4"), QStringLiteral("circular_pattern")},
                                 {QStringLiteral("F5"), QStringLiteral("path_pattern")},
                                 {QStringLiteral("F6"), QStringLiteral("pattern_at_points")},
                                 {QStringLiteral("F7"), QStringLiteral("mirror")}});
}

// The four patterns are taken from the timeline and through a face they
// made; other features are not.
void takenTests() {
  const FollowModel model = design();
  CHECK(takes(feature("F3"), model));
  CHECK(takes(feature("F4"), model));
  CHECK(takes(feature("F5"), model));
  CHECK(takes(feature("F6"), model));
  CHECK(takes(face("F2.b0", "F3:side(c1)", "O1"), model));
  CHECK(!takes(feature("F2"), model));
  CHECK(!takes(feature("F7"), model));
  CHECK(!takes(face("F2.b0", "F2:end(c1)"), model));
  // What the input keeps of a pick: the feature, picked or through its face.
  CHECK(followedFeature(feature("F3")) == QStringLiteral("F3"));
  CHECK(followedFeature(face("F2.b0", "F3:side(c1)", "O1")) == QStringLiteral("F3"));
}

// The ticket's case: a face whose name points at a feature the design does
// not have is asked of the model, refused, and not offered; no exception
// leaves the check.
void unknownFeatureTests() {
  const FollowModel model = design();
  CHECK(!takes(face("F2.b0", "F40:side(c1)"), model));
  CHECK(!takes(feature("F41"), model));
  CHECK(model.asked() == (QStringList{QStringLiteral("F40"), QStringLiteral("F41")}));
  // Called directly with the uid, as hover asks it.
  bool taken = true;
  try {
    taken = followablePattern(QStringLiteral("F40"), model);
  } catch (const std::exception& e) {
    std::fprintf(stderr, "pattern_follow.cpp: followablePattern threw: %s\n", e.what());
    ++failures;
  }
  CHECK(!taken);
}

// A pattern deleted after the input was filled: the same pick is taken
// before and refused after, without the refusal leaving the check.
void deletedFeatureTests() {
  FollowModel model = design();
  const SelectionItem picked = face("F2.b0", "F4:side(c2)", "O1");
  CHECK(takes(picked, model));
  CHECK(takes(feature("F4"), model));
  model.remove(QStringLiteral("F4"));
  CHECK(!takes(picked, model));
  CHECK(!takes(feature("F4"), model));
}

// No feature to ask for: a face with no maker in its name and an empty pick
// are not taken, and the model is not asked.
void emptyTests() {
  const FollowModel model = design();
  CHECK(!takes(face("F2.b0", "plain"), model));
  CHECK(!takes(SelectionItem{}, model));
  CHECK(!followablePattern(QString(), model));
  CHECK(model.asked().isEmpty());
}

} // namespace

int patternFollowTests() {
  failures = 0;
  takenTests();
  unknownFeatureTests();
  deletedFeatureTests();
  emptyTests();
  return failures;
}
MITCAD_UNIT_TEST(patternFollowTests);
