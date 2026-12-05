// SPDX-License-Identifier: MIT
// Port patch 3296 (mitcad#3296, GitHub mitcad/Mitcad#658): the polygonal
// hidden-line removal links the sides of a face's triangles into segments
// without writing past the room it set aside for them.
//
// A drawing's Base View of a reported staircase crashed: OCCT's polygonal
// algorithm (HLRBRep_PolyAlgo::StoreShell) faulted on a face whose node
// array held small integers instead of pointers after
// HLRAlgo_PolyInternalData::UpdateLinks had linked its triangles. The data's
// constructor sets aside 2 + (3 T + N) / 2 segments for T triangles and N
// nodes, and UpdateLinks added up to three a triangle without checking.
//
// The test gives the data a triangulation that makes more segments than
// that: a fan of 4000 triangles that share only its centre node, each with
// two corners of its own (8001 nodes), so that every side is a segment of
// its own: 12000 segments where 10002 were set aside. Expected: all 12000
// linked, the segment array (the same array the caller holds) as large as
// that, every node still a node whose first segment is one of them, and
// each segment's ends and triangle those of the side it stands for.
// Without the patch the last 1998 segments were written past the array
// (the check of its size fails, or the run crashes).

#include <cstdio>

#include <HLRAlgo_PolyInternalData.hxx>
#include <HLRAlgo_PolyInternalNode.hxx>
#include <HLRAlgo_PolyInternalSegment.hxx>
#include <HLRAlgo_TriangleData.hxx>
#include <NCollection_Array1.hxx>

#include "port_test.hpp"

namespace {

void test_fan_sharing_one_node() {
  constexpr int kTriangles = 4000;
  constexpr int kNodes     = 2 * kTriangles + 1;
  occ::handle<HLRAlgo_PolyInternalData>                      data   = new HLRAlgo_PolyInternalData(kNodes, kTriangles);
  NCollection_Array1<HLRAlgo_TriangleData>&                  tdata  = data->TData();
  NCollection_Array1<HLRAlgo_PolyInternalSegment>&           pseg   = data->PISeg();
  NCollection_Array1<occ::handle<HLRAlgo_PolyInternalNode>>& pnodes = data->PINod();
  const int                                                  room   = pseg.Upper();
  // Triangle t: the centre (node 1) and its own corners 2t and 2t + 1.
  for (int t = 1; t <= kTriangles; ++t) {
    HLRAlgo_TriangleData& triangle = tdata.ChangeValue(t);
    triangle.Node1                 = 1;
    triangle.Node2                 = 2 * t;
    triangle.Node3                 = 2 * t + 1;
    triangle.Flags                 = 0;
  }
  data->UpdateLinks(tdata, pseg, pnodes);
  const int segments = data->NbPISeg();
  std::fprintf(stderr, "segments %d (room set aside %d, array now to %d)\n", segments, room,
               data->PISeg().Upper());
  CHECK(room < 3 * kTriangles);
  CHECK(segments == 3 * kTriangles);
  CHECK(&data->PISeg() == &pseg);
  CHECK(data->PISeg().Upper() >= segments);

  // Every node intact, its first segment one of the linked ones.
  int broken = 0;
  for (int n = 1; n <= kNodes; ++n) {
    const occ::handle<HLRAlgo_PolyInternalNode>& node = data->PINod().Value(n);
    if (node.IsNull() || node->Indices().NdSg < 1 || node->Indices().NdSg > segments) {
      ++broken;
    }
  }
  CHECK(broken == 0);

  // Each segment one side of its triangle: its ends two of the triangle's
  // corners, seen by that triangle alone.
  int wrong = 0;
  for (int s = 1; s <= segments; ++s) {
    const HLRAlgo_PolyInternalSegment& segment = data->PISeg().Value(s);
    if (segment.Conex1 < 1 || segment.Conex1 > kTriangles || segment.Conex2 != 0) {
      ++wrong;
      continue;
    }
    const int corners[3] = {1, 2 * segment.Conex1, 2 * segment.Conex1 + 1};
    int       ends       = 0;
    for (const int c : corners) {
      ends += (segment.LstSg1 == c ? 1 : 0) + (segment.LstSg2 == c ? 1 : 0);
    }
    if (ends != 2 || segment.LstSg1 == segment.LstSg2) {
      ++wrong;
    }
  }
  CHECK(wrong == 0);
}

} // namespace

MITCAD_PORT_TEST("3296", test_fan_sharing_one_node);
