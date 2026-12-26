//! What Android copies of the two apps (the phone's and the watch's) to the cloud or to a new phone: nothing. A move takes
//! each domain that is not excluded by its name, `root` does not stand for the others.
#![cfg(test)]

const DOMAINS: [&str; 9] =
    ["root", "file", "database", "sharedpref", "external", "device_root", "device_file", "device_database", "device_sharedpref"];

#[test]
fn neither_app_lets_anything_go_to_the_cloud_or_to_a_new_phone() {
    let apps = [
        ("phone", include_str!("../gen/android/app/src/main/res/xml/data_extraction_rules.xml")),
        ("watch", include_str!("../watch/wear/src/main/res/xml/data_extraction_rules.xml")),
    ];
    for (app, rules) in apps {
        assert!(!rules.contains("<include"), "{app}: an include would copy something");
        for way in ["cloud-backup", "device-transfer"] {
            let after = rules.split(&format!("<{way}>")).nth(1).unwrap_or_default();
            let excluded = after.split(&format!("</{way}>")).next().unwrap_or_default();
            for domain in DOMAINS {
                let whole = format!(r#"<exclude domain="{domain}" path="." />"#);
                assert!(excluded.contains(&whole), "{app}, {way}: « {domain} » would be copied");
            }
        }
    }
}
