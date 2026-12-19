import { expect, it } from "vitest";
import { withAttachment } from "./attachments";

it("同じ ID の付け所は 1 つにまとめる", () => {
  const a = { id: "card:X::PWR@left@40", side: "left", offset: 40 } as const;
  const once = withAttachment(undefined, a);
  expect(withAttachment(once, { ...a })).toEqual([a]);
  expect(withAttachment(once, { ...a, id: "card:X::DATA@left@40" })).toHaveLength(2);
});
