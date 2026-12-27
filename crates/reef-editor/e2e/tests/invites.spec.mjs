// The invites an admin sees, makes and revokes, and the names of whom they let
// in.

import {
  PEOPLE,
  Project,
  edit,
  entered,
  expect,
  kept,
  mailbox,
  mailing,
  message,
  named,
  serve,
  standing,
  test as base,
} from "../support.mjs";

// `served(more)` is a server whose reef.toml names people, and its mail.
const test = base.extend({
  served: async ({ serving }, use) => {
    const mails = [];
    await use(async (people = PEOPLE) => {
      const mail = await mailbox();
      mails.push(mail);
      return [await serving(serve(new Project().configure(people), mailing(mail))), mail];
    });
    for (const mail of mails) mail.close();
  },
});

const rows = (page) => page.locator(".invites .rows > li");
const link = (page) => page.getByRole("textbox", { name: "Invite link" });
const make = (page) => page.getByRole("button", { name: "Make the invite" });
const banner = (page) => page.getByRole("banner");
const translation = (page) => page.getByRole("textbox", { name: "Translation" });

async function toInvites(page, running) {
  await banner(page).getByRole("link", { name: "Invites" }).click();
  await expect(page).toHaveURL(`${running.url}/invites`);
  await expect(page.getByRole("heading", { level: 1, name: "Invites" })).toBeFocused();
}

