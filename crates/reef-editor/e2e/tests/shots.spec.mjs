// The pages as somebody sees them, light and dark, for whoever changes how
// they look: `npm run shots` writes them to shots/, which git leaves out.

import {
  PEOPLE,
  Project,
  device,
  edit,
  engine,
  entered,
  expect,
  mailbox,
  mailing,
  message,
  named,
  serve,
  sync,
  test,
} from "../support.mjs";

const MORE = {
  "lang/nl.json": { Hello: "Hallo", "Paid on :date": "Betaald" },
  ".reef/state/nl/lang/nl.json.jsonl": `${JSON.stringify({ key: "Hello", state: "machine" })}\n${JSON.stringify({ key: "Hello", state: "reviewed" })}\n`,
};

const remembered = (target) =>
  `${JSON.stringify({ source: "Bye", target, key: "k", origin: "human", state: "approved", at: "2026-12-01T00:00:00Z" })}\n`;

const BESIDE = {
  ".reef/glossary.toml": `[[term]]\nsource = "Bye"\nnote = "Said as one goes."\nlocale.nl = { use = "Doei", forbid = ["Later"] }\nlocale.ar = { use = "وداعا" }\n`,
  ".reef/memory/en-nl.jsonl": remembered("Dag"),
  ".reef/memory/en-ar.jsonl": remembered("مع السلامة"),
  "app/Bye.php": "<?php\n\nreturn __('Bye');\n",
};

const SCAN = '\n[scan]\nroots = ["app"]\nframeworks = ["laravel"]\n';

