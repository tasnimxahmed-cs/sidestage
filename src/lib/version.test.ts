import { expect, test } from "vitest";
import app from "../../package.json";
import shell from "../../src-tauri/tauri.conf.json";

test("the first screen shows the version that the installer has", () => {
  expect(app.version).toBe(shell.version);
});
