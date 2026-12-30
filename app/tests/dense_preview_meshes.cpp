// SPDX-License-Identifier: MIT
// A preview of a body with thousands of faces is meshed once (mitcad#6402):
// previewTier gives the final tier where stand-ins would be copies of so
// many faces, so nothing is left for the preview's refinement to mesh and
// the view to draw again, and OK's meshing finds the body ready. A small
// body keeps its stand-in and refinement, and faces that are meshed already,
// or that the body shown gives, do not count. A cancel that abandons a face
// leaves the body to be meshed to the end by the next job.
#include <atomic>
#include <chrono>
#include <cstdio>
#include <memory>
#include <thread>
#include <utility>

#include <QCoreApplication>
#include <QString>
#include <QtLogging>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepMesh_DelabellaMeshAlgoFactory.hxx>
#include <BRepMesh_MeshAlgoFactory.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <IMeshTools_MeshAlgo.hxx>
#include <IMeshTools_MeshAlgoFactory.hxx>
#include <Message_ProgressRange.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "bundled_test.hpp"
#include "framework/DisplayMeshes.hpp"
#include "framework/ModelWorker.hpp"
#include "mitcad/geometry/shape.hpp"
#include "mitcad/io/mesh.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "dense_preview_meshes.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// `count` boxes apart in one shape, each with faces of its own: the first
// one's faces placed, so that a shape of thousands of faces is made at once.
std::shared_ptr<mitcad::geometry::Shape> boxes(int count) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(1.0, 1.0, 1.0).Shape();
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  for (int i = 0; i < count; ++i) {
    gp_Trsf at;
    at.SetTranslation(gp_Vec(2.0 * i, 0.0, 0.0));
    builder.Add(compound, box.Located(TopLoc_Location(at)));
  }
  return std::make_shared<mitcad::geometry::Shape>(compound);
}

void denseBodyMeshedOnce() {
  const auto body = boxes(static_cast<int>(mitcad::kNoStandInFaces / 6 + 1));
  const mitcad::DisplayShapes shapes{body};
  const mitcad::DisplayTier tier = mitcad::previewTier(mitcad::DisplayTier::Interactive, shapes);
  CHECK(tier == mitcad::DisplayTier::Final);
  mitcad::ModelJob job;
  const mitcad::DisplayMeshing preview =
      mitcad::meshForDisplay(shapes, job, tier, {}, mitcad::DisplayUse::DensePreview);
  CHECK(preview.bodies == 1);
  CHECK(preview.standIns.empty());
  CHECK(preview.faceSeconds == 5.0); // as a stand-in's, not the final tier's 60
  CHECK(mitcad::displayShape(body) == body);
  // Nothing for the refinement, nor for the command that commits it.
  CHECK(mitcad::refinableShapes({mitcad::displayShape(body)}).empty());
  const mitcad::DisplayMeshing commit = mitcad::meshForDisplay(shapes, job, mitcad::DisplayTier::Final);
  CHECK(commit.bodies == 0);
  CHECK(commit.ready == 1);
  // Meshed now: the next preview that draws it again has nothing to mesh.
  CHECK(mitcad::previewTier(mitcad::DisplayTier::Interactive, shapes) == mitcad::DisplayTier::Interactive);
}

void smallBodyKeepsItsStandIn() {
  const auto body = boxes(1);
  const mitcad::DisplayShapes shapes{body};
  const mitcad::DisplayTier tier = mitcad::previewTier(mitcad::DisplayTier::Interactive, shapes);
  CHECK(tier == mitcad::DisplayTier::Interactive);
  CHECK(mitcad::previewTier(mitcad::DisplayTier::Final, shapes) == mitcad::DisplayTier::Final);
  mitcad::ModelJob job;
  const mitcad::DisplayMeshing preview = mitcad::meshForDisplay(shapes, job, tier);
  CHECK(preview.standIns.size() == 1);
  CHECK(mitcad::refinableShapes({mitcad::displayShape(body)}).size() == 1);
}

// `count` boxes apart, each with surfaces of its own, and `more` added to a
// copy of `base` that keeps its surfaces and curves, as a boolean's result
// keeps the faces it left as they were.
TopoDS_Compound separateBoxes(int count) {
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  for (int i = 0; i < count; ++i) {
    builder.Add(compound, BRepPrimAPI_MakeBox(gp_Pnt(2.0 * i, 0.0, 0.0), 1.0, 1.0, 1.0).Shape());
  }
  return compound;
}

