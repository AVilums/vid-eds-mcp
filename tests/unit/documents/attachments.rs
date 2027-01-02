use super::*;
use serde_json::json;

fn attachments(mut form: Value) -> Result<Attachments, Error> {
    let schema = json!({"$ref":"#/definitions/Form"});
    let spec = json!({"swagger":"2.0","paths":{"/test":{"get":{}}},"definitions":{
        "Form":{"properties":{
            "rows":{"type":"array","items":{"$ref":"#/definitions/Row"}},
            "file":{"$ref":"#/definitions/Shared.FileUpload.FileData"},
            "vat":{"$ref":"#/definitions/Vid.Eds.BusinessLogic.DocTypeDefs.CommonVatRefund.VatRefoundAdditionalFile"},
            "metadata":{"$ref":"#/definitions/Shared.AttachmentFiles.AttachmentFile"}
        }},
        "Row":{"properties":{
            "Nosaukums":{"type":"string"},"UID":{"type":"string"},
            "file":{"$ref":"#/definitions/Shared.FileUpload.FileData"}
        }},
        "Shared.FileUpload.FileData":{"properties":{
            "Nosaukums":{"type":"string"},"Hash":{"type":"string"},"Saturs":{"type":"string","format":"byte"}
        }},
        "Vid.Eds.BusinessLogic.DocTypeDefs.CommonVatRefund.VatRefoundAdditionalFile":{"properties":{
            "FileName":{"type":"string"},"FileContent":{"type":"string","format":"byte"}
        }},
        "Shared.AttachmentFiles.AttachmentFile":{"properties":{"DokDatnesNos":{"type":"string"}}}
    }});
    let catalog = crate::swagger::Catalog::parse(spec.to_string().as_bytes()).unwrap();
    Ok(Attachments {
        id: 42,
        attachments: collect(&catalog, &schema, &mut form)?,
    })
}

#[test]
fn nested_files_list_metadata_and_only_return_selected_bytes() {
    let list = attachments(json!({"rows":[
        {"Nosaukums":"ordinary row","UID":"not a file","Saturs":"!!"},
        {"file":{"UID":"123","Nosaukums":"sample.pdf","Hash":"original","Saturs":"YWJj"}},
    ],"vat":{"FileName":"sample.pdf","FileContent":"ZGVmZw=="},
        "metadata":{"DokDatnesNos":"metadata.pdf","FileContent":"YWJj"}
    }))
    .unwrap();
    let metadata = serde_json::to_value(&list).unwrap();
    let files = metadata["attachments"].as_array().unwrap();
    assert_eq!(files.len(), 3);
    assert_eq!(files[0]["filename"], "metadata.pdf");
    assert_eq!(files[0]["available"], false);
    let files = &files[1..];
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
    let list = attachments(json!({"file":{"Nosaukums":"a","Hash":"hash"}})).unwrap();
    let id = list.attachments[0].attachment_id.clone();
    assert!(!list.attachments[0].available);
    assert!(list.select(&id).is_err());
    let changed = attachments(json!({"file":{"Nosaukums":"a","Saturs":"YWJj"}})).unwrap();
    assert!(changed.select(&id).is_err());
    assert!(attachments(json!({"file":{"Saturs":"!!"}})).is_err());
}

#[test]
fn oversized_file_is_listed_but_unavailable() {
    let list =
        attachments(json!({"vat":{"FileContent": STANDARD.encode(vec![0; FILE_LIMIT + 1])}}))
            .unwrap();
    let file = &list.attachments[0];
    assert!(!file.available);
    let id = file.attachment_id.clone();
    assert!(matches!(list.select(&id), Err(Error::TooLarge)));
}
