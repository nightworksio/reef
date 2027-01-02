// The passkeys somebody adds, and signs in with from then on. The browser has an
// authenticator of its own here, which answers as a device does.

import { Project, device, edit, entered, expect, serve, test } from "../support.mjs";

const OFFERED = '\n[editor]\nauth = ["invite", "passkey"]\n';

const rows = (page) => page.locator(".grants .rows > li");
const banner = (page) => page.getByRole("banner");
const add = (page) => page.getByRole("button", { name: "Add a passkey" });
const enter = (page) => page.getByRole("button", { name: "Sign in with a passkey" });

// A server that offers passkeys, and `page` at those of a translator who was
// invited.
async function atPasskeys(page, serving) {
  const running = await serving(serve(new Project().configure(OFFERED)));
  await entered(page, running, "--role=translator");
  await banner(page).getByRole("link", { name: "Passkeys" }).click();
  await expect(page).toHaveURL(`${running.url}/passkeys`);
  await expect(page.getByRole("heading", { level: 1, name: "Passkeys" })).toBeFocused();
  return running;
}

test("somebody adds a passkey, signs in with it, and removes it", async ({ page, serving }) => {
  const held = await device(page);
  const running = await atPasskeys(page, serving);
  await expect(page.getByText("You have no passkeys.")).toBeVisible();
  // Without a name none is made, which the device would show for nothing.
  await add(page).click();
  await expect(page.getByRole("alert")).toContainText("The passkey has no name");
  expect(await held.passkeys()).toBe(0);

  await page.getByLabel("Name").fill("Laptop");
  await add(page).click();
  await expect(page.getByRole("status").filter({ hasText: "The passkey Laptop is added." })).toBeVisible();
  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page)).toContainText("Never used.");
  await expect(page.getByLabel("Name")).toHaveValue("");
  expect(await held.passkeys()).toBe(1);
  // The same device takes no second one.
  await page.getByLabel("Name").fill("Again");
  await add(page).click();
  await expect(page.getByRole("alert")).toContainText("has a passkey of yours for this editor already");

  await banner(page).getByRole("button", { name: "Sign out" }).click();
  await enter(page).click();
  await expect(page).toHaveURL(`${running.url}/queue/nl`);
  await expect(banner(page)).toContainText("Eve");
  await banner(page).getByRole("link", { name: "Passkeys" }).click();
  await expect(rows(page)).toContainText("Last used");

  const remove = page.getByRole("button", { name: "Remove the passkey Laptop" });
  await remove.click();
  const question = page.getByRole("dialog", { name: "Remove the passkey Laptop?" });
  await question.getByRole("button", { name: "Keep it" }).click();
  await expect(remove).toBeFocused();
  await remove.click();
  await question.getByRole("button", { name: "Remove it" }).click();
  await expect(page.getByRole("status").filter({ hasText: "The passkey Laptop is removed." })).toBeVisible();

  // It had signed them in, so that is over too, and it signs in nobody.
  await page.goto(running.url);
  await enter(page).click();
  await expect(page.getByRole("alert")).toContainText("This passkey signs nobody in here.");
  await expect(enter(page)).toBeVisible();
});

test("a device that does not know who is there signs nobody in", async ({ page, serving }) => {
  const held = await device(page);
  const running = await atPasskeys(page, serving);
  await page.getByLabel("Name").fill("Laptop");
  await add(page).click();
  await expect(rows(page)).toHaveCount(1);
  await banner(page).getByRole("button", { name: "Sign out" }).click();
  await held.knows(false);
  await enter(page).click();
  await expect(page.getByRole("alert")).toContainText("No passkey was used");
  await held.knows(true);
  await enter(page).click();
  await expect(page).toHaveURL(`${running.url}/queue/nl`);
});

test("a browser that has no passkeys says so, and where there are none the page does", async ({ page, serving }) => {
  await page.addInitScript(() => {
    delete window.PublicKeyCredential;
  });
  const running = await atPasskeys(page, serving);
  await page.getByLabel("Name").fill("Laptop");
  await add(page).click();
  await expect(page.getByRole("alert")).toContainText("This browser cannot use a passkey here.");
  await expect(page.getByText("You have no passkeys.")).toBeVisible();

  const without = await serving(serve(new Project()));
  await page.goto(`${without.url}/sign-in`);
  await expect(page.getByText("Were you sent an invite?")).toBeVisible();
  await expect(enter(page)).toHaveCount(0);
  await entered(page, without, "--role=translator");
  await expect(banner(page).getByRole("link", { name: "Passkeys" })).toHaveCount(0);
  await page.goto(`${without.url}/passkeys`);
  await expect(page.getByText("This project signs nobody in by a passkey.")).toBeVisible();
  const alone = await serving(edit(new Project()));
  await page.goto(`${alone.url}/passkeys`);
  await expect(page.getByText("There are no passkeys here")).toBeVisible();
  expect(running.url).not.toBe(without.url);
});
