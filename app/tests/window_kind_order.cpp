// SPDX-License-Identifier: MIT
// A window that keeps one kind resolves its owners kind by kind
// (mitcad#5721, itemsOfFirstKind): the same items as resolving every owner
// and keeping those of preferredKind(), in the window's order and once each,
// while no owner of a kind after the kept one is resolved; refused owners
// pass the window on to the next kind; preferredKind follows
// preferredKindOrder().
#include "UnitTests.hpp"
#include "framework/Selection.hpp"

#include <QSet>

#include <cstdio>
#include <optional>
#include <vector>

namespace {

using mitcad::SelectKind;
using mitcad::Selection;
using mitcad::SelectionItem;

// The owners of a window: each one's kind, and what resolving it gives
// (none: the filter refuses it).
struct Owner {
  SelectKind kind;
  std::optional<SelectionItem> item;
};

SelectionItem item(SelectKind kind, const char* owner, const char* name, const char* occurrence) {
  SelectionItem made{kind, QString::fromLatin1(owner), QString::fromLatin1(name), QString()};
  made.occurrence = QString::fromLatin1(occurrence);
  return made;
}

// As the view did before: every owner resolved, the items once each, then
// those of preferredKind (MainWindow::onPicked).
Selection resolvedAll(const std::vector<Owner>& owners, int& resolved) {
  Selection all;
  QSet<SelectionItem> taken;
  for (const Owner& owner : owners) {
    ++resolved;
    if (owner.item && !taken.contains(*owner.item)) {
      taken.insert(*owner.item);
      all.append(*owner.item);
    }
  }
  const SelectKind kind = mitcad::preferredKind(all);
  Selection kept;
  for (const SelectionItem& one : all) {
    if (one.kind == kind) {
      kept.append(one);
    }
  }
  return kept;
}

Selection byKind(const std::vector<Owner>& owners, int& resolved, std::vector<std::size_t>& asked) {
  std::vector<SelectKind> kinds;
  for (const Owner& owner : owners) {
    kinds.push_back(owner.kind);
  }
  return mitcad::itemsOfFirstKind(kinds, [&](std::size_t i) {
    ++resolved;
    asked.push_back(i);
    return owners[i].item;
  });
}

} // namespace

int windowKindOrderTests() {
  int failures = 0;
  const auto check = [&failures](bool condition, const char* message) {
    if (!condition) {
      std::fprintf(stderr, "window_kind_order: %s\n", message);
      ++failures;
    }
  };

  // preferredKind is the first kind of preferredKindOrder() among the items.
  for (const SelectKind kind : mitcad::preferredKindOrder()) {
    Selection two{item(SelectKind::Feature, "F9", "", ""), item(kind, "F2.b0", "n", "O1")};
    check(mitcad::preferredKind(two) == kind, "preferredKind follows preferredKindOrder");
  }

  // A dense corner of nested repeated components, unrestricted: faces,
  // edges and vertices of two occurrences of one body, and their two
  // bodies, the same body twice in one occurrence (a body's own owner and
  // its selected highlight).
  const SelectionItem bodyA = item(SelectKind::Body, "F2.b0", "", "O1/O2/O3");
  const SelectionItem bodyB = item(SelectKind::Body, "F2.b0", "", "O1/O5/O3");
  std::vector<Owner> corner = {
      {SelectKind::Face, item(SelectKind::Face, "F2.b0", "F2:top", "O1/O2/O3")},
      {SelectKind::Edge, item(SelectKind::Edge, "F2.b0", "E1", "O1/O2/O3")},
      {SelectKind::Body, bodyA},
      {SelectKind::Vertex, item(SelectKind::Vertex, "F2.b0", "V1", "O1/O5/O3")},
      {SelectKind::Edge, item(SelectKind::Edge, "F2.b0", "E1", "O1/O5/O3")},
      {SelectKind::Body, bodyB},
      {SelectKind::Body, bodyA},
      {SelectKind::Face, std::nullopt}, // a face without a name
  };
  int all = 0;
  int lazy = 0;
  std::vector<std::size_t> asked;
  const Selection expected = resolvedAll(corner, all);
  const Selection kept = byKind(corner, lazy, asked);
  check(kept == expected, "the bodies kept are those of every owner resolved");
  check(kept == Selection({bodyA, bodyB}), "each occurrence's body once, in the window's order");
  check(lazy == 3 && all == static_cast<int>(corner.size()), "only the three body owners are resolved");
  check(asked == std::vector<std::size_t>({2, 5, 6}), "the body owners are resolved in the window's order");

  // Bodies refused (not selectable): the edges, the next kind, are kept;
  // the faces and vertices after them are not resolved.
  std::vector<Owner> refused = corner;
  refused[2].item.reset();
  refused[5].item.reset();
  refused[6].item.reset();
  all = 0;
  lazy = 0;
  asked.clear();
  const Selection edges = byKind(refused, lazy, asked);
  check(edges == resolvedAll(refused, all), "with the bodies refused the edges kept are the same");
  check(edges.size() == 2 && edges.front().kind == SelectKind::Edge &&
            edges.front().occurrence == QStringLiteral("O1/O2/O3") &&
            edges.back().occurrence == QStringLiteral("O1/O5/O3"),
        "each occurrence's edge, in the window's order");
  check(lazy == 5, "the three refused bodies and the two edges are resolved, no face or vertex");

  // Nothing taken: every owner tried, nothing kept, as before.
  std::vector<Owner> none = {{SelectKind::Face, std::nullopt}, {SelectKind::Edge, std::nullopt}};
  all = 0;
  lazy = 0;
  asked.clear();
  check(byKind(none, lazy, asked).isEmpty() && resolvedAll(none, all).isEmpty(), "nothing taken, nothing kept");
  check(lazy == 2, "every owner tried when none is taken");

  // A kind no window keeps (not in the order) is never resolved.
  std::vector<Owner> other = {{SelectKind::None, item(SelectKind::None, "x", "", "")}};
  lazy = 0;
  asked.clear();
  check(byKind(other, lazy, asked).isEmpty() && lazy == 0, "a kind outside the order is not resolved");
  return failures;
}
MITCAD_UNIT_TEST(windowKindOrderTests);
