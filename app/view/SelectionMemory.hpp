// SPDX-License-Identifier: MIT
#pragma once

#include <cstddef>

namespace mitcad {

// The memory a large selection leaves behind (mitcad#6488). Its highlights
// (a copy of each edge, its picks, its line buffers) and the frames that
// show them take hundreds of megabytes for a moment; freed with the
// selection, they stay resident in glibc's allocator, so that the
// application kept the largest selection's peak until it ended.

// The least highlights whose going asks for their memory back.
constexpr std::size_t kSelectionMemoryItems = 100;

// How long after the frame that shows them gone it is given back, in ms:
// what waits in the event loop comes first. And the longest it waits for
// that frame, for a view that draws none.
constexpr int kSelectionMemoryAfterMs = 20;
constexpr int kSelectionMemoryLatestMs = 3000;

// Gives the allocator's free memory back to the system where the process
// has grown by 64 MB or more since the last time, and the first time
// (core/ffi/src/selection_memory.rs; Linux only, nothing elsewhere), and
// logs "Memory after a large selection: 2567 MB, 2301 MB with the free
// memory given back (31 ms)".
void giveBackSelectionMemory();

} // namespace mitcad
