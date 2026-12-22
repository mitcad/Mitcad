This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Quick start

This procedure makes a body from a sketch and gives it a fillet.

1. Select **Create Sketch** (Alt+S, or command search S). Click the XY
   plane. The view turns to the plane.
2. Press **R** (2-Point Rectangle). Click the first corner at the origin.
   Type the width `40`, press Tab, type the height `25` and press Enter.
   Typed values become dimensions and parameters (`d1`, `d2`).
3. Press **Ctrl+Enter** to finish the sketch.
4. Press **E** (Extrude). Extrude takes the latest profile. Type `20` and
   press Enter. You can also drag the arrow in the view.
5. Press **F** (Fillet). Click the top face. A face is all its edges.
   Type the radius and press Enter.
6. To change a dimension, open **Edit Parameters** (in Modify or in the
   Edit menu). Double-click a value and type `50` or the expression
   `d2 * 2`. MitCad recomputes the design, and the fillet stays on the
   same edges.
7. To edit a feature, double-click it on the timeline. A sketch opens in
   sketch mode. An edit is one undo step (Ctrl+Z). You can also
   double-click a face or a body in the 3D view: the feature that made it
   opens for editing, the same edit as **Edit** in its right-click menu.
   On a touch screen a double tap does the same. A feature without an
   edit panel opens nothing: the double-click only selects. Press Esc to
   close the panel without a change. When you double-click the rounding
   of a fillet or the face of a chamfer, the drag arrow of each set
   stands on the set's edge nearest where you clicked, so you can drag
   it right away. Opened from the timeline, the arrow stands on the
   set's first edge. To open the sketch of the feature instead, hold
   Shift and double-click the face or the body: the sketch opens in
   sketch mode. When the feature uses more than one sketch (the profile
   and the path of a sweep), a menu shows their names, and you choose
   one. When it uses none (a fillet or a chamfer), nothing opens. The
   right-click menu of such a face or body also has **Edit Sketch**,
   next to **Edit** of the feature, with a submenu of names for more than
   one sketch.

You can also open a `.f3d` or `.f3z` design with **File › Open** (or
Import). Refer to [.f3d import](import-and-export.md#f3d-import) for the import, its
progress dialog and its report.
