// The access keys somebody makes for a coding assistant, and what one opens.

import {
  PEOPLE,
  Project,
  edit,
  entered,
  expect,
  kept,
  mailbox,
  mailing,
  named,
  serve,
  test,
} from "../support.mjs";

const HTTP = "\n[mcp]\nhttp = true\n";

const rows = (page) => page.locator(".grants .rows > li");
const secret = (page) => page.getByRole("textbox", { name: "Access key" });
const make = (page) => page.getByRole("button", { name: "Make the key" });
const banner = (page) => page.getByRole("banner");

// A server that lets assistants in, and `page` at the keys of a translator who
// was invited.
async function atKeys(page, serving) {
  const running = await serving(serve(new Project().configure(HTTP)));
  await entered(page, running, "--role=translator");
  await banner(page).getByRole("link", { name: "Access keys" }).click();
  await expect(page).toHaveURL(`${running.url}/keys`);
  await expect(page.getByRole("heading", { level: 1, name: "Access keys" })).toBeFocused();
  return running;
}

// What the tool `name` answers an assistant that carries `key`.
async function call(running, key, name, args) {
  const answer = await fetch(`${running.url}/mcp`, {
    method: "POST",
    headers: {
      accept: "application/json, text/event-stream",
      authorization: `Bearer ${key}`,
      "content-type": "application/json",
      "mcp-method": "tools/call",
      "mcp-name": name,
      "mcp-protocol-version": "2026-07-28",
    },
    body: JSON.stringify({
      jsonrpc: "2.0",
      id: 1,
      method: "tools/call",
      params: {
        name,
        arguments: args,
        _meta: {
          "io.modelcontextprotocol/protocolVersion": "2026-07-28",
          "io.modelcontextprotocol/clientCapabilities": {},
        },
      },
    }),
  });
  return { status: answer.status, body: await answer.text() };
}

test("somebody makes, copies and revokes a key, which opens the tools until then", async ({ page, serving }) => {
  const running = await atKeys(page, serving);
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: running.url });
  await expect(page.getByText("You have no keys.")).toBeVisible();
  await expect(page.getByText(`${running.url}/mcp`)).toBeVisible();
  // Translating is off in the project, so it is nothing to choose.
  await expect(page.getByRole("checkbox")).toHaveCount(1);
  await page.getByLabel("Name").fill("Laptop");
  await page.getByRole("checkbox", { name: "Add texts that are not there yet" }).check();
  await expect(page.getByLabel("Days it lasts")).toHaveValue("90");
  await make(page).click();

  await expect(secret(page)).toBeFocused();
  await expect(page.getByRole("status").filter({ hasText: "The key Laptop is made." })).toBeVisible();
  await expect(page.getByText("This key is shown only now, and not again.")).toBeVisible();
  const key = await secret(page).inputValue();
  expect(key).toMatch(/^reef_/);
  await page.getByRole("button", { name: "Copy the key" }).click();
  await expect(page.getByText("The key is copied.")).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(key);
  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page)).toContainText("May find and check texts, and add new ones.");
  await expect(rows(page)).toContainText("Never used.");
  await expect(rows(page)).toContainText("Works");

  // It is in no address, no storage and nothing the server says.
  await expect(page).toHaveURL(`${running.url}/keys`);
  expect(JSON.stringify(await kept(page))).not.toContain(key);
  expect(await page.evaluate(() => sessionStorage.length)).toBe(0);
  expect(running.said).not.toContain(key);

  const added = await call(running, key, "add", { key: "Close", text: "Close", catalog: "lang/en.json" });
  expect(added.status, added.body).toBe(200);
  expect(running.project.read("lang/en.json").Close, added.body).toBe("Close");

  // Done with, or read again, the page has it no more.
  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByLabel("Name")).toBeFocused();
  await expect(page.getByLabel("Name")).toHaveValue("");
  expect(await page.content()).not.toContain(key);
  await page.reload();
  await expect(rows(page)).toContainText("Last used");
  await expect(rows(page).locator("time").first()).toHaveAttribute("datetime", /^20\d\d-\d\d-\d\dT/);
  await expect(secret(page)).toHaveCount(0);

  // It asks once, and keeps it where that is the answer.
  const question = page.getByRole("dialog", { name: "Revoke the key Laptop?" });
  const revoke = page.getByRole("button", { name: "Revoke the key Laptop" });
  await revoke.click();
  await question.getByRole("button", { name: "Keep it" }).click();
  await expect(question).toBeHidden();
  await expect(revoke).toBeFocused();
  await revoke.click();
  await question.getByRole("button", { name: "Revoke it" }).click();
  await expect(page.getByText("The key Laptop is revoked.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Your keys" })).toBeFocused();
  await expect(page.getByText("You have no keys.")).toBeVisible();
  expect((await call(running, key, "search", { words: "Hello" })).status).toBe(401);
});

