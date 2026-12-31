import { expect } from "@playwright/test";
import { test } from "./fixtures";

test("3D layout: turning a joint is a view only, and the placement can be edited again at the written pose", async ({
  page,
  gui,
}) => {
  await gui.open(gui.sidebar.getByTestId("nav-layout"));
  await gui.main
    .getByRole("complementary", { name: "Parts tree" })
    .getByText("SAP_PY", { exact: true })
    .click();
  const writes: string[] = [];
  page.on("request", (r) => {
    if (r.method() !== "GET") writes.push(r.url());
  });
  const section = gui.main.getByRole("region", { name: "Joint angle (view only)" });
  const slider = section.getByRole("slider", { name: "Joint angle" });
  await expect(slider).toHaveAttribute("min", "-90");
  await expect(slider).toHaveAttribute("max", "90");
  await expect(slider).toHaveValue("0");

  await slider.fill("45");
  await expect(section.getByRole("status")).toHaveText("45°");
  const notice = gui.main.getByText(/^Showing SAP_PY 45°/);
  await expect(notice).toBeVisible();

  await gui.main.getByRole("button", { name: "Back to the written pose" }).click();
  await expect(notice).toBeHidden();
  await expect(slider).toHaveValue("0");
  expect(writes).toEqual([]);
});
