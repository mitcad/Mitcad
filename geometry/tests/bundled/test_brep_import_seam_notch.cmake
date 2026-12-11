# SPDX-License-Identifier: MIT
# A stored face round a cylinder without a seam, its rim notched with a side
# at the cylinder's angle 0: built again with its seam where healing does not
# cut it, one valid face (mitcad#2929).
target_sources(test_geometry_base PRIVATE tests/test_brep_import_seam_notch.cpp)
add_test(NAME geometry.brep_import_seam_notch COMMAND test_geometry_base brep_import_seam_notch)
