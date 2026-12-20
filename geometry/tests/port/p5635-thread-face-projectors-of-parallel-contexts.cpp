// SPDX-License-Identifier: MIT
// Port patch 5635: the point-on-surface projectors of a boolean's threads.
// A projector of a B-spline face (GeomAPI_ProjectPointOnSurf, through
// Extrema_GenExtPS) samples the face on a grid and, for each point it
// projects, computes the distances to every node, edge and cell of the grid.
// It kept four arrays of the grid's size for them; on a modelled thread's
// face, whose U range has hundreds of knot spans (a grid of 1001 x 44), that
// is about 11 MB a projector. A boolean operation's parallel steps give each
// thread a context of its own (IntTools_Context), and each context built its
// own projector of every face it met: the exact cut of two bodies with
// modelled threads peaked at 0.52 GB on one thread and 3.8 GB on twenty
// (mitcad#5583, mitcad#5635). With the patch a projector keeps only the
// grid's nodes and works through the grid row by row, and the threads'
// contexts share the grid of a face, built once: a thread that asks for a
// face's grid while another builds it waits for it (mitcad#5698; before,
// each thread that met the face at the same time built and kept its own).
//
// The faces: six bands of a modelled thread, each a helicoidal B-spline
// surface of 20 turns with 20 poles a turn (cubic along the helix, 400 knot
// spans; linear across it). The parallel run: BOPTools_Parallel, as the
// boolean's steps run, with 48 tasks that each project three points onto
// every band through their thread's context.

#include <atomic>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BOPTools_Parallel.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Extrema_GenExtPS.hxx>
#include <GeomAPI_ProjectPointOnSurf.hxx>
#include <Geom_BSplineSurface.hxx>
#include <IntTools_Context.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_DynamicArray.hxx>
#include <OSD_MemInfo.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr int kBands = 6;
constexpr int kTasks = 48;
constexpr int kPointsPerBand = 3;
// The offsets of the projected points from the band along its normal (mm).
constexpr double kOffsets[kPointsPerBand] = {0.0, 1e-4, 0.2};

// Band `index` of a modelled thread, turned 0.4 rad about the axis per index.
TopoDS_Face thread_band(const int index) {
  const int nb_u = 403;
  const double pi = std::acos(-1.0);
  NCollection_Array2<gp_Pnt> poles(1, nb_u, 1, 2);
  for (int i = 1; i <= nb_u; ++i) {
    const double t = (i - 1) * 2.0 * pi / 20.0 + 0.4 * index;
    for (int j = 1; j <= 2; ++j) {
      const double r = 3.0 + 0.5 * (j - 1) + 0.01 * index;
      poles(i, j) = gp_Pnt(r * std::cos(t), r * std::sin(t), t / (2.0 * pi) + 0.3 * (j - 1));
    }
  }
  NCollection_Array1<double> u_knots(1, nb_u - 2);
  NCollection_Array1<int> u_mults(1, nb_u - 2);
  for (int k = 1; k <= nb_u - 2; ++k) {
    u_knots(k) = k - 1;
    u_mults(k) = 1;
  }
  u_mults(1) = 4;
  u_mults(nb_u - 2) = 4;
  NCollection_Array1<double> v_knots(1, 2);
  NCollection_Array1<int> v_mults(1, 2);
  v_knots(1) = 0.0;
  v_knots(2) = 1.0;
  v_mults(1) = 2;
  v_mults(2) = 2;
  const occ::handle<Geom_BSplineSurface> surface =
      new Geom_BSplineSurface(poles, u_knots, v_knots, u_mults, v_mults, 3, 1);
  return BRepBuilderAPI_MakeFace(surface, 1e-7).Face();
}

// Point `k` (of kPointsPerBand) projected onto band `band` by task `task`:
// a point of the band offset along its normal by kOffsets[k].
gp_Pnt projected_point(const TopoDS_Face& face, const int task, const int k) {
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  const double u = u1 + (u2 - u1) * (task + 0.37) / kTasks;
  const double v = v1 + (v2 - v1) * (0.2 + 0.3 * k);
  gp_Pnt point;
  gp_Vec du, dv;
  BRep_Tool::Surface(face)->D1(u, v, point, du, dv);
  const gp_Vec normal = du.Crossed(dv).Normalized();
  return point.Translated(kOffsets[k] * normal);
}

