// SPDX-License-Identifier: MIT
// A body refused as the orientation cube (mitcad#6510, view/CubeBodyChoice.hpp):
// every refusal is an error, and "no faces to draw" is said only of a body
// that was read and has none. A body the design does not list, one without a
// shape, one whose reading throws, one asked for while a job has the model
// and one whose faces give no triangles each have words of their own.
#include "UnitTests.hpp"

#include <cstdio>
#include <functional>
#include <memory>
#include <optional>
#include <stdexcept>
#include <utility>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>

#include "framework/Command.hpp"
#include "framework/ModelBusy.hpp"
#include "view/CubeBody.hpp"
#include "view/CubeBodyChoice.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* message, int line) {
  if (!condition) {
    std::fprintf(stderr, "cube_body_choice.cpp:%d: check failed: %s\n", line, message);
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

using namespace mitcad;

using ShapeRead = std::function<std::shared_ptr<geometry::Shape>()>;

// A design with one body, whose shape is what `read` gives or throws.
class OneBodyModel : public CommandContext {
public:
  explicit OneBodyModel(ShapeRead read) : m_read(std::move(read)) {}

  QJsonValue query(const QJsonObject& query) const override {
    if (query.value(QStringLiteral("query")).toString() != QStringLiteral("bodies")) {
      return QJsonValue();
    }
    return QJsonArray{QJsonObject{{QStringLiteral("uid"), QStringLiteral("F1.b0")},
                                  {QStringLiteral("name"), QStringLiteral("Body1")}}};
  }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return m_read(); }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }

private:
  ShapeRead m_read;
};

// The result of choosing the body, as ViewController::drawCubeBody goes on
// from the body found: drawn when its shape gives triangles.
CubeBodyResult chosen(const ShapeRead& read, const QString& uid = QStringLiteral("F1.b0")) {
  const CubeBodyFound found = findCubeBody(OneBodyModel(read), uid);
  if (found.result != CubeBodyResult::Drawn) {
    return found.result;
  }
  return cubeBodyMesh(found.shape->occt()).empty() ? cubeBodyWithoutTriangles(found.shape->occt())
                                                   : CubeBodyResult::Drawn;
}

void checkRefused(CubeBodyResult result, const char* words, int line) {
  const std::optional<CubeBodyNotice> notice = cubeBodyNotice(result);
  check(notice.has_value(), "a refused choice is told", line);
  if (notice) {
    check(notice->level == NoticeLevel::Error, "a refused choice is told as an error", line);
    if (notice->message != QLatin1String(words)) {
      std::fprintf(stderr, "cube_body_choice.cpp:%d: told \"%s\"\n", line, qUtf8Printable(notice->message));
      ++failures;
    }
  }
}

} // namespace

int cubeBodyChoiceTests() {
  failures = 0;
  const auto box = std::make_shared<geometry::Shape>(BRepPrimAPI_MakeBox(40.0, 20.0, 10.0).Shape());
  const auto edge = std::make_shared<geometry::Shape>(
      BRepBuilderAPI_MakeEdge(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(10.0, 0.0, 0.0)).Shape());

  const CubeBodyResult drawn = chosen([&box] { return box; });
  CHECK(drawn == CubeBodyResult::Drawn, "a box is drawn");
  CHECK(!cubeBodyNotice(drawn), "a drawn body: nothing to tell");

  const CubeBodyResult noFaces = chosen([&edge] { return edge; });
  CHECK(noFaces == CubeBodyResult::NoFaces, "a body of an edge alone has no faces");
  checkRefused(noFaces,
               "The chosen body has no faces to draw, so the orientation cube stays as it is. Choose another body.",
               __LINE__);

  // Not read: the reading threw, no shape, or an empty one.
  constexpr const char* kNotRead = "The chosen body could not be read, so the orientation cube stays as it is. Try "
                                   "again, or choose another body.";
  const CubeBodyResult threw =
      chosen([]() -> std::shared_ptr<geometry::Shape> { throw std::runtime_error("damaged"); });
  CHECK(threw == CubeBodyResult::NotRead, "a body whose reading throws is not read");
  checkRefused(threw, kNotRead, __LINE__);
  const CubeBodyResult missing = chosen([] { return std::shared_ptr<geometry::Shape>(); });
  CHECK(missing == CubeBodyResult::NotRead, "a listed body without a shape is not read");
  checkRefused(missing, kNotRead, __LINE__);
  CHECK(cubeBodyWithoutTriangles(TopoDS_Shape()) == CubeBodyResult::NotRead, "a null shape is not read");

  const CubeBodyResult gone = chosen([&box] { return box; }, QStringLiteral("F2.b0"));
  CHECK(gone == CubeBodyResult::NotInDesign, "a body the design does not list");
  checkRefused(gone,
               "The chosen body is no longer in the design, so the orientation cube stays as it is. Choose another "
               "body.",
               __LINE__);

  // Also what ViewController::chooseCubeBody tells before it opens the dialog (mitcad#6611).
  const CubeBodyResult busy = chosen([]() -> std::shared_ptr<geometry::Shape> { throw ModelBusy(); });
  CHECK(busy == CubeBodyResult::Computing, "a job has the model");
  checkRefused(busy, "The design is still being computed. Choose the body for the orientation cube when it is done.",
               __LINE__);

  // Faces that gave no triangles: not "no faces".
  const CubeBodyResult notDrawn = cubeBodyWithoutTriangles(box->occt());
  CHECK(notDrawn == CubeBodyResult::NotDrawn, "a body with faces is not one without");
  checkRefused(notDrawn,
               "The chosen body could not be drawn, so the orientation cube stays as it is. Choose another body.",
               __LINE__);
  return failures;
}
MITCAD_UNIT_TEST(cubeBodyChoiceTests);
