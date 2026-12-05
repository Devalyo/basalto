import { describe, expect, it } from "vitest";

import type { AppErrorDto } from "../../types/domain";
import { sendLive } from "./liveUpdate";

describe("live update after a save", () => {
  it("lists the games that were updated and the ones that were not", async () => {
    const summary = await sendLive(async () => ({ games: ["Quake"], skipped: [{ game: "TPS", reason: "needs Vulkan." }] }));
    expect(summary).toBe(" Live for Quake if running. Not live for TPS: needs Vulkan.");
    expect(await sendLive(async () => ({ games: [], skipped: [] }))).toBe("");
  });

  it("reports a command error by its message, in every shape an error crosses IPC", async () => {
    // Command errors arrive as the core's { code, message } object, not as an Error.
    const failure: AppErrorDto = { code: "backend_not_found", message: "backend vkbasalt was not found" };
    const rejected = await sendLive(() => Promise.reject(failure));
    expect(rejected).toBe(" Not sent to running games: backend vkbasalt was not found");
    expect(await sendLive(() => Promise.reject(new Error("Open the desktop app to update running games.")))).toBe(" Not sent to running games: Open the desktop app to update running games.");
    expect(await sendLive(() => Promise.reject("plain text"))).toBe(" Not sent to running games: plain text");
  });
});