struct Projection {
  bool done = false;
  double distance = 0.0;
  double u = 0.0;
  double v = 0.0;
};

Projection projection_of(GeomAPI_ProjectPointOnSurf& projector, const gp_Pnt& point) {
  Projection result;
  projector.Perform(point);
  result.done = projector.IsDone();
  if (result.done) {
    result.distance = projector.LowerDistance();
    projector.LowerDistanceParameters(result.u, result.v);
  }
  return result;
}

// The working set of the process (bytes).
std::size_t working_set() {
  OSD_MemInfo info(false);
  info.SetActive(false);
  info.SetActive(OSD_MemInfo::MemWorkingSet, true);
  info.Update();
  return info.Value(OSD_MemInfo::MemWorkingSet);
}

std::atomic<std::size_t>& largest_working_set() {
  static std::atomic<std::size_t> largest(0);
  return largest;
}

// A task of the parallel run: projects its points onto every band through
// its thread's context, then notes the process's working set.
class ProjectionTask {
public:
  ProjectionTask() = default;
  ProjectionTask(const std::vector<TopoDS_Face>* bands, const int task) : bands_(bands), task_(task) {}

  void SetContext(const occ::handle<IntTools_Context>& context) { context_ = context; }

  void Perform() {
    for (int band = 0; band < kBands; ++band) {
      const TopoDS_Face& face = (*bands_)[static_cast<std::size_t>(band)];
      GeomAPI_ProjectPointOnSurf& projector = context_->ProjPS(face);
      for (int k = 0; k < kPointsPerBand; ++k) {
        results_[band][k] = projection_of(projector, projected_point(face, task_, k));
      }
      grids_[band] = projector.SampleGrid().get();
    }
    const std::size_t now = working_set();
    std::size_t seen = largest_working_set().load();
    while (now > seen && !largest_working_set().compare_exchange_weak(seen, now)) {
    }
  }

  const Projection& result(const int band, const int k) const { return results_[band][k]; }

  // The sample grid the thread's projector of the band projected with.
  const Extrema_GenExtPSGrid* grid(const int band) const { return grids_[band]; }

private:
  const std::vector<TopoDS_Face>* bands_ = nullptr;
  int task_ = 0;
  occ::handle<IntTools_Context> context_;
  Projection results_[kBands][kPointsPerBand];
  const Extrema_GenExtPSGrid* grids_[kBands] = {};
};

std::vector<TopoDS_Face> thread_bands() {
  std::vector<TopoDS_Face> bands;
  for (int band = 0; band < kBands; ++band) {
    bands.push_back(thread_band(band));
  }
  return bands;
}

// Sets up a projector of its own, as IntTools_Context::ProjPS makes one.
void init_own_projector(GeomAPI_ProjectPointOnSurf& projector, const TopoDS_Face& face) {
  double u1 = 0.0, u2 = 0.0, v1 = 0.0, v2 = 0.0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  projector.Init(BRep_Tool::Surface(face), u1, u2, v1, v2, 1.e-12);
  projector.SetExtremaFlag(Extrema_ExtFlag_MIN);
}

// A projector of its own: the points of a band's normal land on its foot, at
// the offset's distance, by the minimum alone and by both extrema.
void test_projections_onto_a_thread_band() {
  const TopoDS_Face face = thread_band(0);
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return;
  }
  GeomAPI_ProjectPointOnSurf minimum;
  init_own_projector(minimum, face);
  GeomAPI_ProjectPointOnSurf both;
  init_own_projector(both, face);
  both.SetExtremaFlag(Extrema_ExtFlag_MINMAX);
  for (int task = 0; task < kTasks; task += 7) {
    for (int k = 0; k < kPointsPerBand; ++k) {
      const gp_Pnt point = projected_point(face, task, k);
      const Projection by_minimum = projection_of(minimum, point);
      const Projection by_both = projection_of(both, point);
      CHECK(by_minimum.done);
      CHECK(by_both.done);
      if (!by_minimum.done || !by_both.done) {
        continue;
      }
      CHECK(std::abs(by_minimum.distance - kOffsets[k]) < 1e-6);
      CHECK(std::abs(by_both.distance - by_minimum.distance) < 1e-9);
      const gp_Pnt foot = BRep_Tool::Surface(face)->Value(by_minimum.u, by_minimum.v);
      CHECK(std::abs(foot.Distance(point) - kOffsets[k]) < 1e-6);
    }
  }
}

