
// Joints (written only when the joints item is exported).
//
//   #joint-table()                                 // joints: axis, law, range, angle used over the orbit
//   #joint-angle-history()                         // joint angles over time (figure)
//   #joint-mass-table()                            // centre of mass and principal moments over the joint range

/// Joint table (axis, law, tracked direction or fixed angle, range, angle used over the orbit), per analysis case.
#let joint-table(case: auto) = for t in _find(_data.tables, "joints", case: case, variant: "joints") { _table-figure(t) }

/// Joint angles over the first computed orbit, or the whole span of an orbit that does not repeat (one figure per analysis case).
#let joint-angle-history(case: auto) = for f in _find(_data.figures, "joints", case: case) { _image-figure(f) }

/// Centre of mass and principal moments over the range of each joint.
#let joint-mass-table() = for t in _find(_data.tables, "joints", variant: "mass") { _table-figure(t) }
