use super::*;

const CONFIG: &str = r#"
    services.db = { command = "x", groups = ["backend"] }
    services.api = { command = "x", depends_on = ["db"], groups = ["backend", "web"] }
    services.site = { command = "x", depends_on = ["api"], groups = ["web"] }
    services.docs = { command = "x" }
"#;

fn chosen(services: &[&str], groups: &[&str]) -> Result<Vec<String>, String> {
    let to_strings = |names: &[&str]| names.iter().map(|name| name.to_string()).collect();
    let selection = Selection { services: to_strings(services), groups: to_strings(groups) };
    let specs = super::super::parse(CONFIG, &std::env::temp_dir()).unwrap_or_else(|error| panic!("{error}"));
    Ok(selection.apply(specs)?.into_iter().map(|spec| spec.name).collect())
}

#[test]
fn dependencies_come_along_in_start_order() {
    assert_eq!(chosen(&["site"], &[]).unwrap(), ["db", "api", "site"]);
    assert_eq!(chosen(&["docs"], &["backend"]).unwrap(), ["db", "api", "docs"]);
    assert_eq!(chosen(&[], &[]).unwrap().len(), 4);
}

#[test]
fn unknown_names_are_errors() {
    assert_eq!(chosen(&["web"], &[]), Err("--only: there is no service \"web\"".to_string()));
    assert_eq!(chosen(&[], &["db"]), Err("--group: no service is in the group \"db\"".to_string()));
}
