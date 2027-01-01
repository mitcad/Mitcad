# Fillet: Topology and the taper of a picked face (mitcad#8064)

- **Topology** (`topology` in a row of Edge Sets) is a choice between
  Rounded and Fillet (`both`, the default), Rounded (`rounded`) and Fillet
  (`fillet`). It is shown while the row's Edges hold a face, except with Full
  Round, which takes no face. The definition gets `topology` only then and
  only for a choice other than the default, so that fillets without it are
  written as before. All Edges works on the body and has no Topology.
- **Start Vertex** of a Variable set takes a corner of the picked face, from
  which the radius tapers along the face. The panel does not ask for it: a
  face with one smooth rim needs none.
- The edges, the direction and the radii at the corners are worked out by the
  geometry ([Picked faces: topology and
  taper](../../core/model-api/src/reference/dress-ups.md#picked-faces-topology-and-taper)).
