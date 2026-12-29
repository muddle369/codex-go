const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync(process.argv[2], "utf8");
const names = ["activePickerRelayProfile", "mixedGatewayRelayProfile", "scdModelPickerEnabled", "patchAppServerModelMessages"];
const functions = names.map((name) => {
  const start = source.indexOf(`  function ${name}(`);
  assert.notEqual(start, -1, `missing production function: ${name}`);
  return source.slice(start, source.indexOf("\n  }\n", start) + 5);
});

const handlers = new Map();
const context = vm.createContext({
  window: { addEventListener: (name, handler) => handlers.set(name, handler) },
});
const { mixedGatewayRelayProfile: getMixedProfile, scdModelPickerEnabled: isGrouped } = vm.runInContext(`${functions.join("\n")}\npatchAppServerModelMessages(); ({ mixedGatewayRelayProfile, scdModelPickerEnabled })`, context);
const handle = handlers.get("codex-message-from-view");
assert.equal(typeof handle, "function");

const profile = {
  id: "codexx-quick",
  relayMode: "official",
  officialMixApiKey: true,
  modelList: "gpt-a, gpt-b\ngpt-c",
};
const mixed = { relayProfilesEnabled: true, activeRelayId: profile.id, relayProfiles: [profile] };
assert.equal(getMixedProfile(mixed), profile);
assert.equal(isGrouped(mixed), true);
const other = { ...profile, id: "other-provider" };
const otherMixed = { ...mixed, activeRelayId: other.id, relayProfiles: [profile, other] };
assert.equal(getMixedProfile(otherMixed), other);
assert.equal(isGrouped(otherMixed), false);
assert.equal(isGrouped({ ...otherMixed, relayProfiles: [{ ...other, relayMode: "pureApi" }] }), false);

function dispatch(settings, { method = "thread/start", type = "mcp-request", forwarded = false, model = "gpt-b", provider } = {}) {
  context.codexPlusBackendSettings = settings;
  const original = { model, ...(provider === undefined ? {} : { modelProvider: provider }) };
  const request = { method, params: original };
  handle({ __codexForwardedViaBridge: forwarded, detail: { type, request } });
  return { request, original };
}

for (const settings of [
  undefined,
  { ...mixed, relayProfilesEnabled: false },
  { ...mixed, activeRelayId: "unrelated" },
  { ...mixed, relayProfiles: null },
  { ...mixed, relayProfiles: [{ ...profile, relayMode: "pureApi" }] },
  { ...mixed, relayProfiles: [{ ...profile, officialMixApiKey: false }] },
  { ...mixed, relayProfiles: [{ ...profile, protocol: "chatCompletions" }] },
]) {
  assert.equal(getMixedProfile(settings), null);
  const { request, original } = dispatch(settings);
  assert.equal(request.params, original);
}

for (const options of [
  { forwarded: true },
  { provider: "openai" },
  { provider: "custom" },
  { method: "thread/resume" },
  { method: "turn/start" },
  { method: "model/list" },
  { type: "other" },
  { model: "gpt-not-configured" },
  { model: "gpt-b" },
  { model: "codexgo-official/gpt-b" },
  { model: "codexgo-scd-ai/gpt-b" },
]) {
  const { request, original } = dispatch(mixed, options);
  assert.equal(request.params, original);
}
const pure = { ...mixed, relayProfiles: [{ ...profile, relayMode: "pureApi" }] };
assert.equal(isGrouped(pure), true);
assert.equal(dispatch(otherMixed, { method: "model/list" }).request.params.includeHidden, undefined);
assert.equal(dispatch(pure, { method: "model/list" }).request.params.includeHidden, true);