test("an admin makes, copies and revokes an invite, and its link lets its person in", async ({ browser, page, served }) => {
  const [running, mail] = await served();
  await page.context().grantPermissions(["clipboard-read", "clipboard-write"], { origin: running.url });
  await named(page, running, mail, "ada");
  await toInvites(page, running);
  await expect(page.getByText("Nobody was invited yet.")).toBeVisible();

  await page.getByLabel("Name").fill("Eve");
  await expect(page.getByRole("checkbox", { name: "Arabic" })).toBeVisible();
  await page.getByRole("checkbox", { name: "Dutch" }).check();
  await page.getByRole("checkbox", { name: "reviewer" }).check();
  await expect(page.getByLabel("Days it stands")).toHaveValue("30");
  await page.getByLabel("Days it stands").fill("7");
  await make(page).click();

  await expect(link(page)).toBeFocused();
  await expect(page.getByRole("status").filter({ hasText: "The invite of Eve is made." })).toBeVisible();
  await expect(page.getByText("This link is shown only now, and not again.")).toBeVisible();
  const made = await link(page).inputValue();
  expect(made).toContain(`${running.url}/invite#`);
  await page.getByRole("button", { name: "Copy the link" }).click();
  await expect(page.getByText("The link is copied.")).toBeVisible();
  expect(await page.evaluate(() => navigator.clipboard.readText())).toBe(made);

  await expect(rows(page)).toHaveCount(1);
  await expect(rows(page)).toContainText("reviewer in Dutch");
  await expect(rows(page)).toContainText("Made by ada");
  await expect(rows(page)).toContainText("Stands");

  // It is in no address, no storage and nothing the server says.
  const token = made.split("#")[1];
  await expect(page).toHaveURL(`${running.url}/invites`);
  expect(JSON.stringify(await kept(page))).not.toContain(token);
  expect(await page.evaluate(() => sessionStorage.length)).toBe(0);
  expect(running.said).not.toContain(token);

  const theirs = await browser.newContext();
  const eve = await theirs.newPage();
  await eve.goto(made);
  await expect(eve.getByRole("heading", { name: "Sign in as Eve?" })).toBeVisible();
  await eve.getByRole("button", { name: "Sign in" }).click();
  await expect(eve).toHaveURL(`${running.url}/queue/nl`);
  await expect(banner(eve)).toContainText("Eve");
  await expect(banner(eve)).not.toContainText("invite-");

  // Done with, or read again, the page has it no more.
  await page.getByRole("button", { name: "Done" }).click();
  await expect(page.getByLabel("Name")).toBeFocused();
  await expect(page.getByLabel("Name")).toHaveValue("");
  expect(await page.content()).not.toContain(token);
  await page.reload();
  await expect(rows(page)).toHaveCount(1);
  await expect(link(page)).toHaveCount(0);

  // It asks once, and keeps it where that is the answer.
  const question = page.getByRole("dialog", { name: "Revoke the invite of Eve?" });
  await page.getByRole("button", { name: "Revoke the invite of Eve" }).click();
  await question.getByRole("button", { name: "Keep it" }).click();
  await expect(question).toBeHidden();
  await expect(page.getByRole("button", { name: "Revoke the invite of Eve" })).toBeFocused();
  await page.getByRole("button", { name: "Revoke the invite of Eve" }).click();
  await question.getByRole("button", { name: "Revoke it" }).click();
  await expect(page.getByText("The invite of Eve is revoked.")).toBeVisible();
  await expect(page.getByRole("heading", { name: "Who was invited" })).toBeFocused();
  await expect(rows(page)).toContainText("Revoked");
  await expect(page.getByRole("button", { name: /^Revoke the invite/ })).toHaveCount(0);

  await eve.goto(running.url);
  await expect(eve.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await eve.goto(made);
  await expect(eve.getByRole("heading", { name: "This link signs nobody in" })).toBeVisible();
  await theirs.close();
});

test("the server's refusal is said, and what was filled in stays", async ({ page, served }) => {
  const [running, mail] = await served();
  await named(page, running, mail, "ada");
  await toInvites(page, running);
  const refused = page.getByRole("alert");
  await make(page).click();
  await expect(refused).toContainText("An invite names who it is for, in up to 100 characters.");
  await page.getByLabel("Name").fill("Eve");
  await make(page).click();
  await expect(refused).toContainText("An invite gives a role wherever it opens.");
  await page.getByRole("checkbox", { name: "Every language" }).check();
  await expect(page.getByRole("checkbox", { name: "Dutch" })).toHaveCount(0);
  await page.getByRole("checkbox", { name: "translator" }).check();
  await page.getByLabel("Days it stands").fill("400");
  await make(page).click();
  await expect(refused).toContainText("An invite stands from 1 to 365 days.");
  await expect(page.getByLabel("Name")).toHaveValue("Eve");
  await expect(page.getByRole("checkbox", { name: "translator" })).toBeChecked();
  await expect(page.getByText("Nobody was invited yet.")).toBeVisible();
  await page.getByLabel("Days it stands").fill("365");
  await make(page).click();
  await expect(rows(page)).toContainText("translator in every language");
  await expect(refused).toHaveCount(0);
});

test("an invite is made and revoked by the keyboard alone", async ({ page, served }) => {
  const [running, mail] = await served();
  await named(page, running, mail, "ada");
  await banner(page).getByRole("link", { name: "Invites" }).focus();
  await page.keyboard.press("Enter");
  await expect(page.getByRole("heading", { level: 1, name: "Invites" })).toBeFocused();
  await page.keyboard.press("Tab");
  await expect(page.getByLabel("Name")).toBeFocused();
  await page.keyboard.type("Eve");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("checkbox", { name: "Every language" })).toBeFocused();
  await page.keyboard.press("Space");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("checkbox", { name: "admin" })).toBeFocused();
  await page.keyboard.press("Space");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(link(page)).toBeFocused();
  await expect(rows(page)).toContainText("admin in every language");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Tab");
  await expect(page.getByRole("button", { name: "Done" })).toBeFocused();
  await page.keyboard.press("Enter");
  await expect(page.getByLabel("Name")).toBeFocused();
  await page.getByRole("button", { name: "Revoke the invite of Eve" }).focus();
  await page.keyboard.press("Enter");
  const question = page.getByRole("dialog", { name: "Revoke the invite of Eve?" });
  await expect(question.getByRole("button", { name: "Keep it" })).toBeFocused();
  await page.keyboard.press("Escape");
  await expect(question).toBeHidden();
  await expect(rows(page)).toContainText("Stands");
  await page.keyboard.press("Enter");
  await page.keyboard.press("Tab");
  await page.keyboard.press("Enter");
  await expect(rows(page)).toContainText("Revoked");
  // And on to a language, of which none is chosen here.
  await page.getByRole("combobox", { name: "Language" }).selectOption({ label: "Dutch" });
  await expect(page).toHaveURL(`${running.url}/queue/nl`);
  await expect(page.getByRole("combobox", { name: "Language" })).toHaveValue("nl");
});

