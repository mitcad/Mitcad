# mitcad-f3d-names: names of B-rep entities in `.f3d` body blobs

`core/f3d-names` reads the `generic_tag_attrib_def` names that faces and
bodies of the ASM blobs carry, and finds among the faces and edges of a
history state the entities that the design's feature inputs name by them
(`NamedState`): faces, edges by the faces along them and at their ends
(`EdgeTail`, the tail of an edge recipe, mitcad#106), vertices, with
their geometry. `surface` finds points inside faces of any surface type.
`transition` proves a fillet's or chamfer's edges from its history step
(mitcad#4375); `recipe_program` reads an edge recipe's program (its side
clauses and topology entries) and `recipe_proofs` runs the fallback proofs
of an edge whose program is not the standard structured tail (mitcad#4386,
[the import's notes](../import/docs/f3d-history.md)).

It builds on `mitcad-asm` (the ASM bodies) and `mitcad-dump` (the names as
the dump IR's recipes give them). Until mitcad#776 it was
`mitcad_f3d::names`; that path still works (`mitcad-f3d` re-exports it),
and `mitcad_f3d::design::recipe` re-exports `EdgeTail` and `edge_tail`.

## Points inside spherical faces

A spherical face's point is first taken by latitude and angle about the
sphere's own axis. A face turned about another axis (a dished end whose
sphere has its axis across the turning axis) can get its point at its
pole, where the face may have a hole: seen along the mean direction of its
edge points, a point outside the outline with edges on all four sides of
it moves to the point inside the outline farthest from its edges, taken
back onto the sphere (`out_of_sphere_hole`, mitcad#5112).
