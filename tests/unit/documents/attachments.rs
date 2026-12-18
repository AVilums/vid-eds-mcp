use super::*;
use serde_json::json;

fn attachments(form: Value) -> Attachments {
    let mut attachments = Vec::new();
    collect(form, &mut attachments).unwrap();
    Attachments {
        id: 42,
        attachments,
    }
}

#[test]
fn nested_files_list_metadata_and_only_return_selected_bytes() {
    let list = attachments(json!({"rows":[
        {"Nosaukums":"ordinary row"},
        {"file":{"UID":"123","Nosaukums":"sample.pdf","Hash":"original","Saturs":"YWJj"}},
        {"FileName":"sample.pdf","FileContent":"ZGVmZw=="}
    ]}));
    let metadata = serde_json::to_value(&list).unwrap();
    let files = metadata["attachments"].as_array().unwrap();
    assert_eq!(files.len(), 2);
    assert_eq!(files[0]["hash"], "original");
    assert_eq!(files[0]["size_bytes"], 3);
    assert_eq!(files[1]["filename"], "sample.pdf");
    assert_eq!(files[1]["size_bytes"], 4);
    assert_ne!(files[0]["attachment_id"], files[1]["attachment_id"]);
    assert!(!metadata.to_string().contains("YWJj"));
    let id = files[1]["attachment_id"].as_str().unwrap();
    assert_eq!(list.select(id).unwrap().blob.as_deref(), Some("ZGVmZw=="));
}

#[test]
fn unavailable_or_changed_files_cannot_be_retrieved() {
    let list = attachments(json!({"Nosaukums":"a","Hash":"hash"}));
    let id = list.attachments[0].attachment_id.clone();
    assert!(!list.attachments[0].available);
    assert!(list.select(&id).is_err());
    let changed = attachments(json!({"Nosaukums":"a","Saturs":"YWJj"}));
    assert!(changed.select(&id).is_err());
    assert!(collect(json!({"Saturs":"!!"}), &mut vec![]).is_err());
}

#[test]
fn oversized_file_is_listed_but_unavailable() {
    let list = attachments(json!({"FileContent": STANDARD.encode(vec![0; FILE_LIMIT + 1])}));
    let file = &list.attachments[0];
    assert!(!file.available);
    let id = file.attachment_id.clone();
    assert!(matches!(list.select(&id), Err(Error::TooLarge)));
}
