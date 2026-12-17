#[test]
fn twenty_thousand_tabs_fit_the_import_stack() {
    use ararat_core::import::arc_sidebar;
    use serde_json::json;
    let mut source: serde_json::Value =
        serde_json::from_str(include_str!("fixtures/arc-sidebar-synthetic.json")).unwrap();
    let items = source["sidebar"]["containers"][1]["items"].as_array_mut().unwrap();
    let folder = items.iter_mut().find(|v| v["id"] == "folder-docs").unwrap();
    let mut ids = vec!["tab-spec".to_owned()];
    ids.extend((1..20000).map(|n| format!("row-{n}")));
    folder["childrenIds"] = json!(ids);
    for id in &ids[1..] {
        items.extend([json!(id),json!({"id":id,"parentID":"folder-docs","childrenIds":[],"data":{"tab":{"savedURL":"https://example.test/"}}})]);
    }
    let source = source.to_string();
    let ws = std::thread::Builder::new()
        .stack_size(544 * 1024)
        .spawn(move || arc_sidebar(&source, None, None, None, None, None).unwrap().0)
        .unwrap()
        .join()
        .unwrap();
    let children = ws.children("folder-docs");
    assert!(children.iter().map(|i| &i.id).eq(ids.iter()));
    let longest = children.iter().map(|i| i.membership.order.len()).max().unwrap();
    let total: usize = children.iter().map(|i| i.membership.order.len()).sum();
    eprintln!("import maximum {longest}, total {total}");
    assert!(longest <= 4);
}
