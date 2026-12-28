# SPDX-License-Identifier: MIT
# What the window makes again after a change of an assembly (mitcad#7018):
# the snapshot's lookups, its Timeline key and the Browser's kept rows. Qt
# Widgets on the offscreen platform; the panel comes with
# tests/unit/browser_roles.cmake, the snapshot with document_snapshot.cmake.
target_sources(test_app PRIVATE tests/assembly_refresh_7018.cpp)
