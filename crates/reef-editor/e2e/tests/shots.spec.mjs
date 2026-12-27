// The pages as somebody sees them, light and dark, for whoever changes how
// they look: `npm run shots` writes them to shots/, which git leaves out.

import { Project, edit, expect, message, serve, test } from "../support.mjs";

const MORE = {
  "lang/nl.json": { Hello: "Hallo", "Paid on :date": "Betaald" },
  ".reef/state/nl/lang/nl.json.jsonl": `${JSON.stringify({ key: "Hello", state: "machine" })}\n${JSON.stringify({ key: "Hello", state: "reviewed" })}\n`,
};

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
  });
}