test("a question that is answered gives the focus back, also where the list was drawn anew", async ({ page, served }) => {
  const [running, mail] = await served();
  await named(page, running, mail, "ada");
  await page.goto(`${running.url}/invites`);
  const making = async (name) => {
    await page.getByLabel("Name").fill(name);
    await page.getByRole("checkbox", { name: "Every language" }).check();
    await page.getByRole("checkbox", { name: "translator" }).check();
    await make(page).click();
    await page.getByRole("button", { name: "Done" }).click();
  };
  await making("Eve");
  await expect(rows(page)).toHaveCount(1);
  let answer;
  const held = new Promise((resolve) => (answer = resolve));
  await page.route("**/api/invites", async (route) => {
    if (route.request().method() === "GET") await held;
    await route.continue();
  });
  await making("Bob");
  const revoke = page.getByRole("button", { name: "Revoke the invite of Eve" });
  await revoke.click();
  const question = page.getByRole("dialog", { name: "Revoke the invite of Eve?" });
  await expect(question).toBeVisible();
  answer();
  await expect(rows(page)).toHaveCount(2);
  await page.keyboard.press("Escape");
  await expect(question).toBeHidden();
  await expect(revoke).toBeFocused();
});

test("an admin of one language gives what is theirs there and nothing else", async ({ page, served }) => {
  const [running, mail] = await served();
  running.invite("--name", "Fay", "--locale", "ar=translator");
  await named(page, running, mail, "bo");
  await toInvites(page, running);
  await expect(page.getByRole("checkbox", { name: "Dutch" })).toBeChecked();
  for (const name of ["Every language", "Arabic"]) {
    await expect(page.getByRole("checkbox", { name })).toHaveCount(0);
  }
  await expect(page.getByText("Nobody was invited yet.")).toBeVisible();
});

test("whoever may not invite has no way to the page, and is told why", async ({ page, served, serving }) => {
  const [running, mail] = await served();
  await named(page, running, mail, "cy");
  await expect(banner(page).getByRole("link", { name: "Reef" })).toBeVisible();
  await expect(banner(page).getByRole("link", { name: "Invites" })).toHaveCount(0);
  await page.goto(`${running.url}/invites`);
  await expect(page.getByText("You may not invite anybody.")).toBeVisible();
  await expect(make(page)).toHaveCount(0);

  // Nor an admin who was invited.
  await page.context().clearCookies();
  await entered(page, running, "--role=admin");
  await page.goto(`${running.url}/invites`);
  await expect(page.getByText("You may not invite anybody.")).toBeVisible();

  // Nor one of a project that offers no invites.
  await page.context().clearCookies();
  const [links, box] = await served(PEOPLE.replace(', "invite"', ""));
  await named(page, links, box, "ada");
  await expect(banner(page).getByRole("link", { name: "Invites" })).toHaveCount(0);
  await page.goto(`${links.url}/invites`);
  await expect(page.getByText("This project lets nobody in by an invite.")).toBeVisible();

  // Nor anybody where nobody signs in.
  const { url } = await serving(edit(new Project()));
  await page.goto(`${url}/invites`);
  await expect(page.getByText("There is nobody to invite here")).toBeVisible();
  await expect(page).toHaveURL(`${url}/invites`);
});

