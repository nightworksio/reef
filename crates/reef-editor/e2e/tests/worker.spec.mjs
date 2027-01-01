// The editor as a Worker serves it: the module as it is deployed, in
// Cloudflare's own runtime on this machine, over a branch on GitHub that is
// stood in for. `npm run worker`, once `just worker --build` made the module
// with the editor in it.

import { DATABASE, OBJECT, project, serving as started } from "../../../../deploy/worker/tests/serving.mjs";
import { expect, free, message, standing, test as base } from "../support.mjs";

const NL = "locales/nl.json";

const translation = (page) => page.getByRole("textbox", { name: "Translation" });

// `reef(toml, state)` is the Worker of that project, which stops as the test
// ends. What it wrote on its console is shown where the test fails.
const test = base.extend({
  reef: async ({}, use, info) => {
    const running = [];
    await use(async (toml, state = DATABASE) => {
      const reef = await started(toml, state, {}, await free());
      running.push(reef);
      return reef;
    });
    for (const { worker, logged } of running) {
      if (info.status !== info.expectedStatus) console.error(logged.join("\n"));
      await worker.dispose();
    }
  },
});

// The project in `truth`, whose store and branch the trigger keeps in step.
const truthful = (truth, more) =>
  project(`[store]\nsync_minutes = 1\n${more}[publish]\ninto = "commit"\n`).replace("[[catalog]]", `truth = "${truth}"\n[[catalog]]`);

// Cloudflare's trigger, as it fires each minute.
const fires = async ({ worker }) => {
  const fired = await (await worker.getWorker()).scheduled({ cron: "* * * * *", scheduledTime: new Date() });
  expect(fired.outcome).toBe("ok");
};

// The page once Ada, whom reef.toml names, signed in by a link she was mailed.
const entered = async (page, { url, mails }) => {
  await page.goto(url);
  await page.getByLabel("Your email address").fill("ada@example.test");
  await page.keyboard.press("Enter");
  await expect.poll(() => mails.length).toBe(1);
  await page.goto(mails[0].TextBody.match(/http:\/\/localhost:\d+\/sign-in\?token=\S+/)[0]);
  await page.getByRole("button", { name: "Sign in" }).click();
  await expect(page).toHaveURL(`${url}/queue/nl`);
};

const saves = async (page, text) => {
  await translation(page).fill(text);
  await page.keyboard.press("Control+Enter");
  await expect(standing(page)).toContainText("Saved.");
};

const held = ({ hub }) => JSON.parse(hub.head().files[NL]);

test("somebody signs in, and what they save is a commit @worker", async ({ page, reef }) => {
  const running = await reef(project());
  const { hub, url } = running;
  await entered(page, running);
  await expect(page.locator(".row")).toHaveCount(3);
  await page.getByRole("link", { name: /^Bye/ }).click();
  await saves(page, "Doei");
  expect(hub.commits).toHaveLength(2);
  expect(held(running)).toEqual({ bye: "Doei", hello: "Hallo" });
  // A page of the editor is answered wherever it is opened, and shows it.
  await page.goto(message(url, "nl", NL, "bye"));
  await expect(translation(page)).toHaveValue("Doei");
  // What somebody else pushed since is not written over unseen.
  hub.commit("Another's", { [NL]: hub.head().files[NL].replace("Doei", "Dag") });
  await translation(page).fill("Tot ziens");
  await page.keyboard.press("Control+Enter");
  await expect(page.getByRole("heading", { name: "This message changed while you were typing" })).toBeVisible();
  expect(held(running).bye).toBe("Dag");
  // Seen, it may be replaced.
  await saves(page, "Tot ziens");
  expect(held(running).bye).toBe("Tot ziens");
  await page.getByRole("button", { name: "Sign out" }).click();
  await expect(page.getByRole("heading", { name: "Sign in" })).toBeVisible();
});

test("a store that fills itself is waited for, and then translated from @worker", async ({ page, reef }) => {
  const running = await reef(truthful("store", ""));
  await entered(page, running);
  await expect(page.getByText("Reef puts them there by itself, every minute")).toBeVisible();
  await fires(running);
  await page.reload();
  await expect(page.locator(".row")).toHaveCount(3);
  await page.getByRole("link", { name: /^Bye/ }).click();
  await saves(page, "Doei");
  expect(held(running)).toEqual({ hello: "Hallo" });
  await fires(running);
  expect(held(running)).toEqual({ bye: "Doei", hello: "Hallo" });
});

test("a message both sides changed is settled, and the branch gets what was kept @worker", async ({ page, reef }) => {
  const running = await reef(truthful("hybrid", 'backend = "durable-object"\n'), OBJECT);
  const { hub, url } = running;
  await fires(running);
  await entered(page, running);
  await page.goto(message(url, "nl", NL, "hello"));
  await saves(page, "Dag");
  hub.commit("Another's", { [NL]: hub.head().files[NL].replace("Hallo", "Hoi") });
  await fires(running);
  await page.reload();
  await expect(page.locator(".side")).toHaveCount(3);
  const ours = page.locator(".side", { hasText: "In this editor" });
  await expect(ours).toContainText("Dag");
  await ours.getByRole("button").click();
  await expect(page.locator(".settled")).toBeVisible();
  await fires(running);
  expect(held(running).hello).toBe("Dag");
});
