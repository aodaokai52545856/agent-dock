import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const script = readFileSync(new URL("./apifox_projection.js", import.meta.url), "utf8");
const project = runInNewContext(script + "\nprojectApifox", { URL });

function snapshot(body = { mode: "raw", raw: '{"input":"sample"}' }) {
  return {
    id: 12, projectId: 7, type: "HTTP", method: "post", name: "Example",
    runningAt: "2024-03-01T12:00:00Z", url: "https://example.test/old",
    detail: '{"auth":{"token":"private detail"}}',
    result: JSON.stringify({
      request: {
        method: "POST",
        url: { protocol: "https", host: ["example", "test"], path: ["sent"],
          query: [{ key: "q", value: "a%2Bb+c" }, { key: "q", value: "two" },
            { key: "access_token", value: "private value" }] },
        header: [{ key: "Content-Type", value: "application/json" },
          { key: "Authorization", value: "private auth" }, { key: "Content-Length", value: "0" }],
        body,
      },
      response: { code: 201, responseTime: 12.6, stream: "private response" },
    }),
  };
}

test("uses the sent HTTP request and metadata while protecting credentials and omitted bodies", () => {
  const row = project("RequestHistory", snapshot(), false);
  assert.equal(row.id, "12");
  assert.equal(row.group, "7");
  assert.equal(row.url, "https://example.test/sent");
  assert.equal(row.status, 201);
  assert.equal(row.elapsedMs, 13);
  assert.equal(row.sentAt, Date.parse("2024-03-01T12:00:00Z"));
  assert.deepEqual(Array.from(row.params, p => [p.key, p.value]), [
    ["q", "a+b c"], ["q", "two"], ["access_token", "[redacted]"],
  ]);
  assert.equal(row.headers.length, 2);
  assert.equal(row.headers[1].value, "[redacted]");
  assert.equal(row.bodyMode, "none");
  assert.doesNotMatch(JSON.stringify(row), /private|sample/);
  const withBody = project("RequestHistory", snapshot(), true);
  assert.equal(withBody.bodyMode, "json");
  assert.equal(withBody.body, '{"input":"sample"}');
  assert.doesNotMatch(JSON.stringify(withBody), /private/);
});

test("maps text form fields and leaves uploaded files on the source machine", () => {
  const row = snapshot({
    mode: "formdata",
    formdata: [{ type: "text", key: "caption", value: "example", disabled: true },
      { type: "file", key: "upload", src: "/private/file.bin" }],
  });
  const withBody = project("RequestHistory", row, true);
  assert.equal(withBody.bodyMode, "multipart");
  assert.equal(withBody.fields.length, 1);
  assert.equal(withBody.fields[0].enabled, false);
  assert.equal(withBody.headers.some(p => p.key.toLowerCase() === "content-type"), false);
  assert.equal(project("RequestHistory", row, false).fields.length, 0);
});

test("handles recorded failures and skips designs, malformed payloads and other protocols", () => {
  const row = snapshot();
  row.url = "http://name:password@localhost:8000/path?x=1#fragment";
  row.result = JSON.stringify({ requestError: { message: "failure" } });
  const failed = project("RequestHistory", row, false);
  assert.equal(failed.status, null);
  assert.equal(failed.url, "http://localhost:8000/path");
  assert.equal(failed.params[0].value, "1");
  assert.equal(project("ApiDetail", row, true), null);
  assert.equal(project("RequestHistory", { ...row, result: "bad JSON" }, true), null);
  assert.equal(project("RequestHistory", { ...row, type: "WebSocket" }, true), null);
});
