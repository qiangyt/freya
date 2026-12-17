use accesskit::Toggled;
use freya::prelude::*;
use freya_testing::{
    TestingNode,
    prelude::*,
};

/// The row shape consumers use: the whole row is the click surface and the
/// Checkbox is a visual child bound to the same state.
fn checkbox_row_app() -> impl IntoElement {
    let mut checked = use_state(|| false);

    rect()
        .width(Size::fill())
        .height(Size::px(40.))
        .horizontal()
        .cross_align(Alignment::Center)
        .on_press(move |_| checked.toggle())
        .child(Checkbox::new().selected(checked()))
        .child("Click to check")
}

fn node_with_role(test: &TestingRunner, role: AccessibilityRole) -> Option<TestingNode> {
    test.find(|node, element| (element.accessibility().builder.role() == role).then_some(node))
}

fn center_of(node: &TestingNode) -> (f64, f64) {
    let center = node.layout().area.center();
    (center.x as f64, center.y as f64)
}

/// Whether the Checkbox is painted as checked. Its own face is filled with the
/// theme color when selected and left transparent when not (checkbox.rs,
/// `render`).
fn face_is_checked(node: &TestingNode) -> bool {
    let face = Rect::try_downcast(node.element().as_ref())
        .map(|rect| rect.style.background)
        .expect("the Checkbox node is a rect");
    !matches!(face, Fill::Color(color) if color == Color::TRANSPARENT)
}

/// One look at the Checkbox: what the pixels say, what the element's own
/// accessibility data says, and what the tree pass actually emitted.
#[derive(Debug, PartialEq)]
struct Observation {
    role: AccessibilityRole,
    face_is_checked: bool,
    /// The state on the element's own accessibility data (the tree pass input).
    data_toggled: Option<Toggled>,
    /// What the tree pass last emitted for the node (`None` when the node has
    /// never been emitted).
    emitted: Option<Emitted>,
}

fn observe(test: &TestingRunner) -> Observation {
    let checkbox =
        node_with_role(test, AccessibilityRole::CheckBox).expect("the row must render a Checkbox");
    Observation {
        role: checkbox.element().accessibility().builder.role(),
        face_is_checked: face_is_checked(&checkbox),
        data_toggled: checkbox.element().accessibility().builder.toggled(),
        emitted: test
            .emitted_node(&checkbox)
            .map(|node| (node.role(), node.toggled())),
    }
}

/// Drive the row unchecked -> checked -> unchecked and return one observation
/// per step.
fn toggle_twice() -> Vec<Observation> {
    let mut test = launch_test(checkbox_row_app);
    test.sync_and_update();

    let mut seen = vec![observe(&test)];
    for _ in 0..2 {
        let center =
            center_of(&node_with_role(&test, AccessibilityRole::CheckBox).expect("a Checkbox"));
        test.click_cursor(center);
        test.sync_and_update();
        seen.push(observe(&test));
    }
    seen
}

const EXPECTED_ROLE: AccessibilityRole = AccessibilityRole::CheckBox;

/// Role and state of the node the tree pass last emitted.
type Emitted = (AccessibilityRole, Option<Toggled>);

/// The accessibility state read at one step: what the element's own data
/// declares, then what the tree pass last emitted (`None` = the node was
/// never emitted).
type ExposedState = (Option<Toggled>, Option<Emitted>);

const EXPECTED_STATE: [ExposedState; 3] = [
    (
        Some(Toggled::False),
        Some((EXPECTED_ROLE, Some(Toggled::False))),
    ),
    (
        Some(Toggled::True),
        Some((EXPECTED_ROLE, Some(Toggled::True))),
    ),
    (
        Some(Toggled::False),
        Some((EXPECTED_ROLE, Some(Toggled::False))),
    ),
];

/// The CheckBox role and the checked state are exposed, and both follow the
/// real clicks: unchecked -> checked -> unchecked.
///
/// The face sequence is asserted first on its own, so a failure on a state
/// sequence can only mean the pixels changed while the accessibility tree did
/// not: the screen-reader defect. The state is then read from two places in
/// one comparison: the element's accessibility data (what the component
/// declares) and the node the tree pass last emitted (what it actually sent),
/// so a state that is declared but never delivered (a missing re-emission)
/// differs on its own.
#[test]
pub fn checkbox_exposes_its_checked_state() {
    let seen = toggle_twice();

    assert_eq!(
        seen.iter().map(|o| o.role).collect::<Vec<_>>(),
        vec![EXPECTED_ROLE; 3],
        "the Checkbox must declare the CheckBox role at every step"
    );

    assert_eq!(
        seen.iter().map(|o| o.face_is_checked).collect::<Vec<_>>(),
        vec![false, true, false],
        "the clicks must drive the face unchecked -> checked -> unchecked"
    );

    assert_eq!(
        seen.iter()
            .map(|o| (o.data_toggled, o.emitted))
            .collect::<Vec<_>>(),
        EXPECTED_STATE,
        "the element's accessibility data and the emitted node must both carry the same \
         sequence as the face"
    );
}

/// Instrument control: `Switch` already exposes its toggled state, so the
/// observation used by the Checkbox tests is known to see a toggled state.
fn switch_app() -> impl IntoElement {
    let mut toggled = use_state(|| false);

    Switch::new()
        .toggled(toggled())
        .on_toggle(move |_| toggled.toggle())
}

#[test]
pub fn switch_toggled_state_observation_control() {
    let mut test = launch_test(switch_app);
    test.sync_and_update();

    let toggled = |test: &TestingRunner| {
        node_with_role(test, AccessibilityRole::Switch)
            .expect("a Switch")
            .element()
            .accessibility()
            .builder
            .toggled()
    };

    assert_eq!(toggled(&test), Some(Toggled::False));

    test.click_cursor(center_of(
        &node_with_role(&test, AccessibilityRole::Switch).expect("a Switch"),
    ));
    test.sync_and_update();

    assert_eq!(toggled(&test), Some(Toggled::True));
}

/// The accessible name lands on the CheckBox node: screen readers announce
/// what the checkbox is for, not just its role and checked state.
#[test]
pub fn checkbox_exposes_its_accessible_name() {
    fn named_app() -> impl IntoElement {
        Checkbox::new().selected(true).a11y_name("Open at login")
    }

    let mut test = launch_test(named_app);
    test.sync_and_update();

    let checkbox = node_with_role(&test, AccessibilityRole::CheckBox).expect("a Checkbox");
    assert_eq!(
        checkbox.element().accessibility().builder.label(),
        Some("Open at login"),
        "the a11y name must become the node's label"
    );
    assert_eq!(
        test.emitted_node(&checkbox).map(|node| node.label()),
        Some(Some("Open at login")),
        "the emitted node must carry the label too"
    );
}
