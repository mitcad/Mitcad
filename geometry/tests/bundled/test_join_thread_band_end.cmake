# SPDX-License-Identifier: MIT
# A plane joined from a face of the body and a modelled thread's piece (the
# flat end of a thread's band on the body's end face) keeps the body face's
# names only, so that its edges keep them (mitcad#3554).
target_sources(test_geometry_booleans PRIVATE tests/test_join_thread_band_end.cpp)
add_test(NAME geometry.join_thread_band_end COMMAND test_geometry_booleans join_thread_band_end)
