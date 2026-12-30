# Geometry export

`fune geometry export` writes the shape, placement and properties of every part as a JSON document that does not depend on any CAD or analysis tool. A tool outside iwafune reads it to build a CAD, thermal or structural model, so nobody has to copy sizes and positions by hand. It changes nothing in the design.

```bash
fune geometry export                                        # to standard output
fune geometry export --out exports/geometry.json            # to a file, with a list of what is missing
fune geometry export --configuration STOWED --out exports/stowed.json
```

The same document is the answer of `GET /api/v1/geometry/export?configuration=STOWED`.