test("the server's refusal is said, and what was filled in stays", async ({ page, serving }) => {
  await atKeys(page, serving);
  const refused = page.getByRole("alert");
  await make(page).click();
  await expect(refused).toContainText("The key has no name");
  await page.getByLabel("Name").fill("Laptop");
  await page.getByLabel("Days it lasts").fill("400");
  await make(page).click();
  await expect(refused).toContainText("Have it last from 1 to 365 days.");
  await page.getByLabel("Days it lasts").fill("365");

  // Whoever signed in a while ago is asked to do so again, beside the form.
  const late = {
    status: 401,
    contentType: "application/problem+json",
    body: JSON.stringify({ detail: "You signed in too long ago.", todo: "Sign in again.", code: "REEF-AUTH-7" }),
  };
  await page.route("**/api/keys", (route) => (route.request().method() === "POST" ? route.fulfill(late) : route.continue()));
  await make(page).click();
  await expect(refused).toContainText("You signed in too long ago.");
  const again = refused.getByRole("link", { name: "Sign in in another tab" });
  const opened = page.waitForEvent("popup");
  await again.click();
  await expect((await opened).getByRole("heading", { name: "Sign in" })).toBeVisible();
  await expect(page.getByLabel("Name")).toHaveValue("Laptop");
  await page.unroute("**/api/keys");
  await make(page).click();
  await expect(rows(page)).toContainText("Laptop");
  await expect(refused).toHaveCount(0);
});

test("a key is made and revoked by the keyboard alone", async ({ page, serving }) => {
  const running = await atKeys(page, serving);
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("Name")).toBeFocused();
  await page.keyboard.type("Laptop");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Space");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(secret(page)).toBeFocused();
  await expect(rows(page)).toContainText("add new ones");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Done" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Revoke the key Laptop" })).toBeFocused();
  await page.keyboard.press("Enter");
  const question = page.getByRole("dialog", { name: "Revoke the key Laptop?" });
  await expect(question.getByRole("button", { name: "Keep it" })).toBeFocused();
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  // The key that was shown goes with it.
  await expect(secret(page)).toHaveCount(0);
  await expect(page.getByText("You have no keys.")).toBeVisible();
  await page.getByRole("combobox", { name: "Language" }).selectOption({ label: "Dutch" });
  await expect(page).toHaveURL(`${running.url}/queue/nl`);
});

test("what a key may do is offered to whoever may do it", async ({ page, serving }) => {
  const mail = await mailbox();
  const more = `${PEOPLE}[editor.people.di]\nemail = "di@example.test"\n`;
  const running = await serving(serve(new Project().configure(`${HTTP}translate = true\n${more}`), mailing(mail)));
  await named(page, running, mail, "cy");
  await page.goto(`${running.url}/keys`);
  await expect(page.getByRole("checkbox", { name: /engines translate, which may cost money/ })).toBeVisible();
  await expect(page.getByRole("checkbox")).toHaveCount(2);
  await page.context().clearCookies();
  await named(page, running, mail, "di");
  await page.goto(`${running.url}/keys`);
  await expect(make(page)).toBeVisible();
  await expect(page.getByRole("checkbox")).toHaveCount(0);
  mail.close();
});

test("where no assistant is served there is no way to the page, and it says why", async ({ page, serving }) => {
  const running = await serving(serve(new Project()));
  await entered(page, running, "--role=translator");
  await expect(banner(page).getByRole("link", { name: "Access keys" })).toHaveCount(0);
  await page.goto(`${running.url}/keys`);
  await expect(page.getByText("This project lets no assistant in over the network.")).toBeVisible();
  await expect(make(page)).toHaveCount(0);

  const { url } = await serving(edit(new Project()));
  await page.goto(`${url}/keys`);
  await expect(page.getByText("There are no keys here")).toBeVisible();
});

test("a key the browser does not copy is selected, and a refused revocation is said", async ({ page, serving }) => {
  await page.addInitScript(() => {
    navigator.clipboard.writeText = () => Promise.reject(new Error("not allowed"));
  });
  await atKeys(page, serving);
  await page.getByLabel("Name").fill("Laptop");
  await make(page).click();
  await page.getByRole("button", { name: "Copy the key" }).click();
  await expect(page.getByText("The browser did not copy it.")).toBeVisible();
  const selected = (field) => field.value.slice(field.selectionStart, field.selectionEnd) === field.value;
  expect(await secret(page).evaluate(selected)).toBe(true);
  await page.getByRole("button", { name: "Revoke the key Laptop" }).click();
  // Signed out in another tab.
  await page.context().clearCookies();
  await page.getByRole("button", { name: "Revoke it" }).click();
  await expect(page.locator(".grants").getByRole("alert").first()).toContainText("Sign in in another tab");
  await expect(page.getByText("The key Laptop is revoked.")).toHaveCount(0);
});
