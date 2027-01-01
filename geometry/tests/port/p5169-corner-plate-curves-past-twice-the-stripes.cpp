// SPDX-License-Identifier: MIT
// Port patch 5169: ChFi3d_Builder::PerformMoreThreeCorner keeps the corner
// plate's curves (their order, their curve in the data structure, their face
// index) in arrays that grow with the curves, not arrays twice as long as
// the stripes at the vertex (mitcad#5169).
//
// The body: the reported plate with four letter pockets, the STEP file in
// cloud-1994/ under MITCAD_MITCAD_REPORTED (the only one there; the test is
// skipped without it): 16 thick, the pockets 15 deep from z = 16, their
// walls one face per cubic Bezier piece of the drawing. Three outlines close
// 1e-5 to 2.3e-5 mm short of their starts, so each of those pockets has a
// wall strip that narrow across its rim. The second letter's (U-shaped)
// whole top rim, its 15 edges at z = 16 within its box (x -29.6 to 5.6,
// y -24.3 to 22.9), is rounded with 0.4 and with 1 by OCCT's fillet alone.
//
// Without the patch a corner there counted more curves (the edges
// projected across the faces between its stripes) than those arrays held
// and wrote past them: the heap broke and the process aborted (in the OCCT
// lab DRAW ended with 134; in MitCad `free(): invalid next size`). With it
// the rounding fails as a failure (the strip stays across the rim; MitCad's
// dressups take such strips out before they round) and the test goes on. Checks: each rounding
// either fails or gives a valid shape, and the process lives.

#include <cctype>
#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <filesystem>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <ChFi3d_FilBuilder.hxx>
#include <ChFiDS_Spine.hxx>
#include <ChFiDS_Stripe.hxx>
#include <ChFiDS_SurfData.hxx>
#include <GCPnts_AbscissaPoint.hxx>
#include <IFSelect_ReturnStatus.hxx>
#include <NCollection_List.hxx>
#include <STEPControl_Reader.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The reported STEP file, or an empty path (the reason printed).
std::filesystem::path reported_step() {
#ifdef _MSC_VER
  char* value = nullptr;
  std::size_t length = 0;
  std::string text;
  if (_dupenv_s(&value, &length, "MITCAD_MITCAD_REPORTED") == 0 && value != nullptr) {
    text = value;
    std::free(value);
  }
#else
  const char* value = std::getenv("MITCAD_MITCAD_REPORTED");
  const std::string text = value != nullptr ? std::string(value) : std::string();
#endif
  if (text.empty()) {
    port::skipped("MITCAD_MITCAD_REPORTED is not set");
    return {};
  }
  const std::filesystem::path folder = std::filesystem::path(text) / "cloud-1994";
  std::filesystem::path step;
  if (std::filesystem::is_directory(folder)) {
    for (const auto& entry : std::filesystem::directory_iterator(folder)) {
      std::string extension = entry.path().extension().string();
      for (char& c : extension) {
        c = static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
      }
      if (extension == ".step" || extension == ".stp") {
        step = entry.path();
      }
    }
  }
  if (step.empty()) {
    port::skipped("no STEP file in MITCAD_MITCAD_REPORTED/cloud-1994");
  }
  return step;
}

// For a rounding that is not valid: how the rim's short edges lie to the edges beside
// them, and what the corners left of each blend of one piece (a contact that runs
// backwards has a minus).
class Blends : public ChFi3d_FilBuilder {
public:
  explicit Blends(const TopoDS_Shape& body) : ChFi3d_FilBuilder(body) {}
  void print() {
    for (NCollection_List<occ::handle<ChFiDS_Stripe>>::Iterator it(myListStripe); it.More(); it.Next()) {
      const occ::handle<ChFiDS_Stripe>& stripe = it.Value();
      if (stripe->SetOfSurfData().IsNull()) {
        continue;
      }
      const int pieces = stripe->SetOfSurfData()->Length();
      std::printf("  a blend of %d pieces, its ends %d and %d", pieces, static_cast<int>(stripe->Spine()->FirstStatus()),
                  static_cast<int>(stripe->Spine()->LastStatus()));
      for (int i = 1; i <= pieces; ++i) {
        const occ::handle<ChFiDS_SurfData>& piece = stripe->SetOfSurfData()->Value(i);
        for (int side = 1; side <= 2; ++side) {
          const ChFiDS_FaceInterference& contact = piece->Interference(side);
          const double long_by = piece->Vertex(true, side).Point().Distance(piece->Vertex(false, side).Point());
          const bool   back    = contact.LastParameter() < contact.FirstParameter();
          if (pieces == 1 || back || long_by < 1e-3) {
            std::printf("; piece %d contact %d: %s%.3g", i, side, back ? "-" : "", long_by);
          }
        }
      }
      std::printf("\n");
    }
  }
};

void print_what_is_short(const TopoDS_Shape& body, const std::vector<TopoDS_Edge>& rim, double radius) {
  for (const TopoDS_Edge& edge : rim) {
    const BRepAdaptor_Curve curve(edge);
    const double            length = GCPnts_AbscissaPoint::Length(curve);
    if (length > 0.01) {
      continue;
    }
    gp_Pnt at, there;
    gp_Vec along, beside;
    curve.D1(curve.FirstParameter(), at, along);
    std::printf("  an edge %.3g long", length);
    for (const TopoDS_Edge& other : rim) {
      const BRepAdaptor_Curve next(other);
      for (const double w : {next.FirstParameter(), next.LastParameter()}) {
        next.D1(w, there, beside);
        if (!other.IsSame(edge) && there.Distance(at) < 0.01) {
          std::printf(", %.2f degrees to an edge %.3g long", along.Angle(beside) * 180.0 / test::kPi,
                      GCPnts_AbscissaPoint::Length(next));
        }
      }
    }
    std::printf("\n");
  }
  Blends blends(body);
  for (const TopoDS_Edge& edge : rim) {
    blends.Add(edge);
    blends.SetRadius(radius, blends.Contains(edge), edge);
  }
  blends.Compute();
  blends.print();
}

void test_letter_pocket_rim_rounded_without_writing_past_the_corner_arrays() {
  const std::filesystem::path step = reported_step();
  if (step.empty()) {
    return;
  }
  STEPControl_Reader reader;
  CHECK(reader.ReadFile(step.string().c_str()) == IFSelect_RetDone);
  reader.TransferRoots();
  const TopoDS_Shape body = reader.OneShape();
  CHECK(port::valid(body));
  CHECK(port::count_of(body, TopAbs_SOLID) == 1);
  const std::vector<TopoDS_Edge> rim = port::edges_where(body, [](const gp_Pnt& p) {
    return std::abs(p.Z() - 16.0) < 1e-4 && p.X() > -29.6 && p.X() < 5.6 && p.Y() > -24.3 && p.Y() < 22.9;
  });
  std::printf("the second letter's rim: %zu edges\n", rim.size());
  CHECK(rim.size() == 15);
  for (const double r : {0.4, 1.0}) {
    const TopoDS_Shape made = port::rounded(body, rim, r);
    std::printf("rounded with %.1f: %s\n", r, made.IsNull() ? "failed" : port::valid(made) ? "valid" : "invalid");
    if (!made.IsNull() && !port::valid(made)) {
      print_what_is_short(body, rim, r);
    }
    CHECK(made.IsNull() || port::valid(made));
  }
}

} // namespace

MITCAD_PORT_TEST("5169", test_letter_pocket_rim_rounded_without_writing_past_the_corner_arrays);
