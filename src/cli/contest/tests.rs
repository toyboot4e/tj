use super::*;

#[test]
fn chooses_tasks() {
    let task = |id: &str, is_added: bool| Task {
        id: id.into(),
        label: id.into(),
        title: id.into(),
        url: id.into(),
        directory: is_added.then(|| Directory {
            path: id.into(),
            submit: None,
            testdir: None,
        }),
    };
    let tasks = [task("a", true), task("b", false), task("c", false)];
    let choose = |choice, force| choose(&tasks, choice, force).unwrap();
    assert_eq!(choose(Choice::All, false), [1, 2]);
    assert_eq!(choose(Choice::All, true), [0, 1, 2]);
    assert_eq!(choose(Choice::Rest, true), [1, 2]);
    assert_eq!(choose(Choice::Next, false), [1]);
    assert_eq!(choose(Choice::None, true), [0; 0]);
}