test("what somebody did is by their name, for everybody and after their invite ended", async ({ browser, page, served }) => {
  const [running, mail] = await served();
  const theirs = await browser.newContext();
  const eve = await theirs.newPage();
  await entered(eve, running, "--role=reviewer");
  const bye = message(running.url, "nl", "lang/nl.json", "Bye");
  await eve.goto(bye);
  await translation(eve).fill("Doei");
  await eve.keyboard.press("Control+Enter");
  await expect(standing(eve)).toContainText("Saved.");
  await eve.locator("details.part summary", { hasText: "Comments" }).click();
  await eve.getByLabel("Add a comment").fill("Or is it too short?");
  await eve.getByRole("button", { name: "Comment", exact: true }).click();
  await expect(eve.locator("details.part", { hasText: "Comments" }).locator("li b")).toHaveText("Eve");
  await theirs.close();

  const [listed] = running.invite("--list").split("\n");
  running.invite("--revoke", listed.split(" ")[0]);
  await named(page, running, mail, "cy");
  await page.goto(bye);
  for (const name of ["Comments", "History"]) {
    await page.locator("details.part summary", { hasText: name }).click();
  }
  await expect(page.locator("details.part", { hasText: "Comments" }).locator("li b")).toHaveText("Eve");
  await expect(page.locator("details.part", { hasText: "History" })).toContainText("Eve wrote it");
  await expect(page.locator("main")).not.toContainText("invite-");
});

test("a link the browser does not copy is selected, and goes with its invite", async ({ page, served }) => {
  const [running, mail] = await served();
  await page.addInitScript(() => {
    navigator.clipboard.writeText = () => Promise.reject(new Error("not allowed"));
  });
  await named(page, running, mail, "bo");
  await toInvites(page, running);
  await page.getByLabel("Name").fill("Eve");
  await page.getByRole("checkbox", { name: "translator" }).check();
  await make(page).click();
  await page.getByRole("button", { name: "Copy the link" }).click();
  await expect(page.getByText("The browser did not copy it.")).toBeVisible();
  await expect(link(page)).toBeFocused();
  const selected = (field) => field.value.slice(field.selectionStart, field.selectionEnd) === field.value;
  expect(await link(page).evaluate(selected)).toBe(true);

  await page.getByRole("button", { name: "Revoke the invite of Eve" }).click();
  await page.getByRole("button", { name: "Revoke it" }).click();
  await expect(page.getByText("The invite of Eve is revoked.")).toBeVisible();
  await expect(link(page)).toHaveCount(0);
  await expect(page.getByLabel("Name")).toBeVisible();
});

test("a revocation that is refused is said, and revokes nothing", async ({ page, served }) => {
  const [running, mail] = await served();
  running.invite("--name", "Eve", "--role=translator");
  await named(page, running, mail, "ada");
  await toInvites(page, running);
  const revoke = page.getByRole("button", { name: "Revoke the invite of Eve" });
  await revoke.click();
  // Signed out in another tab.
  await page.context().clearCookies();
  await page.getByRole("button", { name: "Revoke it" }).click();
  await expect(page.locator(".invites").getByRole("alert").first()).toContainText("Sign in in another tab");
  await expect(page.getByText("The invite of Eve is revoked.")).toHaveCount(0);
  expect(running.invite("--list")).toContain("stands until");
});

test("a page whose messages come late leaves the focus where somebody put it", async ({ page, served }) => {
  const [running, mail] = await served();
  await named(page, running, mail, "ada");
  const out = page.getByRole("button", { name: "Sign out" });
  const queue = [`${running.url}/queue/nl`, page.getByRole("searchbox", { name: "Find" })];
  for (const [api, path, there] of [
    // Before there is any page below the bar, and before what is in it.
    ["**/api/project", ...queue],
    ["**/api/queue?**", ...queue],
    ["**/api/message?**", message(running.url, "nl", "lang/nl.json", "Bye"), page.getByRole("textbox", { name: "Translation" })],
  ]) {
    let answer;
    const held = new Promise((resolve) => (answer = resolve));
    await page.route(api, async (route) => {
      await held;
      await route.continue();
    });
    await page.goto(path);
    await out.focus();
    answer();
    await expect(there).toBeVisible();
    // The focus would move as the next frame is drawn.
    await page.evaluate(() => new Promise((drawn) => requestAnimationFrame(() => requestAnimationFrame(drawn))));
    await expect(out).toBeFocused();
    await page.unroute(api);
    await page.reload();
    await expect(there).toBeFocused();
  }
});
