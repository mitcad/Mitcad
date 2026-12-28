# SPDX-License-Identifier: MIT
# The faces of picked profiles, each built once however many are picked
# (mitcad#6402; framework/ItemProfileFaces.hpp, header only).
target_sources(test_app PRIVATE tests/item_profile_faces.cpp framework/ItemProfileFaces.hpp)
