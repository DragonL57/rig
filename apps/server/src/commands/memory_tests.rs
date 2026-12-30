//! Tests of memory command parsing and scope selection.

use session::memory::Scope;

use super::scope;

#[test]
fn a_scope_never_reads_another_workspace_or_session() {
    assert_eq!(scope(None, None), Scope::Global);
    assert_eq!(
        scope(Some("/work/a"), None),
        Scope::Workspace("/work/a".into())
    );
    assert_eq!(scope(None, Some("abc")), Scope::Session("abc".into()));
    assert_eq!(
        scope(Some("/work/a"), Some("abc")),
        Scope::Workspace("/work/a".into())
    );
}