for (const colorScheme of ["light", "dark"]) {
  test.describe(`${colorScheme} @shots`, () => {
    test.use({ colorScheme, viewport: { width: 1280, height: 800 } });

    const shot = (page, name) =>
      page.screenshot({ path: `shots/${name}-${colorScheme}.png`, fullPage: true });

    test("the editor", async ({ page, serving }) => {
      const { url } = await serving(edit(new Project(MORE)));
      await page.goto(url);
      await expect(page.locator(".row")).toHaveCount(6);
      await shot(page, "queue");
      await page.goto(message(url, "nl", "lang/nl.json", "Paid on :date"));
      await expect(page.locator(".found li")).toHaveCount(1);
      await shot(page, "message");
      await page.goto(message(url, "ar", "app/ar.json", "cart"));
      await page.getByRole("textbox", { name: "One" }).fill("عنصر واحد في سلتك");
      await expect(page.locator(".found li")).not.toHaveCount(0);
      await shot(page, "plurals");
      await page.goto(message(url, "ar", "app/ar.json", "cart"));
      await expect(page.getByRole("button", { name: "Go on with it" })).toBeFocused();
      await shot(page, "offered");
      await page.setViewportSize({ width: 390, height: 800 });
      await shot(page, "narrow");
    });

    test("signing in", async ({ page, serving }) => {
      const running = await serving(serve(new Project()));
      const [link] = running.invite("--name", "Eve", "--role=reviewer").split("\n");
      await page.goto(link);
      await expect(page.getByRole("button", { name: "Sign in" })).toBeVisible();
      await shot(page, "invite");
    });

    test("the invites", async ({ page, serving }) => {
      const mail = await mailbox();
      const running = await serving(serve(new Project().configure(PEOPLE), mailing(mail)));
      running.invite("--name", "Fay", "--role=translator", "--days=90");
      const [, gone] = running.invite("--name", "Gil", "--locale", "ar=reviewer").match(/as (invite-\w+)/);
      running.invite("--revoke", gone);
      await named(page, running, mail, "ada");
      mail.close();
      await page.getByRole("link", { name: "Invites" }).click();
      await expect(page.locator(".grant")).toHaveCount(2);
      await shot(page, "invites");
      await page.setViewportSize({ width: 390, height: 800 });
      await shot(page, "invites-narrow");
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.getByLabel("Name").fill("Eve");
      await page.getByRole("checkbox", { name: "Dutch" }).check();
      await page.getByRole("checkbox", { name: "translator" }).check();
      await page.getByRole("button", { name: "Make the invite" }).click();
      await expect(page.locator(".grant")).toHaveCount(3);
      await shot(page, "invites-made");
      await page.getByRole("button", { name: "Revoke the invite of Fay" }).click();
      await shot(page, "invites-revoke");
    });

    test("the access keys", async ({ page, serving }) => {
      const running = await serving(serve(new Project().configure("\n[mcp]\nhttp = true\ntranslate = true\n")));
      await entered(page, running, "--role=translator");
      await page.getByRole("link", { name: "Access keys" }).click();
      for (const name of ["Build server", "Laptop"]) {
        await page.getByLabel("Name").fill(name);
        await page.getByRole("checkbox", { name: /Add texts/ }).check();
        await shot(page, "keys");
        await page.getByRole("button", { name: "Make the key" }).click();
        await shot(page, "keys-made");
        await page.getByRole("button", { name: "Done" }).click();
      }
      await expect(page.locator(".grant")).toHaveCount(2);
      await page.setViewportSize({ width: 390, height: 800 });
      await shot(page, "keys-narrow");
      await page.getByRole("button", { name: "Revoke the key Laptop" }).click();
      await shot(page, "keys-revoke");
    });

    test("the passkeys", async ({ page, serving }) => {
      await device(page);
      const auth = '\n[editor]\nauth = ["magic-link", "github", "invite", "passkey"]\n';
      const github = '[editor.github]\nclient_id = "reef"\n[editor.people.ada]\nemail = "ada@example.test"\n';
      const mail = await mailbox();
      const secrets = { ...mailing(mail), REEF_GITHUB_SECRET: "a-secret-of-the-tests" };
      const running = await serving(serve(new Project().configure(auth + github), secrets));
      await page.goto(`${running.url}/sign-in`);
      await expect(page.getByRole("button", { name: "Sign in with a passkey" })).toBeVisible();
      await shot(page, "sign-in-ways");
      await entered(page, running, "--role=translator");
      await page.getByRole("link", { name: "Passkeys" }).click();
      await page.getByLabel("Name").fill("Laptop");
      await page.getByRole("button", { name: "Add a passkey" }).click();
      await expect(page.locator(".grant")).toHaveCount(1);
      await shot(page, "passkeys");
      await page.setViewportSize({ width: 390, height: 800 });
      await shot(page, "passkeys-narrow");
      mail.close();
    });

    test("what is beside a message", async ({ page, serving }) => {
      const stub = await engine({ Bye: "Tot ziens" });
      const running = await serving(serve(new Project(BESIDE).configure(SCAN + stub.toml)));
      await entered(page, running, "--role=reviewer");
      await page.goto(message(running.url, "nl", "lang/nl.json", "Bye"));
      await page.getByRole("button", { name: "Suggest a translation" }).click();
      await expect(page.getByRole("region", { name: "Suggested" })).toContainText("Tot ziens");
      for (const name of ["In the code", "Comments"]) {
        await page.locator("details.part summary", { hasText: name }).click();
      }
      await page.getByLabel("Add a comment").fill("Is “Dag” too short here?");
      await page.getByRole("button", { name: "Comment", exact: true }).click();
      await expect(page.locator(".said-of-it")).toHaveCount(1);
      await page.keyboard.press("Tab");
      await page.getByRole("textbox", { name: "Translation" }).focus();
      await page.keyboard.press("Alt+Enter");
      await expect(page.locator(".status")).toContainText("Not saved yet.");
      await shot(page, "beside");
      await page.setViewportSize({ width: 390, height: 800 });
      await shot(page, "beside-narrow");
      await page.setViewportSize({ width: 1280, height: 800 });
      await page.goto(message(running.url, "ar", "lang/ar.json", "Bye"));
      await expect(page.locator("details.part").first()).toBeVisible();
      await shot(page, "beside-rtl");
      stub.close();
    });

    test("the sides of a conflict, and many translated again", async ({ page, serving }) => {
      const stub = await engine({});
      const toml = `[project]\nsource = "en"\nlocales = ["nl"]\ntruth = "hybrid"\nlayer = "container"\n\n[[catalog]]\nformat = "i18next"\npath = "app/{locale}.json"\n`;
      const cart = { cart_one: "{{count}} ding", cart_other: "{{count}} dingen" };
      const project = new Project({ "reef.toml": toml + stub.toml, "app/nl.json": cart });
      sync(project);
      const running = await serving(serve(project));
      await entered(page, running, "--role=reviewer");
      await page.goto(message(running.url, "nl", "app/nl.json", "cart"));
      await page.getByRole("textbox", { name: "Other" }).fill("{{count}} spullen");
      await page.keyboard.press("Control+Enter");
      await expect(page.locator(".status")).toContainText("Saved.");
      project.write("app/nl.json", { ...cart, cart_one: "{{count}} stuk" });
      sync(project);
      await page.reload();
      await expect(page.locator(".side")).toHaveCount(3);
      await shot(page, "sides");
      await page.setViewportSize({ width: 390, height: 800 });
      await shot(page, "sides-narrow");
      await page.setViewportSize({ width: 1280, height: 800 });
      stub.close();

      const { url } = await serving(edit(new Project().configure(stub.toml)));
      await page.goto(url);
      await page.getByRole("button", { name: "Select all shown" }).click();
      await page.getByRole("button", { name: "Translate again…" }).click();
      await expect(page.getByRole("dialog")).toBeVisible();
      await shot(page, "again");
    });

    test("many messages and a conflict", async ({ page, serving }) => {
      const { url } = await serving(edit(new Project(MORE)));
      await page.goto(url);
      await page.getByText("1 in conflict").click();
      await expect(page.locator(".choices li")).toHaveCount(2);
      await page.locator("#row-1").focus();
      await page.keyboard.press("Space");
      await page.keyboard.press("Shift+ArrowDown");
      await page.getByRole("button", { name: "Approve", exact: true }).click();
      await expect(page.locator(".why")).toHaveCount(2);
      await shot(page, "many");
      await page.setViewportSize({ width: 390, height: 800 });
      await shot(page, "many-narrow");
      await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
      await expect(page.locator(".choices li")).toHaveCount(2);
      await page.setViewportSize({ width: 1280, height: 800 });
      await shot(page, "conflict");
    });
  });
}
