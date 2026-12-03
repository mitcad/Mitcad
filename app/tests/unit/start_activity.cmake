# SPDX-License-Identifier: MIT
# The Start page's MitCad Cloud card's Activity (mitcad#2347): the feed from
# the stand-in service's entries, read and unread, each entry in words with
# its icon and the page its click opens, the read marks sent once, Show All,
# nothing sent while off or without an account: plain Qt Core
# (StartActivity.cpp, the widget, is the UI test's).
target_sources(test_app PRIVATE tests/start_activity.cpp cloud/CloudActivity.cpp cloud/CloudActivity.hpp)
