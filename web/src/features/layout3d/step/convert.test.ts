import occtimportjs, { type Occt } from "occt-import-js";
import { beforeAll, describe, expect, it } from "vitest";
import { boxStep } from "@/test/step";
import { extentOf, parseShapeFile } from "../shape-file";
import { stepToGlb } from "./convert";
import { shapeName } from "./import-shape";
import { writeGlb } from "./write-glb";

const round = (v: readonly number[]) => v.map((x) => Math.round(x * 1e6) / 1e6);

describe("STEP から GLB への変換", () => {
  let occt: Occt;
  beforeAll(async () => {
    occt = await occtimportjs();
  });

  it("mm の STEP を、軸を保ったまま m の GLB にする", async () => {
    const result = stepToGlb(occt, new TextEncoder().encode(boxStep([100, 200, 300])));
    if (!("glb" in result)) throw new Error(result.failure);
    const shape = await parseShapeFile(result.glb.buffer);
    expect(round(extentOf(shape))).toEqual([0.1, 0.2, 0.3]);
    expect(shape.getAttribute("position").count).toBe(36);
  });

  it("STEP でないファイルは断る", () => {
    expect(stepToGlb(occt, new TextEncoder().encode("solid"))).toEqual({ failure: "unreadable" });
  });

  it("面が無いとき、三角形が多すぎるときは断る", () => {
    const fake = (triangles: number): Occt => ({
      ReadStepFile: () => ({
        success: true,
        meshes: [
          {
            name: "",
            attributes: { position: { array: [0, 0, 0] } },
            index: { array: new Array(3 * triangles).fill(0) },
          },
        ],
      }),
    });
    expect(stepToGlb(fake(0), new Uint8Array())).toEqual({ failure: "empty" });
    expect(stepToGlb(fake(1_000_001), new Uint8Array())).toEqual({ failure: "too_fine" });
  });
});

it("GLB は複数の網と、4 の倍数でない長さの名前を持てる", async () => {
  const triangle = { positions: [0, 0, 0, 1, 0, 0, 0, 2, 3], indices: [0, 1, 2] };
  for (const name of ["a", "ab", "abc", "部品"]) {
    const glb = writeGlb([
      { name, ...triangle },
      { name, ...triangle },
    ]);
    const shape = await parseShapeFile(glb.buffer);
    expect(round(extentOf(shape))).toEqual([1, 2, 3]);
    expect(shape.getAttribute("position").count).toBe(6);
  }
});

it("保存する名前は、使えない文字を置き換え、何も残らなければ部品の ID にする", () => {
  expect(shapeName("STT v1.2 (final).STEP", "STT")).toBe("STT_v1.2_final.glb");
  expect(shapeName("../x.stp", "STT")).toBe("x.glb");
  expect(shapeName("恒星センサ.step", "STT")).toBe("STT.glb");
  expect(shapeName("a.glb", "STT")).toBe("a.glb");
});
