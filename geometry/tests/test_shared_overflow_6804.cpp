// SPDX-License-Identifier: MIT
// Work done once for all who ask for it with the same input (mitcad#6804).
//
// The store (detail::SharedWork), its work a number:
// - four threads ask while the first is at it: one does it, all have its
//   value;
// - a key told alike but not the same is other work;
// - work given up is done by one that waits for it;
// - one that waits stops when its operation is cancelled;
// - beyond its entries, the least recently used is dropped.
//
// The search past the narrow faces (detail::shared_overflow), of the edge
// along y at x 20, z 10 of a block 20 x 20 whose top, 10 high, is 1 mm wide
// beside it (5 high elsewhere), for a bevel 2 wide:
// - on a copy of the block it is taken, with what the first one found, the
//   edge in the asking dressup's own set;
// - at another reach, with walls, or on a block a little longer it is made;
// - what is found is what fill_overflow finds.

#include <atomic>
#include <chrono>
#include <cmath>
#include <cstdio>
#include <memory>
#include <optional>
#include <string>
#include <thread>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepGProp.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

#include "../src/cutouts.hpp"
#include "../src/history.hpp"
#include "../src/overflow_search.hpp"
#include "../src/shared_work.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/cancel.hpp"

namespace test {
namespace {

using namespace mitcad::geometry;

using Numbers = detail::SharedWork<int, int>;

Numbers::Ticket ask(Numbers& store, int key) {
  return store.begin(
      "number", 1, [key](int other) { return other == key; }, [key] { return std::make_shared<const int>(key); });
}

void wait_until(const std::atomic<int>& count, int value) {
  while (count.load() < value) {
    std::this_thread::sleep_for(std::chrono::milliseconds(1));
  }
}

void test_done_once() {
  Numbers store(8, 100);
  std::atomic<int> asked{0};
  std::atomic<int> made{0};
  std::vector<int> values(4, 0);
  std::optional<Numbers::Ticket> first;
  first.emplace(ask(store, 7));
  CHECK(!first->known());
  std::vector<std::thread> threads;
  for (std::size_t i = 0; i < values.size(); ++i) {
    threads.emplace_back([&, i] {
      ++asked;
      Numbers::Ticket ticket = ask(store, 7);
      if (!ticket.known()) {
        ++made;
        ticket.done(-1);
      } else {
        values[i] = *ticket.known();
      }
    });
  }
  wait_until(asked, 4);
  // (Told alike, but another key.)
  Numbers::Ticket other = ask(store, 8);
  CHECK(!other.known());
  other.done(80);
  first->done(70);
  for (std::thread& thread : threads) {
    thread.join();
  }
  CHECK(made.load() == 0);
  CHECK(values == std::vector<int>(4, 70));
  const Numbers::Ticket later = ask(store, 8);
  CHECK(later.known() && *later.known() == 80);
}

void test_given_up() {
  Numbers store(8, 100);
  std::atomic<int> asked{0};
  int value = 0;
  std::optional<Numbers::Ticket> first;
  first.emplace(ask(store, 7));
  std::thread waits([&] {
    ++asked;
    Numbers::Ticket ticket = ask(store, 7);
    if (!ticket.known()) {
      ticket.done(71);
      value = 1;
    }
  });
  wait_until(asked, 1);
  first.reset();
  waits.join();
  CHECK(value == 1);
  const Numbers::Ticket later = ask(store, 7);
  CHECK(later.known() && *later.known() == 71);
}

void test_waiting_is_cancelled() {
  Numbers store(8, 100);
  std::atomic<int> asked{0};
  bool cancelled = false;
  CancelFlag flag;
  Numbers::Ticket first = ask(store, 7);
  std::thread waits([&] {
    const CancelScope scope(flag);
    ++asked;
    try {
      const Numbers::Ticket ticket = ask(store, 7);
    } catch (const Cancelled&) {
      cancelled = true;
    }
  });
  wait_until(asked, 1);
  flag.cancel();
  waits.join();
  CHECK(cancelled);
  // (The work goes on for the others.)
  first.done(70);
  const Numbers::Ticket later = ask(store, 7);
  CHECK(later.known() && *later.known() == 70);
}

void test_least_recently_used_dropped() {
  Numbers store(2, 100);
  ask(store, 1).done(10);
  ask(store, 2).done(20);
  CHECK(ask(store, 1).known() != nullptr);
  ask(store, 3).done(30);
  CHECK(ask(store, 1).known() != nullptr);
  CHECK(ask(store, 3).known() != nullptr);
  CHECK(ask(store, 2).known() == nullptr);
}

ShapePtr stepped_block(double length) {
  BRepBuilderAPI_MakePolygon profile;
  for (const std::pair<double, double>& p :
       std::vector<std::pair<double, double>>{{0, 0}, {20, 0}, {20, 10}, {19, 10}, {19, 5}, {0, 5}}) {
    profile.Add(gp_Pnt(p.first, 0, p.second));
  }
  profile.Close();
  const TopoDS_Shape body =
      BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire()).Face(), gp_Vec(0, length, 0)).Shape();
  std::vector<Shape::NamedFace> faces;
  int i = 0;
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    faces.push_back({f.Current(), {"N" + std::to_string(++i)}});
  }
  return std::make_shared<Shape>(body, faces);
}

double volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props);
  return std::abs(props.Mass());
}

// The edge at x 20, z 10 in the set `set`.
std::vector<int> picked(const Shape& body, double length, int set) {
  std::vector<int> owner(static_cast<std::size_t>(body.edge_count()), -1);
  int found = 0;
  for (int e = 0; e < body.edge_count(); ++e) {
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(TopoDS::Edge(body.edge(e)), first, last);
    if (!curve.IsNull() && curve->Value(0.5 * (first + last)).Distance(gp_Pnt(20, 0.5 * length, 10)) < 1.0e-6) {
      owner[static_cast<std::size_t>(e)] = set;
      ++found;
    }
  }
  CHECK(found == 1);
  return owner;
}

detail::OverflowSearch searched(const Shape& body, double length, int set, double contact, bool walls) {
  detail::OverflowParts parts;
  return detail::shared_overflow(body, picked(body, length, set), contact, 1.0, walls, false, nullptr, false, false,
                                 false, parts);
}

void test_search_taken() {
  const ShapePtr body = stepped_block(20.0);
  const std::optional<detail::Cutouts> alone =
      detail::fill_overflow(*body, picked(*body, 20.0, 0), 2.0, 1.0, false);
  CHECK(alone.has_value());
  const detail::OverflowSearch first = searched(*body, 20.0, 0, 2.0, false);
  const detail::OverflowSearch second = searched(*detail::working_copy(*body), 20.0, 3, 2.0, false);
  CHECK(!first.taken);
  CHECK(second.taken);
  CHECK(second.body == first.body);
  CHECK(second.found.searched);
  CHECK(second.found.narrow);
  CHECK(second.found.seconds_regions == 0.0);
  int set = 0;
  for (const detail::OverflowSearch* one : {&first, &second}) {
    CHECK(one->cleared.has_value());
    if (!alone || !one->cleared) {
      return;
    }
    CHECK(std::abs(volume_of(one->cleared->body->occt()) - volume_of(alone->body->occt())) < 1.0e-6);
    CHECK(std::abs(volume_of(one->cleared->recut) - volume_of(alone->recut)) < 1.0e-6);
    CHECK(one->cleared->faces == alone->faces);
    // (The same edge of the body filled, in the set of the one asking.)
    std::vector<int> expected = alone->owner;
    for (int& own : expected) {
      own = own >= 0 ? set : -1;
    }
    CHECK(one->cleared->owner == expected);
    set = 3;
  }
}

void test_other_searches_made() {
  const ShapePtr body = stepped_block(24.0);
  CHECK(!searched(*body, 24.0, 0, 2.0, false).taken);
  CHECK(!searched(*body, 24.0, 0, 1.9, false).taken);
  CHECK(!searched(*body, 24.0, 0, 2.0, true).taken);
  CHECK(!searched(*stepped_block(24.001), 24.001, 0, 2.0, false).taken);
  // (A search with nothing found is taken too: the bevel reaches no far
  // edge.)
  CHECK(!searched(*body, 24.0, 0, 0.5, false).taken);
  const detail::OverflowSearch nothing = searched(*body, 24.0, 0, 0.5, false);
  CHECK(nothing.taken);
  CHECK(!nothing.cleared);
  CHECK(!nothing.found.faces);
  // A search whose reach is a function is made each time.
  const detail::OverflowReach reach = [](const Shape&, int, int, int) { return 2.0; };
  for (int k = 0; k < 2; ++k) {
    detail::OverflowParts parts;
    CHECK(!detail::shared_overflow(*body, picked(*body, 24.0, 0), 2.0, 1.0, false, false, &reach, false, false, false,
                                   parts)
               .taken);
  }
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(shared_overflow) {
  test::guarded("done once", test::test_done_once);
  test::guarded("given up", test::test_given_up);
  test::guarded("waiting is cancelled", test::test_waiting_is_cancelled);
  test::guarded("least recently used dropped", test::test_least_recently_used_dropped);
  test::guarded("search taken", test::test_search_taken);
  test::guarded("other searches made", test::test_other_searches_made);
  if (test::failures == 0) {
    std::puts("test_shared_overflow_6804: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
