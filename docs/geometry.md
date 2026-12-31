# Geometry export

`fune geometry export` writes the shape, placement and properties of every part as a JSON document that does not depend on any CAD or analysis tool. A tool outside iwafune reads it to build a CAD, thermal or structural model, so nobody has to copy sizes and positions by hand. It changes nothing in the design.

```bash
fune geometry export                                        # to standard output
fune geometry export --out exports/geometry.json            # to a file, with a list of what is missing
fune geometry export --configuration STOWED --out exports/stowed.json
```

The same document is the answer of `GET /api/v1/geometry/export?configuration=STOWED`.

The design data stays the source. Converting the document into the input of a particular tool is done outside iwafune. The [shape file](model.md) of a part, which the 3D view draws, is not part of the document.

**The format is provisional.** `version` is 0, and fields may change without notice while it is tried out with real tools. From version 1, the version goes up when a field is removed or changes its meaning; a new field does not raise it. A reader should check `format` and `version`, and ignore fields it does not know.

## Units and coordinates

- Values are in SI: m, kg, W, K, J/(kg·K). Ratios (`area_fraction`, `absorptivity`, `emissivity`) are meant to be from 0 to 1. The export does not check that a value is within its range: a finite value outside it is written as it is and is not in `missing`, so check the range when you read it.
- `position` is the part's origin, which is the center of its envelope, in the body frame.
- `orientation` is a unit quaternion `[w, x, y, z]` that rotates a vector from the part frame into the body frame. A point `p` of the part is at `position + orientation · p` in the body frame.
- The body frame is the frame in which the root part (the part with no mount) is placed. All frames are right-handed.
- The pose already includes the whole chain of mounts. `mount` is only information; do not apply it again.
- The pose is the written one, turned by the `angle` of every `fixed` joint that moves the part, as in the mass properties. An angle that cannot be read or is outside `range` is listed in `missing`, and that joint is left at angle 0. A `sun_tracking` joint is left at angle 0. To export a deployed or stowed state, choose the configuration.

## Document

| Field | Meaning |
|---|---|
| `format` | `fune-geometry` |
| `version` | Version of the format. 0 is provisional |
| `project` | Name of the project |
| `revision` | Revision of the design. The same revision and configuration give the same document |
| `configuration` | The configuration that placed the parts, or `null` for the parts' own poses |
| `parts` | Every part, in the order of the ID |
| `missing` | Values that are not in the document (see [Missing values](#missing-values)) |

## Parts

| Field | Meaning |
|---|---|
| `id`, `label`, `kind` | ID, display name and kind. The ID is the key to match a part with the design again |
| `count` | Number of units. They share one position. Mass and heat are per unit |
| `shape` | `box`, `cylinder_x`, `cylinder_y`, `cylinder_z` (the letter is the axis in the part frame) or `sphere`. It fills the envelope `size`; with unequal sides, a cylinder is elliptic and a sphere is an ellipsoid. `null` if `size` is `null`, even if the design names a shape |
| `size` | Sides of the envelope along the part's x, y and z [m] |
| `position`, `orientation` | See [Units and coordinates](#units-and-coordinates) |
| `mount` | The part it is mounted on (`on`) and the mount point (`point`), or `null` |
| `mass` | Mass per unit [kg]. Propellant is not included |
| `material` | Name of the material in `analysis/structure.toml` |
| `thickness` | Thickness of a panel [m] |
| `specific_heat` | [J/(kg·K)] |
| `temp_op`, `temp_survival` | Allowed temperatures in operation and for survival, `[min, max]` [K] |
| `dissipation` | Heat per unit [W]: `by_state` for each state, and `default` for a state that is not in `by_state`. `null` for a part with no power. It is the power times `heat_fraction`, or the power minus the RF output, as in the thermal analyses. For a heater with a thermostat (a written `setpoint`), `by_state` has only `on`: the electric power while the heater is on, not an average, and without `heat_fraction` or the RF output |
| `optics` | Optical properties of the outer surface: `absorptivity` (solar), `emissivity` (infrared), and `coatings`, a list of surface materials, each with `id` (its name), `area_fraction` (its share of the surface), `absorptivity` and `emissivity`. If `coatings` is not empty, use it instead of the uniform `absorptivity` and `emissivity` |

Values with an uncertainty are the nominal ones.

## Missing values

`null` means that the value is not in the design, or cannot be read; `shape` is also `null` when there is no `size`. A part stays in `parts` even if values are missing. Each entry of `missing` has these fields:

| Field | Meaning |
|---|---|
| `part` | ID of the part (string), or `null` if the value does not belong to one part, such as a property of a surface material |
| `path` | Path of the value in the design (string), for example `RW_X.size`. For a file whose content is not valid, the ID of what the file defines, for example `RW_X`, or the path of its settings, for example `analysis.thermal` |
| `reason` | What is missing or wrong, for a person to read (string). Do not match on its text |

`missing` lists:

- an envelope or a mass that is not written, because a model cannot be built without them;
- a surface material that a part uses but whose `absorptivity` or `emissivity` is not written. It is not in `coatings`;
- the `power` of a heater with a thermostat, if it is not written, or is written per state without `on`. `dissipation` is then `null`. A `power` written as one value for all states is the power while the heater is on, so nothing is missing;
- any other value of the table in [Parts](#parts) that is written but cannot be read, for example because of its unit, or is not a finite number (`nan`, `inf`). A surface material with such a value is not in `coatings`. `dissipation` is `null` when a value it needs cannot be read or the heat of a state cannot be computed (for example an RF output larger than the power), so that the full power or `default` is not taken for heat. The RF output is not needed, and not read, when `heat_fraction` is written;
- a mount or a pose that cannot be used: a part or mount point that does not exist, a circular mount, a position in a wrong unit or with a number that is not finite, or a quaternion whose norm is not 1. `position` and `orientation` are still filled in, but from substitutes: a component of a position that is not finite, or whose unit is unknown, counts as 0 while the other components stay; a unit of another dimension, such as `kg`, is converted to SI as it is; a quaternion is scaled to norm 1, or is no rotation if that is not possible; a mount point that does not exist counts as the origin of the part it is on, without rotation, and the pose of that part still applies; if the part to mount on does not exist, the part's own pose is taken in the body frame; and a circular mount is followed until it returns to a part it has passed. `mount` still has what the design says. Do not use `position` and `orientation` for that part or for the parts mounted on it;
- a file that the document needs and whose content is not valid: a TOML syntax error, or a field that does not fit the format of the file, such as a `count` written as text. Nothing in that file is used. A part with such a file is not in `parts`, and the pose of a part mounted on it cannot be relied on. If another file with the same ID is valid, such as `parts/group/A.toml` next to an invalid `parts/A.toml`, that file is used and the invalid one is not listed. `fune check` reports every invalid file.

Other values that are simply not written are not listed. They are `null`, except where the design has a default: `shape` is `box` when only `size` is written, a cylinder with no axis is `cylinder_z`, `count` is 1, a pose that is not written is zero with no rotation, and an attribute with a default in its definition has that value. The export succeeds even if `missing` is not empty; check it before you use the document.

If a file of the design cannot be read from the disk, for example because of its permissions or because it is not UTF-8 text, the export fails with an error and gives no document. It also fails if the configuration you choose does not exist, or if the content of its file is not valid.

## Not included

- Cutouts, fasteners, and the layers of a honeycomb panel: iwafune does not hold them.
- Joint axes and ranges, fields of view, nozzles, thermal couplings, and the material properties behind a material's name.
- Reading a changed placement back from another tool.
