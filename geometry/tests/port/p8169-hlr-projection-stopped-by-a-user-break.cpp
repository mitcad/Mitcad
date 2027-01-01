// SPDX-License-Identifier: MIT
// Port patch 8169: the hidden-line projection (HLRBRep_Algo) and the
// polygonal one (HLRBRep_PolyAlgo, HLRBRep_PolyHLRToShape) stop at a user
// break of the scope named for their thread (Message_ThreadUserBreak;
// mitcad#8169). Neither takes a progress range, and neither asked anything: a
// view nobody waited for any longer was projected to its end.
//
// The body: a chain of tori leaning to the view, each behind the next, so that
// outlines are walked, edges crossed and pieces hidden.
//
// The questions are counted, not the seconds: a projection left to run asks
// all along and draws what it draws with no scope named; one broken at a
// question early, in the middle or late asks only a few more, as its loops
// close.

#include <algorithm>
#include <cstdio>
#include <mutex>

#include <BRepBuilderAPI_Copy.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRepPrimAPI_MakeTorus.hxx>
#include <BRep_Builder.hxx>
#include <HLRAlgo_Projector.hxx>
#include <HLRBRep_Algo.hxx>
#include <HLRBRep_HLRToShape.hxx>
#include <HLRBRep_PolyAlgo.hxx>
#include <HLRBRep_PolyHLRToShape.hxx>
#include <Message_ProgressIndicator.hxx>
#include <Message_ProgressScope.hxx>
#include <Message_ThreadUserBreak.hxx>
#include <TopoDS_Compound.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

// Counts the questions and answers yes from the one numbered `at` on (never
// for 0); asked from the hiding's worker threads too.
class BreakAt final : public Message_ProgressIndicator {
public:
  explicit BreakAt(long long at) : m_at(at) {}

  bool UserBreak() override {
    const std::lock_guard<std::mutex> lock(m_mutex);
    ++m_asked;
    return m_at > 0 && m_asked >= m_at;
  }
  void Show(const Message_ProgressScope&, const bool) override {}

  long long asked() const { return m_asked; }

private:
  long long m_at;
  std::mutex m_mutex;
  long long m_asked = 0;
};

constexpr int kTori = 3;

TopoDS_Compound chain() {
  BRep_Builder builder;
  TopoDS_Compound all;
  builder.MakeCompound(all);
  for (int k = 0; k < kTori; ++k) {
    const gp_Ax2 at(gp_Pnt(6.0 * k, 0.5 * k, 0.0), gp_Dir(1.0, 0.2, k % 2 == 0 ? 0.3 : -0.4));
    builder.Add(all, BRepPrimAPI_MakeTorus(at, 12.0, 2.0).Shape());
  }
  return all;
}

HLRAlgo_Projector projector() { return HLRAlgo_Projector(gp_Ax2(gp_Pnt(), gp_Dir(1.0, 1.0, 1.0))); }

struct Drawn {
  int seen = 0;
  int hidden = 0;
  bool operator==(const Drawn& other) const { return seen == other.seen && hidden == other.hidden; }
};

int edges_of(const TopoDS_Shape& shape) { return shape.IsNull() ? 0 : port::count_of(shape, TopAbs_EDGE); }

// The questions asked before the exact algorithm began to hide.
const BreakAt* s_asking = nullptr;
long long s_before_hiding = 0;

// The exact projection; what it draws is read only where nothing broke it.
Drawn exact(const TopoDS_Shape& body) {
  const occ::handle<HLRBRep_Algo> algo = new HLRBRep_Algo();
  algo->Add(body);
  algo->Projector(projector());
  algo->Update();
  s_before_hiding = s_asking != nullptr ? s_asking->asked() : 0;
  algo->Hide();
  if (Message_ThreadUserBreak::UserBreak()) {
    return {};
  }
  HLRBRep_HLRToShape out(algo);
  return {edges_of(out.OutLineVCompound()), edges_of(out.OutLineHCompound())};
}

Drawn polygonal(const TopoDS_Shape& body) {
  const occ::handle<HLRBRep_PolyAlgo> algo = new HLRBRep_PolyAlgo();
  algo->Load(body);
  algo->Projector(projector());
  algo->Update();
  HLRBRep_PolyHLRToShape out;
  out.Update(algo);
  return {edges_of(out.OutLineVCompound()), edges_of(out.OutLineHCompound())};
}

template <class Project> void check_stops(const char* what, const TopoDS_Shape& body, long long least, long long after,
                                                Project project) {
  const Drawn plain = project(body);
  CHECK(plain.seen > 0 && plain.hidden > 0);
  const occ::handle<BreakAt> never = new BreakAt(0);
  {
    Message_ProgressScope scope(never->Start(), nullptr, 1);
    const Message_ThreadUserBreak::Sentry sentry(scope);
    s_asking = never.get();
    s_before_hiding = 0;
    CHECK(project(body) == plain);
    s_asking = nullptr;
  }
  const long long asked = never->asked();
  const long long before_hiding = s_before_hiding;
  std::fprintf(stderr, "%s: %lld questions, %lld of them before the hiding\n", what, asked, before_hiding);
  // (Without the patch only the walks of the exact outlines ask, before the
  // hiding.)
  CHECK(asked - before_hiding >= least);
  for (const double part : {0.02, 0.3, 0.6, 0.95}) {
    const long long at = 1 + static_cast<long long>(part * static_cast<double>(asked));
    // Broken before the hiding, the outline of the one torus at hand may
    // still close its walks, each with questions of its own.
    const long long more = at <= before_hiding ? std::max(after, before_hiding / kTori) : after;
    const occ::handle<BreakAt> soon = new BreakAt(at);
    Message_ProgressScope scope(soon->Start(), nullptr, 1);
    const Message_ThreadUserBreak::Sentry sentry(scope);
    CHECK(project(body) == Drawn{});
    std::fprintf(stderr, "%s: broken at question %lld, %lld asked\n", what, at, soon->asked());
    CHECK(soon->asked() >= at);
    CHECK(after < 0 || soon->asked() - at <= more);
  }
}

void test_exact_projection_stopped() {
  // The loops of one face's outline and of the shape's hiding close, each
  // with a question of its own.
  check_stops("exact", chain(), 20, 200, exact);
}

void test_polygonal_projection_stopped() {
  const TopoDS_Shape body = BRepBuilderAPI_Copy(chain()).Shape();
  BRepMesh_IncrementalMesh(body, 0.1, false, 0.1, false);
  // (Each block of segments left asks once.)
  check_stops("polygonal", body, 20, -1, polygonal);
}

} // namespace

MITCAD_PORT_TEST("8169", test_exact_projection_stopped);
MITCAD_PORT_TEST("8169", test_polygonal_projection_stopped);
