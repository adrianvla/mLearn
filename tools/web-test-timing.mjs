// Splits a Playwright run into runtime start, package install, catalog preparation and test body per spec.
// Usage: MLEARN_TEST_TIMING=<log> PLAYWRIGHT_JSON_OUTPUT_NAME=<report> npx playwright test --reporter=line,json
//        node tools/web-test-timing.mjs <report> <log>
import { readFile } from 'node:fs/promises';

const [reportPath, logPath] = process.argv.slice(2);
if (!reportPath || !logPath) throw new Error('Usage: web-test-timing.mjs <playwright-json> <timing-log>');
const report = JSON.parse(await readFile(reportPath, 'utf8'));
const runtimes = (await readFile(logPath, 'utf8').catch(() => '')).split('\n').filter(Boolean).map(line => JSON.parse(line));

const tests = [];
const visit = suite => {
  for (const spec of suite.specs ?? []) for (const test of spec.tests) for (const result of test.results) {
    const start = Date.parse(result.startTime);
    tests.push({ file: spec.file, title: spec.title, status: result.status, start, end: start + result.duration, duration: result.duration });
  }
  for (const child of suite.suites ?? []) visit(child);
};
for (const suite of report.suites) visit(suite);

// One worker: a runtime belongs to the test whose window contains its close.
for (const test of tests) {
  const own = runtimes.filter(runtime => runtime.closedAt >= test.start && runtime.closedAt <= test.end + 2000);
  test.startMs = own.reduce((sum, runtime) => sum + runtime.startMs, 0);
  test.installMs = own.reduce((sum, runtime) => sum + runtime.installMs, 0);
  test.catalogMs = own.reduce((sum, runtime) => sum + (runtime.catalogMs ?? 0), 0);
  test.bodyMs = Math.max(0, test.duration - test.startMs - test.installMs - test.catalogMs);
  test.runtimes = own.length;
}

const byFile = new Map();
for (const test of tests) {
  const row = byFile.get(test.file) ?? { file: test.file, tests: 0, duration: 0, startMs: 0, installMs: 0, catalogMs: 0, bodyMs: 0 };
  row.tests++; row.duration += test.duration; row.startMs += test.startMs; row.installMs += test.installMs;
  row.catalogMs += test.catalogMs; row.bodyMs += test.bodyMs;
  byFile.set(test.file, row);
}
const seconds = ms => (ms / 1000).toFixed(1);
const rows = [...byFile.values()].sort((a, b) => b.duration - a.duration);
const total = rows.reduce((sum, row) => ({ tests: sum.tests + row.tests, duration: sum.duration + row.duration,
  startMs: sum.startMs + row.startMs, installMs: sum.installMs + row.installMs, catalogMs: sum.catalogMs + row.catalogMs,
  bodyMs: sum.bodyMs + row.bodyMs }), { tests: 0, duration: 0, startMs: 0, installMs: 0, catalogMs: 0, bodyMs: 0 });
console.log('seconds  tests  start  install  catalog  body  spec');
for (const row of rows)
  console.log([seconds(row.duration), row.tests, seconds(row.startMs), seconds(row.installMs), seconds(row.catalogMs), seconds(row.bodyMs), row.file].join('  '));
console.log(['TOTAL', seconds(total.duration), total.tests, seconds(total.startMs), seconds(total.installMs), seconds(total.catalogMs), seconds(total.bodyMs)].join('  '));
console.log(`runtimes: ${runtimes.length}; tests with a runtime: ${tests.filter(test => test.runtimes).length}/${tests.length}`);
