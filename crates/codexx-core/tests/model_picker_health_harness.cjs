const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync(process.argv[2], "utf8");
const functions = ["normalizeCodexGoModelHealth", "codexGoModelHealthTone", "codexGoPickerModelLabel"].map((name) => {
  const start = source.indexOf(`  function ${name}(`);
  assert.notEqual(start, -1, `missing production function: ${name}`);
  return source.slice(start, source.indexOf("\n  }\n", start) + 5);
});
const { normalizeCodexGoModelHealth: normalize, codexGoModelHealthTone: tone, codexGoPickerModelLabel: identify } = vm.runInNewContext(
  `${functions.join("\n")}\n({ normalizeCodexGoModelHealth, codexGoModelHealthTone, codexGoPickerModelLabel })`,
);
const scd = { id: "codexx-quick" };
assert.deepEqual({ ...identify("gpt-5.4 · 官方", scd) }, { name: "gpt-5.4", channel: "official" });
assert.deepEqual({ ...identify("gpt-5.4 · SCD_Ai", scd) }, { name: "gpt-5.4", channel: "api" });
assert.deepEqual({ ...identify("gpt_6_sol_u · SCD_Ai", scd) }, { name: "gpt_6_sol_u", channel: "api" });
assert.deepEqual({ ...identify("gpt-5.4 · Another API", { id: "other", name: "Another API" }) }, { name: "gpt-5.4", channel: "api" });
assert.deepEqual({ ...identify("gpt-5.4 · 官方", false) }, { name: "gpt-5.4 · 官方", channel: "" });

const start = Date.parse("2026-12-15T08:00:00Z");
const hour = 3600000;
const time = (index) => new Date(start + index * hour).toISOString();
const payload = {
  window_start: time(0),
  window_end: time(24),
  models: [
    {
      model_name: "gpt_6.3_astra_u",
      success_rate: 0,
      recent_success_series: [
        { ts: time(11), success_rate: 100 },
        { ts: time(12), success_rate: 0 },
        { ts: (start + 14 * hour) / 1000, success_rate: 60 },
        { ts: time(15), success_rate: 90 },
        { ts: time(23), success_rate: 99.5 },
        { ts: time(24), success_rate: 100 },
      ],
    },
    { model_name: "gpt_6.3_astra_u2", success_rate: null },
  ],
};

for (const window_start of [payload.window_start, undefined]) {
  const models = normalize({ ...payload, window_start });
  const { rate, hours } = models.get("gpt_6.3_astra_u");
  assert.equal(rate, 0);
  assert.equal(hours.length, 12);
  assert.equal(hours[0].time, start + 12 * hour);
  assert.equal(hours[11].time, start + 23 * hour);
  assert.deepEqual(Array.from(hours, (slot) => slot.rate), [0, null, 60, 90, ...Array(7).fill(null), 99.5]);
  assert.equal(models.get("gpt_6.3_astra_u2").rate, null);
  assert.equal(models.get("gpt_6.3_astra"), undefined);
}

assert.deepEqual([null, 0, 59.9, 60, 89.9, 90, 100].map(tone), ["empty", "low", "low", "medium", "medium", "high", "high"]);