// The parallel run: every task's projections are those of projectors of
// their own, every thread projects onto a band with the band's one grid, and
// the threads' contexts take little more memory than one set of the bands'
// grids (with a projector of its own per thread and band, as before the
// patch, about 11 MB each: at least 66 MB even on one thread).
void test_parallel_contexts_share_the_bands_grids() {
  const std::vector<TopoDS_Face> bands = thread_bands();
  for (const TopoDS_Face& face : bands) {
    CHECK(!face.IsNull());
    if (face.IsNull()) {
      return;
    }
  }
  // The projections of projectors of their own, one band after another.
  std::vector<std::vector<Projection>> expected(static_cast<std::size_t>(kBands));
  for (int band = 0; band < kBands; ++band) {
    const TopoDS_Face& face = bands[static_cast<std::size_t>(band)];
    GeomAPI_ProjectPointOnSurf projector;
    init_own_projector(projector, face);
    for (int task = 0; task < kTasks; ++task) {
      for (int k = 0; k < kPointsPerBand; ++k) {
        expected[static_cast<std::size_t>(band)].push_back(
            projection_of(projector, projected_point(face, task, k)));
      }
    }
  }

  NCollection_DynamicArray<ProjectionTask> tasks;
  for (int task = 0; task < kTasks; ++task) {
    tasks.Appended() = ProjectionTask(&bands, task);
  }
  occ::handle<IntTools_Context> context = new IntTools_Context();
  const std::size_t before = working_set();
  largest_working_set().store(before);
  BOPTools_Parallel::Perform(true, tasks, context);
  const double grown_mb = static_cast<double>(largest_working_set().load() - before) / (1024.0 * 1024.0);
  std::printf("the parallel contexts' working set grew by %.1f MB\n", grown_mb);
  CHECK(grown_mb < 30.0);

  // Every thread's projector of a band projected with the one grid of the
  // band: the threads meet the bands at the same time, and a thread that
  // asks for a grid being built waits for it instead of building and keeping
  // its own (mitcad#5698: the working set grew with the cores, 32 to 88 MB).
  for (int band = 0; band < kBands; ++band) {
    const Extrema_GenExtPSGrid* first = tasks.Value(0).grid(band);
    CHECK(first != nullptr);
    int others = 0;
    for (int task = 1; task < kTasks; ++task) {
      if (tasks.Value(task).grid(band) != first) {
        ++others;
      }
    }
    if (others != 0) {
      std::printf("band %d: %d of %d tasks projected with a grid of their own\n", band, others, kTasks);
    }
    CHECK(others == 0);
  }

  for (int task = 0; task < kTasks; ++task) {
    for (int band = 0; band < kBands; ++band) {
      for (int k = 0; k < kPointsPerBand; ++k) {
        const Projection& got = tasks.Value(task).result(band, k);
        const Projection& want =
            expected[static_cast<std::size_t>(band)][static_cast<std::size_t>(task * kPointsPerBand + k)];
        CHECK(got.done == want.done);
        CHECK(std::abs(got.distance - want.distance) < 1e-12);
        CHECK(std::abs(got.u - want.u) < 1e-12);
        CHECK(std::abs(got.v - want.v) < 1e-12);
      }
    }
  }
}

} // namespace

MITCAD_PORT_TEST("5635", test_parallel_contexts_share_the_bands_grids);
MITCAD_PORT_TEST("5635", test_projections_onto_a_thread_band);
