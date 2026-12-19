import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";
import { describe, expect, it } from "vitest";
import { checkScenarios, collectShots, parseArgs } from "./capture-shots.ts";
import type { Scenario } from "./shots/scenarios.ts";

describe("parseArgs", () => {
  it("fune の場所が必須", () => {
    expect(() => parseArgs([], {})).toThrow(/--fune/);
    expect(parseArgs(["--fune", "/x/fune"], {}).langs).toEqual(["en", "ja"]);
    expect(parseArgs(["--lang", "ja", "--only", "a,b"], { FUNE_BIN: "/x/fune" })).toMatchObject({
      langs: ["ja"],
      only: ["a", "b"],
    });
  });
});

describe("collectShots / checkScenarios", () => {
  it("docs の目印は、名前付きを別の写真として集める", () => {
    const shots = collectShots(fileURLToPath(new URL("../../docs", import.meta.url)));
    const ids = shots.map((s) => s.id);
    expect(new Set(ids).size).toBe(ids.length);
    expect(ids).toContain("home");
  });
  it("名前付きでシナリオが無い写真と、目印の無いシナリオを見つける", () => {
    const shots = [
      { id: "home", route: "/", description: "d" },
      { id: "home--x", route: "/", name: "x", description: "d" },
    ];
    const none: Record<string, Scenario> = {};
    expect(checkScenarios(shots, none)).toEqual(["named shot home--x has no scenario"]);
    expect(checkScenarios(shots, { "home--x": {}, gone: {} })).toEqual([
      "scenario gone has no marker in docs/",
    ]);
  });
});

it("空白を含むスクリプトパスでも必須引数を検査する", () => {
  const work = fs.mkdtempSync(path.join(import.meta.dirname, "../.entry fixture-"));
  const script = path.join(import.meta.dirname, `.${path.basename(work)} capture-shots.ts`);
  fs.copyFileSync(path.join(import.meta.dirname, "capture-shots.ts"), script);
  try {
    const result = spawnSync(process.execPath, [script], {
      encoding: "utf-8",
      env: { ...process.env, FUNE_BIN: "" },
    });
    expect(result.status).toBe(1);
    expect(result.stderr).toContain("give the fune binary with --fune");
  } finally {
    fs.rmSync(script);
    fs.rmSync(work, { recursive: true, force: true });
  }
});

it.each(["development.md", "ja/development.md"])(
  "%s の撮影コマンドはリポジトリ直下の CLI を指す",
  (file) => {
    const docs = fs.readFileSync(new URL(`../../docs/${file}`, import.meta.url), "utf-8");
    const fune = /pnpm -C site shots -- --fune (\S+)`/.exec(docs)?.[1] ?? "";
    expect(parseArgs(["--fune", fune], {}).fune).toBe(path.resolve("../target/debug/fune"));
  },
);