std::shared_ptr<mitcad::geometry::Shape> withMore(const TopoDS_Shape& base, int more) {
  TopoDS_Compound compound;
  BRep_Builder builder;
  builder.MakeCompound(compound);
  builder.Add(compound, BRepBuilderAPI_Copy(base, false, false).Shape());
  for (int i = 0; i < more; ++i) {
    builder.Add(compound, BRepPrimAPI_MakeBox(gp_Pnt(2.0 * i, 5.0, 0.0), 1.0, 1.0, 1.0).Shape());
  }
  return std::make_shared<mitcad::geometry::Shape>(compound);
}

// A small change of a body of thousands of faces: its stand-in takes the
// others from the body shown, so it stays in the interactive tier; a change
// that makes thousands goes to the final one.
void donatedFacesDoNotCount() {
  constexpr int kBoxes = static_cast<int>(mitcad::kNoStandInFaces / 6 + 1);
  const auto shown = std::make_shared<mitcad::geometry::Shape>(separateBoxes(kBoxes));
  mitcad::ModelJob job;
  CHECK(mitcad::meshForDisplay({shown}, job, mitcad::DisplayTier::Final).bodies == 1);
  const auto edited = withMore(shown->occt(), 1);
  CHECK(mitcad::io::reusable_faces(edited->occt(), {shown->occt()}) == static_cast<std::size_t>(6 * kBoxes));
  CHECK(!mitcad::io::has_triangulation(edited->occt()));
  CHECK(mitcad::previewTier(mitcad::DisplayTier::Interactive, {edited}) == mitcad::DisplayTier::Final);
  CHECK(mitcad::previewTier(mitcad::DisplayTier::Interactive, {edited}, {shown}) ==
        mitcad::DisplayTier::Interactive);
  CHECK(mitcad::previewTier(mitcad::DisplayTier::Interactive, {withMore(shown->occt(), kBoxes)}, {shown}) ==
        mitcad::DisplayTier::Final);
  // A donor no job meshed to the end gives none.
  const auto unmeshed = std::make_shared<mitcad::geometry::Shape>(separateBoxes(kBoxes));
  CHECK(mitcad::previewTier(mitcad::DisplayTier::Interactive, {withMore(unmeshed->occt(), 1)}, {unmeshed}) ==
        mitcad::DisplayTier::Final);
}

// A cylinder's face that does not end until released, the other faces as
// OCCT meshes them (io::use_face_algorithms_for_tests, as in
// preview_meshing.cpp).
struct Endless {
  std::atomic<bool> entered{false};
  std::atomic<bool> release{false};
  std::atomic<int> others{0};
};

class EndlessFace : public IMeshTools_MeshAlgo {
public:
  EndlessFace(Endless& state, occ::handle<IMeshTools_MeshAlgo> inner, bool endless)
      : m_state(state), m_inner(std::move(inner)), m_endless(endless) {}

  void Perform(const IMeshData::IFaceHandle& face, const IMeshTools_Parameters& parameters,
               const Message_ProgressRange& range) override {
    if (m_endless) {
      m_state.entered = true;
      while (!m_state.release) {
        std::this_thread::sleep_for(std::chrono::milliseconds(5));
      }
      m_inner->Perform(face, parameters, Message_ProgressRange());
      return;
    }
    m_inner->Perform(face, parameters, range);
    ++m_state.others;
  }

private:
  Endless& m_state;
  occ::handle<IMeshTools_MeshAlgo> m_inner;
  bool m_endless;
};

class EndlessCylinders : public IMeshTools_MeshAlgoFactory {
public:
  EndlessCylinders(Endless& state, occ::handle<IMeshTools_MeshAlgoFactory> inner)
      : m_state(state), m_inner(std::move(inner)) {}

  occ::handle<IMeshTools_MeshAlgo> GetAlgo(const GeomAbs_SurfaceType type,
                                           const IMeshTools_Parameters& parameters) const override {
    return new EndlessFace(m_state, m_inner->GetAlgo(type, parameters), type == GeomAbs_Cylinder);
  }

private:
  Endless& m_state;
  occ::handle<IMeshTools_MeshAlgoFactory> m_inner;
};

