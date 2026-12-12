use super::*;
use crate::MAX_TEMPLATES;
#[test]
fn rejects_excessive_depth_even_when_rendering_directly() {
    let theme = Theme {
        files: BTreeMap::new(),
    };
    assert!(
        theme
            .output(
                "page",
                &[],
                &Value::Empty,
                &BTreeMap::new(),
                &mut String::new(),
                MAX_TEMPLATES + 1
            )
            .is_err()
    );
}
