// SPDX-License-Identifier: MIT
// The edges added between the ones picked round a CAM Boundary
// (cam/CamEdgeFill.hpp): the note says when edges nobody picked close it and
// when they go straight across a bay, with those edges as its places; a
// canceled search leaves the pick alone.
#include "UnitTests.hpp"
#include "cam/CamEdgeFill.hpp"

#include <cstdio>
#include <memory>
#include <stdexcept>

#include <QJsonArray>
#include <QJsonObject>
#include <TopoDS_Shape.hxx>

namespace {

using namespace mitcad;

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_edge_fill.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

const QString kPicks = QStringLiteral("geometry");

// A model that says whether the picks close.
class Closes : public CommandContext {
public:
  bool closed = false;

  QJsonValue query(const QJsonObject&) const override {
    return QJsonObject{{QStringLiteral("edges"), QJsonArray()}, {QStringLiteral("closed"), closed}};
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
};

SelectionItem edge(const QString& name) {
  return SelectionItem{SelectKind::Edge, QStringLiteral("F2.b0"), name, QString(), QString()};
}

struct Boundary {
  Closes model;
  std::shared_ptr<cam::EdgeFill> fill = std::make_shared<cam::EdgeFill>();
  InputDef input;
  CommandState state;

  Boundary() {
    input.id = kPicks;
    cam::fillEdges(input, true, fill);
  }

  // A click that takes `name`, the model answering with `added`.
  void click(const QString& name, const QJsonArray& added, const QJsonArray& across) {
    fill->ask = [added, across](const QJsonObject&) {
      return QJsonObject{{QStringLiteral("edges"), added}, {QStringLiteral("across"), across}};
    };
    state.items(kPicks).append(edge(name));
    input.onPick(edge(name), state, model);
    input.onChange(state, model);
  }
};

void clicks() {
  Boundary b;
  b.click(QStringLiteral("front1"), {}, {});
  InputNote note = cam::boundaryNote(b.state);
  CHECK(note.text == QStringLiteral("The boundary is open."));
  CHECK(note.actions.size() == 1 && note.notice.isEmpty() && note.hover.isEmpty());

  // Straight across the bay: said while it is open too.
  const QJsonArray mouth{QStringLiteral("down"), QStringLiteral("mouth"), QStringLiteral("up")};
  b.click(QStringLiteral("front2"), mouth, mouth);
  CHECK(b.state.items(kPicks).size() == 5);
  note = cam::boundaryNote(b.state);
  CHECK(note.actions.size() == 1);
  CHECK(note.notice.startsWith(QStringLiteral("The way leads down a wall and straight across on 3 added edge")));
  CHECK(note.noticeLevel == NoticeLevel::Warning);
  CHECK(note.hover.size() == 3 && note.hover.contains(edge(QStringLiteral("mouth"))));

  // The pick taken out takes them out, and the warning with them.
  b.state.items(kPicks).removeOne(edge(QStringLiteral("front2")));
  b.input.onChange(b.state, b.model);
  CHECK(b.state.items(kPicks).size() == 1);
  CHECK(cam::boundaryNote(b.state).notice.isEmpty());

  // Closed by an ordinary corner: said, no warning.
  b.model.closed = true;
  b.click(QStringLiteral("side"), {QStringLiteral("corner")}, {});
  note = cam::boundaryNote(b.state);
  CHECK(note.text == QStringLiteral("The boundary closes by 1 edge(s) that you did not pick."));
  CHECK(note.actions.isEmpty() && note.notice.isEmpty());
  CHECK(note.hover == Selection{edge(QStringLiteral("corner"))});
}

void toOrder() {
  Boundary b;
  b.click(QStringLiteral("front1"), {}, {});
  b.fill->ask = [](const QJsonObject& query) {
    CHECK(query.value(QStringLiteral("picked")).toArray() == QJsonArray{QStringLiteral("front1")});
    return QJsonObject{{QStringLiteral("edges"), QJsonArray{QStringLiteral("a"), QStringLiteral("b")}},
                       {QStringLiteral("across"), QJsonArray{QStringLiteral("b")}}};
  };
  const Selection found = cam::closingEdges(b.state, *b.fill);
  CHECK(found.size() == 2);
  b.state.items(kPicks).append(found);
  b.model.closed = true;
  b.input.onChange(b.state, b.model);
  const InputNote note = cam::boundaryNote(b.state);
  CHECK(note.text == QStringLiteral("The boundary closes by 2 edge(s) that you did not pick."));
  CHECK(note.hover == Selection{edge(QStringLiteral("b"))});
  CHECK(b.fill->added.isEmpty() && b.fill->across.isEmpty());

  // All of them picked by hand, and nothing to say.
  Boundary own;
  own.model.closed = true;
  own.click(QStringLiteral("front1"), {}, {});
  CHECK(cam::boundaryNote(own.state).isEmpty());
}

void canceled() {
  Boundary b;
  b.click(QStringLiteral("front1"), {}, {});
  b.fill->ask = [](const QJsonObject&) -> QJsonObject { throw std::runtime_error("canceled"); };
  b.state.items(kPicks).append(edge(QStringLiteral("front2")));
  b.input.onPick(edge(QStringLiteral("front2")), b.state, b.model);
  b.input.onChange(b.state, b.model);
  CHECK(b.state.items(kPicks).size() == 2);
}

} // namespace

int camEdgeFillTests() {
  clicks();
  toOrder();
  canceled();
  return failures;
}
MITCAD_UNIT_TEST(camEdgeFillTests);