// The model gives a preview's body again for the same value and at OK: one a
// cancel left with a face missing is not taken for meshed then, but drawn
// through a stand-in with the faces it has until a job meshes that face.
void cancelledBodyIsMeshedLater() {
  Endless state;
  mitcad::io::use_face_algorithms_for_tests(new EndlessCylinders(state, new BRepMesh_MeshAlgoFactory()));
  mitcad::io::use_fast_plane_algorithms_for_tests(
      new EndlessCylinders(state, new BRepMesh_DelabellaMeshAlgoFactory()));
  const auto body = std::make_shared<mitcad::geometry::Shape>(BRepPrimAPI_MakeCylinder(10.0, 30.0).Shape());
  mitcad::ModelJob job;
  std::thread cancel([&state, &job] {
    for (int i = 0; i < 6000 && !(state.entered && state.others >= 2); ++i) {
      std::this_thread::sleep_for(std::chrono::milliseconds(5));
    }
    job.control().cancel();
  });
  const mitcad::DisplayMeshing cancelled =
      mitcad::meshForDisplay({body}, job, mitcad::DisplayTier::Final, {}, mitcad::DisplayUse::DensePreview);
  cancel.join();
  mitcad::io::use_face_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
  mitcad::io::use_fast_plane_algorithms_for_tests(occ::handle<IMeshTools_MeshAlgoFactory>());
  CHECK(cancelled.report.abandoned == 1);
  CHECK(cancelled.incomplete == 1);
  CHECK(!body->display_meshed());
  CHECK(cancelled.standIns.size() == 1);
  const std::shared_ptr<mitcad::geometry::Shape> drawn = mitcad::displayShape(body);
  CHECK(drawn != body && drawn->display_meshed() && drawn->display_interactive());
  const std::size_t planes = mitcad::io::mesh_stats(body->occt()).triangles;
  CHECK(planes > 0);
  CHECK(mitcad::io::mesh_stats(drawn->occt()).triangles == planes);

  // The abandoned face ends, discarded, before its state goes.
  state.release = true;
  for (int i = 0; i < 2000 && mitcad::io::abandoned_faces() > 0; ++i) {
    std::this_thread::sleep_for(std::chrono::milliseconds(5));
  }
  CHECK(mitcad::io::abandoned_faces() == 0);

  // OK, or the refinement: every face.
  mitcad::ModelJob again;
  const mitcad::DisplayMeshing commit = mitcad::meshForDisplay({body}, again, mitcad::DisplayTier::Final);
  CHECK(commit.bodies == 1 && commit.incomplete == 0);
  CHECK(body->display_meshed());
  CHECK(mitcad::io::has_triangulation(body->occt()));
  CHECK(mitcad::displayShape(body) == body);
}

QString logged; // the last warning

// A face given up is logged with the time it had.
void overdueSaysItsLimit() {
  const QtMessageHandler before =
      qInstallMessageHandler([](QtMsgType type, const QMessageLogContext&, const QString& message) {
        if (type == QtWarningMsg) {
          logged = message;
        }
      });
  mitcad::DisplayMeshing meshing;
  meshing.report.overdue = 1;
  mitcad::logDisplayMeshing(meshing, QStringLiteral("body"));
  CHECK(logged.contains(QStringLiteral("given up after 60 s each (final tier)")));
  meshing.faceSeconds = 5.0;
  mitcad::logDisplayMeshing(meshing, QStringLiteral("body"));
  CHECK(logged.contains(QStringLiteral("given up after 5 s each (final tier)")));
  qInstallMessageHandler(before);
}

} // namespace

MITCAD_BUNDLED_TEST_ARGS(dense_preview_meshes) {
  QCoreApplication app(argc, argv);
  denseBodyMeshedOnce();
  smallBodyKeepsItsStandIn();
  donatedFacesDoNotCount();
  cancelledBodyIsMeshedLater();
  overdueSaysItsLimit();
  if (failures > 0) {
    std::fprintf(stderr, "%d check(s) failed\n", failures);
    return 1;
  }
  std::printf("dense preview meshes: all checks passed\n");
  return 0;
}
