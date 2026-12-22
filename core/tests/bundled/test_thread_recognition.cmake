# SPDX-License-Identifier: MIT
# Recognize Threads (mitcad#5749): threads modelled in a part, exported to
# STEP and imported as a supplier's part is, recognised, matched to their
# sizes and converted to cosmetic threads through the model and the real
# kernel: a hub's tapped radial hole into its bore (with its drawing views,
# undo, redo, recompute and reopening), a shaft's thread, a hub component
# placed twice, and a part with only a plain bore and annular grooves (no
# thread). One ctest per part; the STEP files are written under the build
# folder.
target_sources(test_core_bridge PRIVATE tests/test_thread_recognition.cpp)
foreach(part IN ITEMS hub shaft repeated plain)
  add_test(NAME core.thread_recognition.${part}
           COMMAND test_core_bridge thread_recognition ${part}
                   "${CMAKE_CURRENT_BINARY_DIR}/thread-recognition-files")
  set_tests_properties(core.thread_recognition.${part} PROPERTIES TIMEOUT 600)
endforeach()
