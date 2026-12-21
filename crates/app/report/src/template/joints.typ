
// Joints (written only when the joints item is exported).
//
//   #joint-table()                                 // joints: axis, law, range, angle used over the orbit
//   #joint-mass-table()                            // centre of mass and principal moments over the joint range

/// Joint table (axis, law, tracked direction or fixed angle, range, angle used over the orbit), per analysis case.
#let joint-table(case: auto) = for t in _find(_data.tables, "joints", case: case, variant: "joints") { _table-figure(t) }

/// Centre of mass and principal moments over the range of each joint.
#let joint-mass-table() = for t in _find(_data.tables, "joints", variant: "mass") { _table-figure(t) }
