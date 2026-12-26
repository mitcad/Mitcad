// SPDX-License-Identifier: MIT
#pragma once

// The UI tests' hang that holds a lock (mitcad#6553, the driver's
// `freeze-ui <ms> loader-lock`): the calling thread takes Windows' loader
// lock, as a library's start-up code or a shell extension may hold it, and
// sleeps for the time. Any other thread that loads a library or starts
// meanwhile waits.

namespace mitcad {

// False, at once, where the system has no such lock (not Windows).
bool sleepHoldingLoaderLock(int milliseconds);

} // namespace mitcad
