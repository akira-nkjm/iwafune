import { describe, expect, it } from "vitest";
import type { Op } from "@/api/types";
import { createdAttributeId } from "./param-ops";

describe("新しい属性の ID", () => {
  it("service が作った create_attribute の ID を使う（打った文字列そのものではない）", () => {
    const op = { op: "create_attribute", def: { id: "wheel_rpm" } } as unknown as Op;
    expect(createdAttributeId(op)).toBe("wheel_rpm");
    expect(createdAttributeId(null)).toBeNull();
    expect(createdAttributeId({ op: "remove_mode", id: "x" })).toBeNull();
  });
});
