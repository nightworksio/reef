// `reef serve`: the editor deployed, with a store and sign-in.

import { Project, expect, kept, mailbox, mailing, message, serve, standing, test } from "../support.mjs";

const translation = (page) => page.getByRole("textbox", { name: "Translation" });

const status = (page, path) =>
  page.evaluate((path) => fetch(path).then((answer) => answer.status), path);

// The link `reef invite` made.
const invited = (running, ...options) =>
  running.invite("--name", "Eve", ...options).split("\n")[0];

test("an invite signs in whom it names, by its button and nothing else", async ({ page, serving }) => {
  const running = await serving(serve(new Project()));
  const { url, project } = running;
  await page.goto(url);
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  await expect(page.getByText("Were you sent an invite?")).toBeVisible();
  await expect(page.getByLabel("Your email address")).toHaveCount(0);

  const link = invited(running, "--role=reviewer", "--days=2");
  const token = link.split("#")[1];
  expect(token.length).toBeGreaterThan(20);
  await page.goto(link);
  await expect(page.getByRole("heading", { name: "Sign in as Eve?" })).toBeVisible();
  await expect(page.getByText("reviewer in every language")).toBeVisible();
  await expect(page).toHaveURL(`${url}/invite`);
  // Opening it signed nobody in.
  expect(await status(page, "/auth/me")).toBe(401);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(`${url}/queue/nl`);
  await expect(page.getByRole("banner")).toContainText("Eve");
  expect(await status(page, "/auth/me")).toBe(200);

  await page.getByRole("link", { name: /^Bye/ }).click();
  await translation(page).fill("Doei");
  await page.keyboard.press("Control+Enter");
  await expect(standing(page)).toContainText("Saved.");
  expect(project.read("lang/nl.json").Bye).toBe("Doei");

  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  expect(await status(page, "/api/project")).toBe(401);
  await page.goto(`${url}/queue/nl`);
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();

  // The token is kept nowhere, and in nothing the server says.
  expect(await kept(page)).toEqual([]);
  expect(await page.evaluate(() => sessionStorage.length)).toBe(0);
  expect(running.said).not.toContain(token);
});

test("drafts go with whoever signs out, once they said so", async ({ page, serving }) => {
  const running = await serving(serve(new Project()));
  const { url } = running;
  await page.goto(invited(running, "--role=reviewer"));
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(`${url}/queue/nl`);
  await page.evaluate(() => localStorage.setItem("reef/draft/1/somebody-else/nl/a/b", "{}"));
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  await translation(page).fill("Doei");
  await page.getByRole("button", { name: "Sign out" }).click();
  const question = page.getByRole("dialog", { name: "Sign out and discard your drafts?" });
  await expect(question).toContainText("You typed 1 translation and did not save it.");
  await question.getByRole("button", { name: "Stay" }).click();
  await expect(translation(page)).toHaveValue("Doei");
  await page.getByRole("button", { name: "Sign out" }).click();
  await question.getByRole("button", { name: "Discard and sign out" }).click();
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
  expect((await kept(page)).map(([name]) => name)).toEqual(["reef/draft/1/somebody-else/nl/a/b"]);
});

test("somebody with no role reads and changes nothing", async ({ page, serving }) => {
  const running = await serving(serve(new Project()));
  const { url } = running;
  await page.goto(invited(running, "--locale", "ar=translator"));
  await expect(page.getByText("translator in ar")).toBeVisible();
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(`${url}/queue/nl`);
  await page.goto(message(url, "nl", "lang/nl.json", "Hello"));
  await expect(page.getByText("You can read this message and not change it.")).toBeVisible();
  await expect(translation(page)).toHaveValue("Hallo");
  await expect(translation(page)).not.toBeEditable();
  // Nor a translation that is missing.
  await page.goto(message(url, "nl", "lang/nl.json", "Bye"));
  await expect(page.getByText("You can read this message and not change it.")).toBeVisible();
  await expect(translation(page)).not.toBeEditable();
  await page.goto(message(url, "ar", "lang/ar.json", "Hello"));
  await expect(translation(page)).toBeEditable();
});

test("a session that ended leaves the text, and says what to do", async ({ page, serving }) => {
  const running = await serving(serve(new Project()));
  const { url } = running;
  await page.goto(invited(running, "--role=reviewer"));
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(`${url}/queue/nl`);
  await page.getByRole("link", { name: /^Bye/ }).click();
  await translation(page).fill("Doei");
  await page.context().clearCookies();
  await page.keyboard.press("Control+Enter");
  await expect(page.getByRole("alert")).toContainText("What you typed is still here.");
  await expect(translation(page)).toHaveValue("Doei");
});

test("a mailed link signs in whom reef.toml names, by its button", async ({ page, serving }) => {
  const mail = await mailbox();
  const project = new Project();
  const people = `\n[editor]\nauth = ["magic-link"]\n[editor.people.ada]\nemail = "ada@example.test"\nroles = ["admin"]\n`;
  project.write("reef.toml", project.text("reef.toml") + people);
  const running = await serving(
    serve(project, {
      MAIL_THROUGH: "smtp",
      MAIL_FROM: "Reef <reef@example.test>",
      SMTP_HOST: "127.0.0.1",
      SMTP_PORT: String(mail.port),
      SMTP_SECURITY: "none",
    }),
  );
  const { url } = running;
  await page.goto(url);
  await page.getByLabel("Your email address").fill("ada@example.test");
  await page.keyboard.press("Enter");
  await expect(page.getByRole("status")).toContainText("a link is on its way");
  await expect.poll(() => mail.mails.length).toBe(1);
  mail.close();
  const link = mail.mails[0].match(/http:\/\/localhost:\d+\/sign-in\?token=\S+/)[0];
  await page.goto(link);
  await expect(page.getByRole("heading", { name: "Sign in as ada?" })).toBeVisible();
  await expect(page).toHaveURL(`${url}/sign-in`);
  expect(await status(page, "/auth/me")).toBe(401);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(`${url}/queue/nl`);
  // Spent, it signs nobody in again.
  await page.goto(link);
  await expect(page.getByRole("heading", { name: "This link signs nobody in" })).toBeVisible();
  expect(running.said).not.toContain(link.split("token=")[1]);
});

test("a provider is a link out of the editor, and whoever it turns away is told why", async ({ page, serving }) => {
  const project = new Project().configure(`
[editor]
auth = ["github", "gitlab", "magic-link"]
[editor.github]
client_id = "reef-1"
[editor.gitlab]
client_id = "reef-2"
url = "https://git.example"
confirms_email = true
name = "Our code"
`);
  const mail = await mailbox();
  const secrets = { REEF_GITHUB_SECRET: "a-secret", REEF_GITLAB_SECRET: "a-secret" };
  const { url } = await serving(serve(project, { ...mailing(mail), ...secrets }));
  await page.goto(url);
  await expect(page.getByRole("link", { name: "Sign in with GitHub" })).toBeVisible();
  await expect(page.getByLabel("Your email address")).toBeVisible();

  const own = page.getByRole("link", { name: "Sign in with Our code" });
  await expect(own).toHaveAttribute("href", "/auth/with/gitlab");

  // A browser that comes back with an answer to nothing it asked.
  await page.goto(`${url}/auth/with/gitlab/back?code=c&state=another`);
  await expect(page.getByRole("alert")).toContainText("That sign-in is over, or was begun in another browser.");
  await expect(page.getByRole("link", { name: "Sign in with GitHub" })).toBeVisible();

  await page.goto(`${url}/sign-in?refused=nobody`);
  await expect(page.getByRole("alert")).toContainText("Nobody may sign in here with that account.");
  mail.close();
});
