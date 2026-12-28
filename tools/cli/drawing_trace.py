# SPDX-License-Identifier: MIT
"""The stroke trace of a mitcad-cli run that edits a drawing and exports it
(MITCAD_DRAWING_TRACE=strokes, `drawing-trace: stroke ...` lines), for the
cli tests that read the lines a sheet draws from it.

The run traces a sheet's views each time it works them out: at each
command that changes a view and at each file written. Only the last time
has the drawing as the last file shows it.
"""

import re

# The line that ends each working out of a sheet's views, after their
# strokes (evaluate_views in core/model-api/src/drawings.rs).
VIEWS_DONE = re.compile(r"^drawing-trace: views of sheet \d+ of .*$", re.MULTILINE)


def last_views(trace):
    """The part of the trace that the last working out of a sheet's views
    wrote; an empty text when there is none."""
    ends = list(VIEWS_DONE.finditer(trace))
    if not ends:
        return ""
    return trace[ends[-2].end() if len(ends) > 1 else 0:ends[-1].start()]
