/** テスト用の STEP（箱 1 つ。辺は [x, y, z]、単位は mm、角が原点。平面だけの FACETED_BREP） */
export function boxStep([sx, sy, sz]: readonly [number, number, number]): string {
  const lines: string[] = [];
  const add = (text: string) => {
    lines.push(`#${lines.length + 1}=${text};`);
    return `#${lines.length}`;
  };
  const real = (x: number) => (Number.isInteger(x) ? `${x}.` : `${x}`);
  const point = (x: number, y: number, z: number) =>
    add(`CARTESIAN_POINT('',(${real(x)},${real(y)},${real(z)}))`);
  const corners = [0, sx].flatMap((x) =>
    [0, sy].flatMap((y) => [0, sz].map((z) => point(x, y, z))),
  );
  const direction = (v: readonly number[]) => add(`DIRECTION('',(${v.map(real).join(",")}))`);
  // 頂点の番号は x·4 + y·2 + z。外から見て反時計回り。面ごとに [頂点, 外向きの法線, 面内の向き]
  const faces = (
    [
      [
        [0, 1, 3, 2],
        [-1, 0, 0],
        [0, 1, 0],
      ],
      [
        [4, 6, 7, 5],
        [1, 0, 0],
        [0, 1, 0],
      ],
      [
        [0, 4, 5, 1],
        [0, -1, 0],
        [1, 0, 0],
      ],
      [
        [2, 3, 7, 6],
        [0, 1, 0],
        [1, 0, 0],
      ],
      [
        [0, 2, 6, 4],
        [0, 0, -1],
        [1, 0, 0],
      ],
      [
        [1, 5, 7, 3],
        [0, 0, 1],
        [1, 0, 0],
      ],
    ] as const
  ).map(([face, normal, along]) => {
    const points = face.map((i) => corners[i]);
    const bound = add(`FACE_OUTER_BOUND('',${add(`POLY_LOOP('',(${points.join(",")}))`)},.T.)`);
    const axes = add(
      `AXIS2_PLACEMENT_3D('',${points[0]},${direction(normal)},${direction(along)})`,
    );
    return add(`FACE_SURFACE('',(${bound}),${add(`PLANE('',${axes})`)},.T.)`);
  });
  const brep = add(`FACETED_BREP('box',${add(`CLOSED_SHELL('',(${faces.join(",")}))`)})`);
  const mm = add("(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.))");
  const rad = add("(NAMED_UNIT(*)PLANE_ANGLE_UNIT()SI_UNIT($,.RADIAN.))");
  const sr = add("(NAMED_UNIT(*)SI_UNIT($,.STERADIAN.)SOLID_ANGLE_UNIT())");
  const tolerance = add(
    `UNCERTAINTY_MEASURE_WITH_UNIT(LENGTH_MEASURE(1.E-5),${mm},'distance_accuracy_value','')`,
  );
  const context = add(
    `(GEOMETRIC_REPRESENTATION_CONTEXT(3)GLOBAL_UNCERTAINTY_ASSIGNED_CONTEXT((${tolerance}))` +
      `GLOBAL_UNIT_ASSIGNED_CONTEXT((${mm},${rad},${sr}))REPRESENTATION_CONTEXT('',''))`,
  );
  const shape = add(`FACETED_BREP_SHAPE_REPRESENTATION('box',(${brep}),${context})`);
  const app = add("APPLICATION_CONTEXT('automotive design')");
  const product = add(
    `PRODUCT('box','box','',(${add(`PRODUCT_CONTEXT('',${app},'mechanical')`)}))`,
  );
  const formation = add(`PRODUCT_DEFINITION_FORMATION('','',${product})`);
  const definition = add(
    `PRODUCT_DEFINITION('design','',${formation},${add(`PRODUCT_DEFINITION_CONTEXT('part definition',${app},'design')`)})`,
  );
  add(
    `SHAPE_DEFINITION_REPRESENTATION(${add(`PRODUCT_DEFINITION_SHAPE('','',${definition})`)},${shape})`,
  );
  return [
    "ISO-10303-21;",
    "HEADER;",
    "FILE_DESCRIPTION((''),'2;1');",
    "FILE_NAME('box.step','',(''),(''),'','','');",
    "FILE_SCHEMA(('AUTOMOTIVE_DESIGN'));",
    "ENDSEC;",
    "DATA;",
    ...lines,
    "ENDSEC;",
    "END-ISO-10303-21;",
    "",
  ].join("\n");
}
