# SPDX-License-Identifier: MIT
# Set All to Transparent's groups (mitcad#3286): the design's, a placed
# component's in that placement alone, a body's siblings under the same
# placed parent; the starting mix of see-through and opaque bodies again
# once they are off.
target_sources(test_app PRIVATE tests/group_see_through.cpp framework/GroupSeeThrough.cpp
                                framework/GroupSeeThrough.hpp)
