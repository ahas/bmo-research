import { expect, test } from "bun:test";

import { ownedPresets, type Call } from "../app/domain/presets";

test("each change reaches the owner's own route, the label and the name escaped", async () => {
  const sent: unknown[] = [];
  const call: Call = async <T>(path: string, options?: Parameters<Call>[1]) => {
    sent.push([options?.method ?? "GET", path, options?.body]);
    return null as T;
  };
  const presets = ownedPresets(call, "group:1");

  await presets.list();
  await presets.put("a b", { purpose: "p" });
  await presets.setDefault(null);
  await presets.remove("a/b");

  expect(sent).toEqual([
    ["GET", "/owned-presets/group%3A1", undefined],
    ["PUT", "/owned-presets/group%3A1/a%20b", { purpose: "p" }],
    ["PATCH", "/owned-presets/group%3A1", { default: null }],
    ["DELETE", "/owned-presets/group%3A1/a%2Fb", undefined]
  ]);
});
