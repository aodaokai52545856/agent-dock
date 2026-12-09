import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { runInNewContext } from "node:vm";

const code = readFileSync(new URL("./read_collections.js", import.meta.url), "utf8");
// Use the same projection with plain store fixtures. The Rust integration test exercises real cursors.
const project = runInNewContext(code + '\n' +
  'scanStore = async (db, name, visit) => (db[name] ?? []).filter(row => !removed(row)).forEach(visit);\n' +
  '(async (db, id) => { const groups = db.name === "AppDatabase" ? await apifoxCollections(db, id) : await postmanCollections(db, id);' +
  ' return JSON.stringify([...groups.values()].map(collectionResult)); })', { crypto, TextEncoder });
const read = async (db, id = null) => JSON.parse(await project(db, id));

test("legacy Postman restores ID-ordered subfolders and never imports the history store", async () => {
  const db = {
    name: "postman",
    collections: [{ id: "c", name: "Legacy", order: ["root"], folders_order: ["a", "b"], folders: [
      { id: "a", name: "Same", folders_order: ["child"] },
      { id: "b", name: "Same", order: ["b-request"] },
      { id: "child", name: "Nested", order: ["deep"] },
    ] }],
    collection_requests: ["root", "deep", "b-request"].map(id => ({ id, name: id, collectionId: "c", method: "GET", url: "{{base}}/p" })),
    requests: [{ id: "send", collectionId: "c", method: "GET", url: "https://example.test/sent" }],
  };
  const [preview] = await read(db);
  assert.equal(preview.requests, 3);
  assert.equal(preview.folders, 3);
  assert.equal(preview.definition, undefined);
  const [result] = await read(db, "c");
  const [a, b, root] = result.definition.item;
  assert.equal(root.name, "root");
  assert.equal(a.item[0].item[0].name, "deep");
  assert.equal(b.item[0].name, "b-request");
});

test("Postman scopes saved requests to the selected collection and reports missing local parents", async () => {
  const db = {name: "postman-app",
    workspace: [{id:"w", name:"Work", dependencies:{collections:["owner-c"]}}],
    collections: [{ id:"c", uid:"owner-c", name:"One" }, {id:"other", name:"Two"}],
    requests: [{ id:"1", name:"Saved", collection:"owner-c", folder:"missing", method:"GET", url:"https://example.test" },
      { id:"2", name:"Deleted", collection:"c", deleted:true },
      { id:"ws", name:"Live", collection:"c", url:"wss://example.test/socket" },
      { id:"3", name:"Other user's request", collection:"other" }],
  };
  const [result] = await read(db, "c");
  assert.equal(result.workspace, "Work");
  assert.equal(result.requests, 1);
  assert.equal(result.definition.item[0].name, "Saved");
  assert.match(result.warnings[0], /上级目录/);
});

test("Apifox keeps root-level requests, examples, disabled query values and empty folders", async () => {
  const db = {name:"AppDatabase",
    HttpFolders:[{id:7, projectId:7, type:"root", name:"Source root"}, {id:8, projectId:7, parentId:7, type:"http", name:"Empty"}],
    ApiDetail: [{id:8, projectId:7, folderId:0, type:"http", name:"Lookup", method:"post", path:"/roles/{id}",
      parameters:{query:[{name:"scope",value:"all",enable:false}],path:[{name:"id",example:"1"}]},
      requestBody:{type:"application/json",examples:[{value:'{"role":2}'}]}},
      {id:9,projectId:7,type:"websocket",name:"Stream"}],
  };
  const [result] = await read(db, "7");
  assert.equal(result.folders, 1);
  assert.equal(result.requests, 1);
  assert.deepEqual(result.definition.item[0].item, []);
  const req = result.definition.item[1].request;
  assert.equal(req.url.raw, "{{base_url}}/roles/:id");
  assert.equal(req.url.query[0].disabled, true);
  assert.equal(req.url.variable[0].value, "1");
  assert.equal(req.body.raw, '{"role":2}');
  db.HttpFolders[1].parentId = 8;
  await assert.rejects(read(db, "7"), /cycle/);
});
