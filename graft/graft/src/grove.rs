use std::{fs, path::PathBuf};
use crate::scion::{Dependency, ParseError, merge_dependencies, parse_single_dependency};


fn load_and_parse_grove(path_to_grove: PathBuf) -> Result<Vec<Dependency>, Vec<ParseError>> {

    let mut errors: Vec<ParseError> = Vec::new();

    let contents = match fs::read_to_string(&path_to_grove) {
        Ok(s) => s,
        Err(e) => {
            errors.push(ParseError::general(format!("Error reading grove file from {:?}: {}", path_to_grove, e).to_string()));
            return Err(errors);
        }
    };
    parse_grove(contents)
    
}

fn parse_grove(contents: String) -> Result<Vec<Dependency>, Vec<ParseError>> {

    let mut errors: Vec<ParseError> = Vec::new();
    let mut deps: Vec<Dependency> = Vec::new();

    for (n, line) in contents.trim().lines().enumerate() {
        match parse_single_dependency(line, n+1) {
            Ok(dep) => deps.push(dep),
            Err(er) => errors.push(er)
        }
    }

    if errors.len() == 0 {
        match merge_dependencies(deps) {
            Ok(merged_deps) => return Ok(merged_deps),
            Err(e) => errors.push(ParseError::general(e))
        };
    }
    return Err(errors)
}

#[cfg(test)]
mod tests {
    use crate::grove::parse_grove;


const EXAMPLE_GROVE: &'static str = 
r#"
test_pkg_1
test_pkg_2 > 0.4
test_pkg_2 < 0.9
test_pkg_3 = 4.1.73
test_pkg_2 != 0.6
"#;

const EXAMPLE_BAD_GROVE: &'static str = 
r#"
test_pkg_1
test_pkg_2 > 0.4
test_pkg_2 < 0.9
test_pkg_3 = 4.1.73
test_pkg_2 != 0.6
test_pkg_3 > 5.0
"#;

#[test]
fn test_example_grove_file() {
    assert!(parse_grove(EXAMPLE_GROVE.to_string()).is_ok());
}

#[test]
fn test_bad_grove_file() {
    assert!(parse_grove(EXAMPLE_BAD_GROVE.to_string()).is_err());
}

}
