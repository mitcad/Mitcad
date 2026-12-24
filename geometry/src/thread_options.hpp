// SPDX-License-Identifier: MIT
#pragma once

// How modelled threads build and apply their tools (mitcad#843), for
// comparisons and tests. Internal to the geometry library.
//
// A thread of several faces reads every face from the body it is given.
// The tools of a face whose reach (the box round all its tools can change)
// meets no other face's depend only on its cylinder and the spec: they are
// built at once on all cores (OCCT's thread pool), and the tools of one
// stage (bands, chamfers, what lies beyond the crest, grooves) of all such
// faces go into one local boolean where that can be done. The faces whose
// reaches meet are threaded after them one by one, each read from the body
// the one before left, as all faces were before. The result is the same.
// Of such faces alike up to a rigid move only the first builds its tools,
// the others take moved copies of them (mitcad#3682).

#include <cstddef>

namespace mitcad::geometry::detail {

struct ThreadOptions {
  // The faces planned from the body as given (above); false: face by face
  // as before mitcad#843 (MITCAD_THREAD_SEQUENTIAL=1).
  bool planned = true;
  // The planned tools built on all cores, and the threads' pieces put on
  // their screw surfaces side by side (mitcad#6165); false: one after
  // another on the calling thread (MITCAD_THREAD_PARALLEL=0).
  bool parallel = true;
  // The tools of one stage in one local boolean where that can be done;
  // false: one boolean per tool (MITCAD_THREAD_MERGE=0).
  bool merged = true;
  // Grooves of more turns than this over all their starts are built and
  // cut out of the body in batches of whole turns, one after another
  // (mitcad#2973): a boolean keeps a projection grid of each groove face it
  // touches, on each core, and the 4000 turns of a thread a metre long ran
  // out of memory in one cut. Each batch keeps at least 16 turns of each
  // start. The faces and names are the same, the volume within the sweeps'
  // accuracy; tests make the batches small.
  int batch_turns = 128;
  // Planned faces alike up to a rigid move (the same cylinder, part, ends
  // and spec on another axis: a hole feature's holes of one size and
  // depth) take moved copies of the first such face's built tools and
  // screw surfaces instead of building their own (mitcad#3682), the later
  // batches of grooves of many turns too (mitcad#3750: each batch built
  // once and applied to every alike face before the next); the bands
  // read from each face's own pieces are each face's own. The faces and
  // names are the same, the volume within the sweeps' accuracy. False:
  // every face builds its own (MITCAD_THREAD_SHARE=0).
  bool shared = true;
  // With ThreadSpec::whole_faces, a rounded profile's arcs (pieces of
  // rational B-spline surfaces) joined into whole faces too, as the flanks
  // are (mitcad#4964). Joined, they measure as their pieces since
  // mitcad#5398, and the geometry kernel's offset of a body carrying them
  // (a sizing offset of another face of it) ends as soon as with the arcs a
  // face a turn since OCCT port patch 5517 (mitcad#5517). False: the arcs
  // stay a face a turn (MITCAD_THREAD_JOIN_ARCS=0), for comparisons.
  bool join_arcs = true;
  // A thread whose spec asks for whole faces (ThreadSpec::whole_faces,
  // mitcad#4833) joins its pieces into one face per flank, root and crest.
  // False: its pieces stay a face a turn, as without the spec's option
  // (MITCAD_THREAD_WHOLE=0), so that one build measures the operations
  // after a thread on both bodies (mitcad#4987). The geometry is the same.
  bool whole = true;
  // The tools of a stage alike with another face's (`shared`) are not
  // intersected with the body: that face's tool is, and the faces its
  // boolean made are moved to the alike faces, wherever the body round them
  // is the body round that face, moved (detail::local_boolean_placed,
  // mitcad#6079), the later batches of long grooves too (mitcad#6091). The
  // faces and names are the same, the volume within the
  // sweeps' accuracy. Only with `merged`. False: every tool is intersected
  // with the body (MITCAD_THREAD_PLACE=0).
  bool placed = true;
};

// This thread's options: those of the innermost ThreadOptionsScope, else
// the environment's, read at each call.
ThreadOptions thread_options();

// While it lives, the threads made on this thread use `options` (tests).
class ThreadOptionsScope {
public:
  explicit ThreadOptionsScope(const ThreadOptions& options);
  ~ThreadOptionsScope();
  ThreadOptionsScope(const ThreadOptionsScope&) = delete;
  ThreadOptionsScope& operator=(const ThreadOptionsScope&) = delete;

private:
  const ThreadOptions* m_previous;
  ThreadOptions m_options;
};

// Counts over the process so far (tests and traces).
struct ThreadCounts {
  // Faces whose tools were built ahead, and faces of planned threads
  // threaded one by one because their reach met another face's.
  std::size_t planned_faces = 0;
  std::size_t ordered_faces = 0;
  // Local booleans that took the tools of several faces in one, and the
  // tools they took.
  std::size_t merged_booleans = 0;
  std::size_t merged_tools = 0;
  // Batches of grooves of many turns applied after the first one, cut or
  // placed (mitcad#2973).
  std::size_t batched_cuts = 0;
  // Those of them whose cut took only the body's faces near the batch
  // (mitcad#3081).
  std::size_t local_batched_cuts = 0;
  // Groups of threads put on their screw surfaces apart from each other,
  // side by side with ThreadOptions::parallel: a thread that shares no
  // vertex with another is a group of its own (mitcad#6165).
  std::size_t screw_groups = 0;
  // Planned faces that took moved copies of an alike face's tools rather
  // than building their own, and the tools copied (mitcad#3682).
  std::size_t copied_faces = 0;
  std::size_t copied_tools = 0;
  // Of the later batches (batched_cuts), those an alike face took from
  // another's batch, moved, rather than building its own (mitcad#3750).
  std::size_t copied_batches = 0;
  // Of the copied tools, those applied by moving the faces the first alike
  // face's boolean made rather than by a boolean of their own (mitcad#6079).
  std::size_t placed_tools = 0;
  // The same of the later batches (copied_batches): those placed rather
  // than cut (mitcad#6091).
  std::size_t placed_batches = 0;
};
ThreadCounts thread_counts();

} // namespace mitcad::geometry::detail
