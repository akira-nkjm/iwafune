/** occt-import-js 0.0.23 の、STEP の読み込みに使う分だけの型（パッケージに型が無い） */
declare module "occt-import-js" {
  export interface OcctMesh {
    name: string;
    attributes: { position: { array: number[] } };
    index: { array: number[] };
  }
  export type OcctResult = { success: false } | { success: true; meshes: OcctMesh[] };
  export interface Occt {
    ReadStepFile(
      content: Uint8Array,
      params: { linearUnit: "meter"; angularDeflection?: number } | null,
    ): OcctResult;
  }
  export default function occtimportjs(options?: {
    locateFile?: (file: string) => string;
  }): Promise<Occt>;
}
