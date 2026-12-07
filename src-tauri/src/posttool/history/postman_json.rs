use super::{add_request, BatchVisitor, HistoryBatch, Metadata};
use serde::de::{self, DeserializeSeed, Deserializer, IgnoredAny, MapAccess, SeqAccess, Visitor};
use serde_json::Value;
use std::{
    collections::HashSet,
    fmt,
    fs::File,
    io::{BufRead, BufReader, Seek},
    path::Path,
};

#[derive(Default)]
struct Layout {
    arrays: HashSet<String>,
    collection: bool,
    skipped: usize,
}

type Handler<'a> = dyn FnMut(&str, Value) -> Result<(), String> + 'a;

struct Rows<'a, 'b> {
    store: &'a str,
    handle: Option<&'a mut Handler<'b>>,
}

impl<'de> DeserializeSeed<'de> for Rows<'_, '_> {
    type Value = bool;
    fn deserialize<D: Deserializer<'de>>(self, d: D) -> Result<bool, D::Error> {
        d.deserialize_any(self)
    }
}
impl<'de> Visitor<'de> for Rows<'_, '_> {
    type Value = bool;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a Postman store array")
    }
    fn visit_unit<E: de::Error>(self) -> Result<bool, E> {
        Ok(false)
    }
    // Optional stores in older dumps can contain a scalar or an object.
    // Only arrays participate in selecting a history format.
    fn visit_bool<E: de::Error>(self, _: bool) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_i64<E: de::Error>(self, _: i64) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_u64<E: de::Error>(self, _: u64) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_f64<E: de::Error>(self, _: f64) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_str<E: de::Error>(self, _: &str) -> Result<bool, E> {
        Ok(false)
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<bool, A::Error> {
        while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
        Ok(false)
    }
    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<bool, A::Error> {
        if let Some(handle) = self.handle {
            while let Some(row) = seq.next_element()? {
                handle(self.store, row).map_err(de::Error::custom)?;
            }
        } else {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
        }
        Ok(true)
    }
}

struct Stores<'a> {
    requests: Option<&'a str>,
    handle: &'a mut Handler<'a>,
}
impl<'de> Visitor<'de> for Stores<'_> {
    type Value = Layout;
    fn expecting(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("a Postman history backup")
    }
    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Layout, A::Error> {
        let mut layout = Layout::default();
        while let Some(key) = map.next_key::<String>()? {
            match key.as_str() {
                "history" | "requests" | "responses" | "history_responses" | "workspace" => {
                    let active = self.requests.map_or_else(
                        || {
                            matches!(
                                key.as_str(),
                                "responses" | "history_responses" | "workspace"
                            )
                        },
                        |selected| selected == key,
                    );
                    if map.next_value_seed(Rows {
                        store: &key,
                        handle: active.then_some(&mut *self.handle),
                    })? {
                        layout.arrays.insert(key);
                    }
                }
                "skipped" => {
                    layout.skipped = map
                        .next_value::<Value>()?
                        .as_u64()
                        .and_then(|n| n.try_into().ok())
                        .unwrap_or_default()
                }
                _ => {
                    layout.collection |= matches!(
                        key.as_str(),
                        "order" | "folders" | "item" | "info" | "collections" | "collection"
                    );
                    map.next_value::<IgnoredAny>()?;
                }
            }
        }
        Ok(layout)
    }
}

fn scan(
    input: &mut BufReader<File>,
    requests: Option<&str>,
    handle: &mut Handler<'_>,
) -> Result<Layout, String> {
    input.rewind().map_err(crate::posttool::err)?;
    if input
        .fill_buf()
        .map_err(crate::posttool::err)?
        .starts_with(b"\xef\xbb\xbf")
    {
        input.consume(3);
    }
    let mut de = serde_json::Deserializer::from_reader(input);
    let mut failure = None;
    let layout = (&mut de)
        .deserialize_map(Stores {
            requests,
            handle: &mut |store, value| {
                handle(store, value).map_err(|e| {
                    failure = Some(e);
                    "读取历史失败".to_owned()
                })
            },
        })
        .and_then(|layout| de.end().map(|_| layout));
    layout.map_err(|_| {
        failure.unwrap_or_else(|| "请选择有效的 Postman 历史 JSON 文件或桌面数据目录".into())
    })
}

// Object keys in backups can appear in any order. First index only names and
// response summaries, then visit the chosen requests array one record at a time.
pub(super) fn read(
    path: &Path,
    body: bool,
    group: Option<&str>,
    visit: &mut BatchVisitor<'_>,
) -> Result<(), String> {
    let file = File::open(path).map_err(|_| "无法读取 Postman 历史 JSON 文件")?;
    let mut input = BufReader::new(file);
    let version = |reader: &BufReader<File>| {
        let m = reader.get_ref().metadata().map_err(crate::posttool::err)?;
        Ok::<_, String>((m.len(), m.modified().map_err(crate::posttool::err)?))
    };
    let before = version(&input)?;
    let mut metadata = Metadata::default();
    let mut legacy_responses = Metadata::default();
    let layout = scan(&mut input, None, &mut |key, value| {
        if key == "responses" {
            legacy_responses.add(key, value);
        } else {
            metadata.add(key, value);
        }
        Ok(())
    })?;
    let selected = if layout.arrays.contains("history") {
        "history"
    } else if layout.arrays.contains("requests")
        && layout.arrays.contains("responses")
        && !layout.collection
    {
        "requests"
    } else {
        return Err("未识别 Postman 发送历史。集合 JSON 请通过「导入集合」打开。".into());
    };
    if !layout.arrays.contains("history_responses") {
        metadata.responses = legacy_responses.responses;
    }
    visit(HistoryBatch {
        skipped: layout.skipped,
        ..Default::default()
    })?;
    scan(&mut input, Some(selected), &mut |_, value| {
        let mut batch = HistoryBatch::default();
        add_request(&mut batch, &value, &metadata, body, group);
        visit(batch)
    })?;
    if before != version(&input)? {
        return Err("来源历史 JSON 在读取期间发生了变化，请重新导入。".into());
    }
    Ok(())
}
