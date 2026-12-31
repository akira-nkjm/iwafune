import { expect, it } from "vitest";
import type { JointView } from "@/api/types";
import {
  appliesTo,
  initialJointForm,
  jointCommand,
  removeJointCommand,
  sameJointForm,
} from "./joint-form";

const tracking: JointView = {
  law: "sun_tracking",
  axis: "0 1 0",
  track: "1 0 0",
  range: "-170 .. 170 deg",
};

it("関節が無いときの欄は空、あるときは API の書き方のまま入る", () => {
  expect(initialJointForm(undefined)).toEqual({
    axis: "",
    law: "",
    track: "",
    angle: "",
    range: "",
    maxRate: "",
  });
  expect(initialJointForm({ ...tracking, max_rate: "1 deg/s" })).toEqual({
    axis: "0 1 0",
    law: "sun_tracking",
    track: "1 0 0",
    angle: "",
    range: "-170 .. 170 deg",
    maxRate: "1 deg/s",
  });
});

it("軸か則が空の間は引数を作らない", () => {
  const form = initialJointForm(tracking);
  expect(jointCommand("SAP", { ...form, axis: " " })).toBeNull();
  expect(jointCommand("SAP", { ...form, law: "" })).toBeNull();
});

it("追尾の則は向ける方向だけ、固定の則は角度だけを送る（則に関係しない欄は送らない）", () => {
  const form = {
    axis: "0 1 0",
    law: "sun_tracking",
    track: "1 0 0",
    angle: "30 deg",
    range: "",
    maxRate: "1 deg/s",
  };
  expect(jointCommand("SAP", form)).toEqual({
    command: "part_joint",
    part: "SAP",
    axis: "0 1 0",
    law: "sun_tracking",
    track: "1 0 0",
    angle: null,
    range: "",
    max_rate: "1 deg/s",
    remove: false,
  });
  expect(jointCommand("SAP", { ...form, law: "fixed", range: "-90 .. 90 deg" })).toEqual({
    command: "part_joint",
    part: "SAP",
    axis: "0 1 0",
    law: "fixed",
    track: null,
    angle: "30 deg",
    range: "-90 .. 90 deg",
    max_rate: "1 deg/s",
    remove: false,
  });
});

it("則で使う欄が変わる", () => {
  expect(appliesTo("sun_tracking")).toEqual({ track: true, angle: false });
  expect(appliesTo("station_tracking")).toEqual({
    track: true,
    angle: false,
  });
  expect(appliesTo("fixed")).toEqual({ track: false, angle: true });
  expect(appliesTo("")).toEqual({ track: false, angle: false });
});

it("外す引数は部品と remove だけ", () => {
  expect(removeJointCommand("SAP")).toEqual({ command: "part_joint", part: "SAP", remove: true });
});

it("欄の比較", () => {
  const a = initialJointForm(tracking);
  expect(sameJointForm(a, { ...a })).toBe(true);
  expect(sameJointForm(a, { ...a, range: "" })).toBe(false);
  expect(sameJointForm(a, { ...a, maxRate: "1 deg/s" })).toBe(false);
});
