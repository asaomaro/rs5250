use serde_json::Value;
/// fixtureの配列RLEを、位置と値を変えずに展開する。
pub fn array(value: &Value) -> Vec<Value> {
    if value["encoding"] == "rle" {
        let items: Vec<_> = value["runs"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|run| {
                std::iter::repeat_n(run["item"].clone(), run["count"].as_u64().unwrap() as usize)
            })
            .collect();
        assert_eq!(items.len(), value["length"].as_u64().unwrap() as usize);
        items
    } else {
        value["items"].as_array().unwrap().clone()
    }
}
/// unit配列はStringへ修復せず保存された数値をそのまま読む。
pub fn units(value: &Value) -> Vec<u16> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| u16::try_from(v.as_u64().unwrap()).unwrap())
        .collect()
}
/// known key/enum名にだけ整形式の文字列変換を使う。
pub fn name(value: &Value) -> String {
    String::from_utf16(&units(&value["units"])).unwrap()
}
/// object propertyの欠落と値undefinedを区別したまま取得する。
pub fn field<'a>(object: &'a Value, key: &str) -> Option<&'a Value> {
    object["entries"]
        .as_array()
        .unwrap()
        .iter()
        .find(|entry| units(&entry["key"]) == key.encode_utf16().collect::<Vec<_>>())
        .map(|entry| &entry["value"])
}
/// JSONのnumber/valueは使わず、NaN payload/負0も含めてbitsから読む。
pub fn number(value: &Value) -> f64 {
    f64::from_bits(u64::from_str_radix(value["bits"].as_str().unwrap(), 16).unwrap())
}
