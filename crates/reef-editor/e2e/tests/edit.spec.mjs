// `reef edit`: the editor of a project on this machine, with no sign-in.

import { Project, edit, expect, message, standing, test } from "../support.mjs";

const translation = (page) => page.getByRole("textbox", { name: "Translation" });

test("a translation is saved into its file", async ({ page, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  await page.goto(url);
  await expect(page).toHaveURL(`${url}/queue/nl`);
  await expect(page.getByRole("heading", { name: "Dutch nl" })).toBeVisible();
  await expect(page.getByRole("button", { name: "Sign out" })).toHaveCount(0);
  await page.getByRole("link", { name: /^Bye/ }).click();
  await expect(translation(page)).toBeFocused();
  await translation(page).fill("Doei");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(standing(page)).toHaveText("Saved. It is reviewed now.");
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Hallo", Bye: "Doei" });

  // The queue says so without being read again.
  await page.getByRole("link", { name: "All messages" }).click();
  const row = page.getByRole("link", { name: /^Bye/ });
  await expect(row).toContainText("Doei");
  await expect(row).toContainText("reviewed");
  await expect(row).toBeFocused();
});

test("what the checks find is said before anything is saved", async ({ page, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  await page.goto(message(url, "nl", "lang/nl.json", "Paid on :date"));
  await translation(page).fill("Betaald");
  await expect(translation(page)).toHaveAccessibleDescription("Put right: `:date` is missing");
  await expect(translation(page)).toHaveAttribute("aria-invalid", "true");
  await expect(standing(page)).toHaveText("Not saved yet. 1 problem to put right.");
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Hallo" });
  await page.getByRole("button", { name: "Save" }).click();
  await expect(standing(page)).toHaveText("Not saved. 1 problem to put right.");
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Hallo" });

  await translation(page).fill("Betaald op :date");
  await expect(standing(page)).toHaveText("Not saved yet. The checks find nothing wrong.");
  await expect(translation(page)).toHaveAttribute("aria-invalid", "false");
});

test("a save of what somebody else changed keeps the text and shows both", async ({ page, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  await expect(translation(page)).toHaveValue("Hallo");
  await translation(page).fill("Hoi");
  project.write("lang/nl.json", { Hello: "Goedendag" });
  await page.getByRole("button", { name: "Save" }).click();

  const changed = page.getByRole("region", { name: "This message changed while you were typing" });
  await expect(changed).toContainText("Goedendag");
  await expect(translation(page)).toHaveValue("Hoi");
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Goedendag" });

  // Saved again, now that both were seen, it is theirs that stands.
  await page.getByRole("button", { name: "Save" }).click();
  await expect(standing(page)).toContainText("Saved.");
  await expect(changed).toHaveCount(0);
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Hoi" });
});

test("a message is found, translated and left with the keyboard alone", async ({ page, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  await page.goto(url);
  const find = page.getByRole("searchbox", { name: "Find" });
  await expect(find).toBeFocused();
  await expect(page.locator(".row")).toHaveCount(6);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("ArrowDown");
  await expect(page.locator(".row").nth(1)).toBeFocused();
  await page.keyboard.press("ArrowUp");
  await page.keyboard.press("ArrowUp");
  await expect(find).toBeFocused();
  await page.keyboard.type("sign");
  await expect(page.locator(".row")).toHaveCount(1);
  await page.keyboard.press("ArrowDown");
  await page.keyboard.press("Enter");
  await expect(translation(page)).toBeFocused();
  await page.keyboard.type("Uitloggen");
  await page.keyboard.press("Control+Enter");
  await expect(standing(page)).toContainText("Saved.");
  await expect(translation(page)).toBeFocused();
  expect(project.read("lang/nl.json")["Sign out"]).toBe("Uitloggen");
});

test("the messages before and after are a key away, and what was typed stays", async ({ page, serving }) => {
  const { url } = await serving(edit(new Project()));
  await page.goto(`${url}/queue/nl?state=missing`);
  await page.getByRole("link", { name: /^Paid on/ }).click();
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Paid on :date");
  await translation(page).fill("Betaald op :date");
  await page.keyboard.press("Alt+ArrowDown");
  await expect(page.getByRole("heading", { level: 1 })).toHaveText("Sign out");
  await expect(translation(page)).toBeFocused();
  await page.keyboard.press("Alt+ArrowUp");
  await expect(translation(page)).toHaveValue("Betaald op :date");
  await expect(standing(page)).toContainText("Not saved yet.");
  // Before it, the queue has none that is missing.
  await expect(page.getByRole("link", { name: "Previous" })).toHaveCount(0);

  await page.getByRole("link", { name: "All messages" }).click();
  await expect(page).toHaveURL(`${url}/queue/nl?state=missing`);
  await expect(page.getByRole("link", { name: /^Paid on/ })).toContainText("not saved");
});

test("no shortcut acts while an input method is composing", async ({ page, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  await translation(page).fill("Doei");
  const pressed = (isComposing) =>
    translation(page).evaluate((field, isComposing) => {
      const press = { key: "Enter", ctrlKey: true, bubbles: true, cancelable: true, isComposing };
      return field.dispatchEvent(new KeyboardEvent("keydown", press));
    }, isComposing);
  // Left alone, and so not kept from the field either.
  expect(await pressed(true)).toBe(true);
  await expect(standing(page)).toContainText("Not saved yet.");
  expect(project.read("lang/nl.json")).toEqual({ Hello: "Hallo" });
  expect(await pressed(false)).toBe(false);
  await expect(standing(page)).toContainText("Saved.");
});

test("a language written from right to left reads so, with each of its plurals", async ({ page, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  await page.goto(url);
  await page.getByRole("combobox", { name: "Language" }).selectOption({ label: "Arabic" });
  await expect(page).toHaveURL(`${url}/queue/ar`);
  await expect(page.locator(".row .translation", { hasText: "مرحبا" })).toHaveAttribute("dir", "rtl");
  await page.getByRole("link", { name: /in your cart/ }).click();

  const plurals = ["Zero", "One", "Two", "Few", "Many", "Other"];
  const fields = page.getByRole("textbox");
  await expect(fields).toHaveCount(plurals.length);
  await fields.first().fill("شيء");
  await expect(standing(page)).toContainText("5 texts still to write.");
  await expect(fields.last()).toHaveAttribute("aria-invalid", "false");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(fields.last()).toHaveAttribute("aria-invalid", "true");
  for (const [at, plural] of plurals.entries()) {
    const field = page.getByRole("textbox", { name: plural, exact: true });
    await expect(field).toHaveAttribute("dir", "rtl");
    await expect(field).toHaveAttribute("lang", "ar");
    await expect(field).toHaveCSS("direction", "rtl");
    await field.fill(`{{count}} عنصر ${at}`);
  }
  await expect(page.locator(".text").first()).toHaveAttribute("dir", "ltr");
  await expect(page.locator(".text").first()).toHaveAttribute("lang", "en");
  await page.getByRole("button", { name: "Save" }).click();
  await expect(standing(page)).toContainText("Saved.");
  expect(Object.keys(project.read("app/ar.json"))).toHaveLength(plurals.length);
});

test("a language chosen before the first page went on to its own stays chosen", async ({ page, serving }) => {
  // The page goes on to the first language at the next frame, which comes late here.
  await page.addInitScript(() => {
    const frame = window.requestAnimationFrame.bind(window);
    window.requestAnimationFrame = (then) => setTimeout(() => frame(then), 1_000);
  });
  const { url } = await serving(edit(new Project()));
  await page.goto(url);
  await page.getByRole("combobox", { name: "Language" }).selectOption({ label: "Arabic" });
  await expect(page).toHaveURL(`${url}/queue/ar`);
  await page.waitForTimeout(1_500);
  await expect(page).toHaveURL(`${url}/queue/ar`);
});

test("a translation is moved to a state the workflow has, once it is saved", async ({ page, serving }) => {
  const { url } = await serving(edit(new Project()));
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  const reviewed = page.getByRole("button", { name: "reviewed" });
  await translation(page).fill("Hoi");
  await expect(reviewed).toHaveAttribute("aria-disabled", "true");
  await page.getByRole("button", { name: "Discard changes" }).click();
  await expect(translation(page)).toHaveValue("Hallo");
  await reviewed.click();
  await expect(standing(page)).toHaveText("Saved. It is reviewed now.");
  await expect(page.getByRole("button", { name: "approved" })).toBeVisible();
});

test("what a catalog holds is shown as text and never run", async ({ page, serving }) => {
  const { url } = await serving(edit(new Project()));
  let asked = false;
  page.on("dialog", (dialog) => {
    asked = true;
    return dialog.dismiss();
  });
  await page.goto(`${url}/queue/nl?find=img`);
  await page.getByRole("link", { name: /<img/ }).click();
  await expect(page.locator(".text")).toHaveText("<img src=x onerror=alert(1)>");
  await expect(page.locator("img")).toHaveCount(0);
  expect(asked).toBe(false);
});

test("the queue is narrowed by state and by words, and names what is held back", async ({ page, serving }) => {
  const apart = [
    { key: "Hello", state: "machine" },
    { key: "Hello", state: "reviewed" },
  ];
  const project = new Project({
    ".reef/state/nl/lang/nl.json.jsonl": apart.map((one) => `${JSON.stringify(one)}\n`).join(""),
    ".reef/state/nl/app/nl.json.jsonl": "{\n",
  });
  const { url } = await serving(edit(project));
  await page.goto(url);
  await expect(page.getByText("1 in conflict")).toBeVisible();
  await expect(page.getByText("1 not read")).toBeVisible();
  await page.getByText("1 in conflict").click();
  await expect(page.getByRole("button", { name: "Settle it so" })).toHaveCount(2);

  const states = page.getByRole("group", { name: "Where they stand" });
  await states.getByRole("button", { name: "missing 4" }).click();
  await expect(page.locator(".row")).toHaveCount(4);
  await expect(page).toHaveURL(`${url}/queue/nl?state=missing`);
  await page.getByRole("searchbox", { name: "Find" }).fill("paid");
  await expect(page.locator(".row")).toHaveCount(1);
  await expect(page.locator(".count")).toHaveText("1 message.");
  await page.reload();
  await expect(page.locator(".row")).toHaveCount(1);

  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  await expect(page.getByRole("heading", { name: "Two branches moved this message apart" })).toBeVisible();
  await expect(translation(page)).not.toBeEditable();
  await expect(page.getByRole("button", { name: "Save" })).toHaveCount(0);
});

test("a server that is gone is said in words, and the text stays", async ({ page, serving }) => {
  const running = await serving(edit(new Project()));
  await page.goto(message(running.url, "nl", "lang/nl.json", "Bye"));
  await translation(page).fill("Doei");
  await running.stop();
  await page.getByRole("button", { name: "Save" }).click();
  await expect(page.getByRole("alert")).toContainText("Reef does not answer.");
  await expect(translation(page)).toHaveValue("Doei");
});

test("a project on this machine is translated also where the browser says it is offline", async ({ page, serving }) => {
  const { url, project } = await serving(edit(new Project()));
  await page.addInitScript(() => {
    Object.defineProperty(Navigator.prototype, "onLine", { get: () => false });
  });
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  await translation(page).fill("Doei");
  await page.keyboard.press("Control+Enter");
  await expect(standing(page)).toContainText("Saved.");
  expect(project.read("lang/nl.json").Bye).toBe("Doei");
});
