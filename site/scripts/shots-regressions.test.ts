import { describe, expect, it } from "vitest";
import { findMarkers, parseMarker } from "../src/lib/shots.ts";
import { consoleCommands } from "./shots/commands.ts";

describe("撮影用の文書", () => {
  it("CRLF の console ブロックからコマンドを読む", () => {
    expect(consoleCommands(" \r\n```console\r\n$ fune init sat\r\n```\r\n")).toEqual([
      "fune init sat",
    ]);
  });

  it.each(["//localhost:1234/", "/\\localhost:1234/"])(
    "別オリジンになり得るルート %s を拒む",
    (route) => {
      expect(parseMarker(`screenshot: ${route} — Example`)).toBeNull();
    },
  );

  it("ホスト付きのルート（仮のホストと同じ名前でも）を拒む", () => {
    expect(parseMarker("screenshot: //gui.invalid/ — Example")).toBeNull();
    expect(parseMarker("screenshot: /design/components — Example")?.route).toBe(
      "/design/components",
    );
  });

  it("HTML コメントの中のフェンス行でコードブロックを開始しない", () => {
    const markdown = [
      "<!--",
      "```",
      "-->",
      "<!-- screenshot: /visible — Outside code -->",
      "```",
      "<!-- screenshot: /hidden — Inside code -->",
      "```",
    ].join("\n");
    expect(findMarkers(markdown).map(({ route }) => route)).toEqual(["/visible"]);
  });

  it.each(["`", "~"])("開始フェンスより短い %s の行を閉じフェンスとして扱わない", (char) => {
    const markdown = [
      char.repeat(4),
      char.repeat(3),
      "<!-- screenshot: /hidden — Inside code -->",
      char.repeat(5),
      "<!-- screenshot: /visible — Outside code -->",
    ].join("\n");
    expect(findMarkers(markdown).map(({ route }) => route)).toEqual(["/visible"]);
  });
});
