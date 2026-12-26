# SPDX-License-Identifier: MIT
# Recognize Threads (mitcad#5749): threads modelled in a part, exported to
# STEP and imported as a supplier's part is, recognised, matched to their
# sizes and converted to cosmetic threads through the model and the real
# kernel: a hub's tapped radial hole into its bore (with its drawing views,
# undo, redo, recompute and reopening), a shaft's thread (first cancelled
# half way, mitcad#6473), a hub component
# placed twice, a part with only a plain bore and annular grooves (no
# thread), and a bore tapped over part of its length, the plain stretch
# beside the thread long and shorter than a turn (mitcad#5978); a rod
# threaded over part of its length, a thread beside shanks thinner than, as
# thick as and thicker than it, holes through, countersunk, blind and into a
# counterbore, and a thread that cannot be converted (mitcad#6561). One ctest
# per part; the STEP files are written under the build
# folder.
target_sources(test_core_bridge PRIVATE tests/test_thread_recognition.cpp)
foreach(part IN ITEMS hub shaft repeated plain stretch short_stretch partial partial_step run_out
                      shank8 shank10 shank12 stepped12 tapped countersunk blind counterbore refused)
  add_test(NAME core.thread_recognition.${part}
           COMMAND test_core_bridge thread_recognition ${part}
                   "${CMAKE_CURRENT_BINARY_DIR}/thread-recognition-files")
  set_tests_properties(core.thread_recognition.${part} PROPERTIES TIMEOUT 600)
endforeach()
