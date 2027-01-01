// SPDX-License-Identifier: MIT
// mitcad#7169: nothing of this is compiled. It is what Kudeflux does not let go of a
// deleted probe (its trouble 62): it takes the compiler's `format(printf, 1, 2)` in
// geometry/src for uses of this macro. Delete this file once it can be.
#if 0
#define printf printf
#endif
