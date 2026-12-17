import { describe, expect, it } from "vitest";
import { searchWithoutToken } from "./session-url";

describe("searchWithoutToken", () => {
  it("セッションを開けたら、token だけを消して残りの検索部分は残す", () => {
    expect(searchWithoutToken("?token=abc&view=tree", "ready")).toBe("view=tree");
    expect(searchWithoutToken("?token=abc", "ready")).toBe("");
  });

  it("通信の失敗で開けなかったときは、再読み込みで開き直せるよう token を残す（消さない）", () => {
    expect(searchWithoutToken("?token=abc", "offline")).toBeNull();
  });

  it("認証に失敗したときも消さない", () => {
    expect(searchWithoutToken("?token=abc", "unauthorized")).toBeNull();
  });

  it("token が無ければ何もしない", () => {
    expect(searchWithoutToken("?view=tree", "ready")).toBeNull();
    expect(searchWithoutToken("", "ready")).toBeNull();
  });
});
