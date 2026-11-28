use rustc_hash::FxHashMap;
use torin::{
    prelude::*,
    test_utils::*,
};

#[test]
pub fn offset_change() {
    let (mut layout, mut measurer) = test_utils();

    let mut mocked_tree = TestingTree::default();
    mocked_tree.add(
        0,
        None,
        vec![1],
        Node::from_size_and_direction(Size::Inner, Size::Inner, Direction::Vertical),
    );
    mocked_tree.add(
        1,
        None,
        vec![2],
        Node::from_size_and_offset(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Length::new(0.),
            Length::new(100.),
        ),
    );
    mocked_tree.add(
        2,
        Some(1),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(50.0)),
            Size::Pixels(Length::new(50.0)),
            Direction::Vertical,
        ),
    );

    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    assert_eq!(
        layout.get(&0).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&1).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 100.0), Size2D::new(50.0, 50.0)),
    );

    mocked_tree.set_node(
        1,
        Node::from_size_and_offset(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Length::new(0.),
            Length::new(150.),
        ),
    );
    layout.invalidate_with_reason(1, DirtyReason::InnerLayout);

    layout.find_best_root(&mut mocked_tree);

    assert_eq!(
        layout.get_dirty_nodes(),
        &FxHashMap::from_iter([(1, DirtyReason::InnerLayout)])
    );
    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    assert_eq!(
        layout.get(&0).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&1).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 150.0), Size2D::new(50.0, 50.0)),
    );
}

#[test]
pub fn offset_change_and_nested_changed() {
    let (mut layout, mut measurer) = test_utils();

    let mut mocked_tree = TestingTree::default();
    mocked_tree.add(
        0,
        None,
        vec![1, 3],
        Node::from_size_and_direction(Size::Inner, Size::Inner, Direction::Vertical),
    );
    mocked_tree.add(
        1,
        None,
        vec![2],
        Node::from_size_and_offset(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Length::new(0.),
            Length::new(100.),
        ),
    );
    mocked_tree.add(
        2,
        Some(1),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(50.0)),
            Size::Pixels(Length::new(50.0)),
            Direction::Vertical,
        ),
    );
    mocked_tree.add(
        3,
        Some(0),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Direction::Vertical,
        ),
    );

    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    assert_eq!(
        layout.get(&0).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 200.0)),
    );

    assert_eq!(
        layout.get(&1).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 100.0), Size2D::new(50.0, 50.0)),
    );

    assert_eq!(
        layout.get(&3).unwrap().area,
        Rect::new(Point2D::new(0.0, 100.0), Size2D::new(100.0, 100.0)),
    );

    mocked_tree.set_node(
        1,
        Node::from_size_and_offset(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Length::new(0.),
            Length::new(150.),
        ),
    );
    layout.invalidate_with_reason(1, DirtyReason::InnerLayout);
    mocked_tree.set_node(
        2,
        Node::from_size_and_direction(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Direction::Vertical,
        ),
    );
    layout.invalidate_with_reason(2, DirtyReason::None);

    layout.find_best_root(&mut mocked_tree);

    assert_eq!(layout.get_dirty_nodes().len(), 2);
    assert_eq!(layout.get_dirty_nodes().get(&1), Some(&DirtyReason::None));

    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    assert_eq!(
        layout.get(&0).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 200.0)),
    );

    assert_eq!(
        layout.get(&1).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 150.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&3).unwrap().area,
        Rect::new(Point2D::new(0.0, 100.0), Size2D::new(100.0, 100.0)),
    );
}

#[test]
pub fn offset_change_and_nested_addition() {
    let (mut layout, mut measurer) = test_utils();

    let mut mocked_tree = TestingTree::default();
    mocked_tree.add(
        0,
        None,
        vec![1, 3],
        Node::from_size_and_direction(Size::Inner, Size::Inner, Direction::Vertical),
    );
    mocked_tree.add(
        1,
        None,
        vec![2],
        Node::from_size_and_offset(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Length::new(0.),
            Length::new(100.),
        ),
    );
    mocked_tree.add(
        2,
        Some(1),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(50.0)),
            Size::Pixels(Length::new(50.0)),
            Direction::Vertical,
        ),
    );
    mocked_tree.add(
        3,
        Some(0),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Direction::Vertical,
        ),
    );

    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    assert_eq!(
        layout.get(&0).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 200.0)),
    );

    assert_eq!(
        layout.get(&1).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 100.0), Size2D::new(50.0, 50.0)),
    );

    assert_eq!(
        layout.get(&3).unwrap().area,
        Rect::new(Point2D::new(0.0, 100.0), Size2D::new(100.0, 100.0)),
    );

    mocked_tree.set_node(
        1,
        Node::from_size_and_offset(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Length::new(0.),
            Length::new(150.),
        ),
    );
    layout.invalidate_with_reason(1, DirtyReason::InnerLayout);
    mocked_tree.add(
        2,
        Some(1),
        vec![3],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Direction::Vertical,
        ),
    );
    layout.invalidate_with_reason(2, DirtyReason::None);
    mocked_tree.add(
        3,
        Some(2),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(50.0)),
            Size::Pixels(Length::new(50.0)),
            Direction::Vertical,
        ),
    );

    layout.find_best_root(&mut mocked_tree);

    assert_eq!(layout.get_dirty_nodes().len(), 2);
    assert_eq!(layout.get_dirty_nodes().get(&1), Some(&DirtyReason::None));
    assert_eq!(layout.get_dirty_nodes().get(&2), Some(&DirtyReason::None));

    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    assert_eq!(
        layout.get(&0).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 200.0)),
    );

    assert_eq!(
        layout.get(&1).unwrap().area,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 150.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&3).unwrap().area,
        Rect::new(Point2D::new(0.0, 150.0), Size2D::new(50.0, 50.0)),
    );

    mocked_tree.remove(3);
    layout.invalidate_with_reason(1, DirtyReason::InnerLayout);
    layout.invalidate_with_reason(2, DirtyReason::None);

    layout.find_best_root(&mut mocked_tree);

    assert_eq!(layout.get_dirty_nodes().len(), 2);
    assert_eq!(layout.get_dirty_nodes().get(&1), Some(&DirtyReason::None));
    assert_eq!(layout.get_dirty_nodes().get(&2), Some(&DirtyReason::None));
}

/// Regression: the inner-sized origin recompute used to translate
/// descendants that the initial-phase pass had skipped caching.
#[test]
pub fn inner_sized_absolute_under_aligned_parent_does_not_panic() {
    let (mut layout, mut measurer) = test_utils();

    let mut mocked_tree = TestingTree::default();
    mocked_tree.add(
        0,
        None,
        vec![1],
        Node::from_size_and_alignments_and_direction(
            Size::Inner,
            Size::Inner,
            Alignment::Center,
            Alignment::Start,
            Direction::Vertical,
        ),
    );
    mocked_tree.add(
        1,
        Some(0),
        vec![2],
        Node::from_size_and_direction(Size::Inner, Size::Inner, Direction::Vertical),
    );
    mocked_tree.add(
        2,
        Some(1),
        vec![3],
        Node::from_size_and_position(Size::Inner, Size::Inner, Position::new_absolute().right(0.)),
    );
    mocked_tree.add(
        3,
        Some(2),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(50.0)),
            Size::Pixels(Length::new(50.0)),
            Direction::Vertical,
        ),
    );

    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    assert_eq!(layout.get(&3).unwrap().area.size, Size2D::new(50.0, 50.0));
    assert_eq!(layout.get(&2).unwrap().area.size, Size2D::new(50.0, 50.0));
}

/// C27 残留缝（2026-11-28 第三面）：平移捷径平移后代时不平移节点自己的
/// inner_area（inner_area 里烘焙的滚动偏移停在旧值，只在新鲜测量分支的
/// move_with_offsets 才会重算）。后续某帧该节点自己干净、其内一个子节点
/// 新鲜重测时，子节点以旧偏移坐标系定位，与上一帧已被平移的兄弟错位
/// （相邻缝）。真实形态：往滚动内容里的定高容器 ADD，脏传播不经过滚动
/// 载体，载体停在捷径留下的旧 inner_area 上。
#[test]
pub fn offset_shortcut_keeps_own_inner_area_in_the_new_offset_system() {
    let (mut layout, mut measurer) = test_utils();

    let mut mocked_tree = TestingTree::default();
    mocked_tree.add(
        0,
        None,
        vec![1],
        Node::from_size_and_direction(Size::Inner, Size::Inner, Direction::Vertical),
    );
    mocked_tree.add(
        1,
        None,
        vec![2],
        Node::from_size_and_offset(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Length::new(0.),
            Length::new(100.),
        ),
    );
    mocked_tree.add(
        2,
        Some(1),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(50.0)),
            Size::Pixels(Length::new(50.0)),
            Direction::Vertical,
        ),
    );

    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    // 基线：offset 100，子节点在 (0,100)，节点 1 的 inner_area 烘焙同一偏移。
    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 100.0), Size2D::new(50.0, 50.0)),
    );
    assert_eq!(
        layout.get(&1).unwrap().inner_area,
        Rect::new(Point2D::new(0.0, 100.0), Size2D::new(100.0, 100.0)).cast_unit::<Inner>(),
    );

    // 滚动帧：offset 100 → 150，只打 InnerLayout（走平移捷径）。
    mocked_tree.set_node(
        1,
        Node::from_size_and_offset(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Length::new(0.),
            Length::new(150.),
        ),
    );
    layout.invalidate_with_reason(1, DirtyReason::InnerLayout);
    layout.find_best_root(&mut mocked_tree);
    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    // 捷径平移后代（offset_change 同款断言）。
    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 150.0), Size2D::new(50.0, 50.0)),
    );
    // 缝面断言：节点自己的 inner_area 必须随捷径进入新偏移坐标系。
    assert_eq!(
        layout.get(&1).unwrap().inner_area,
        Rect::new(Point2D::new(0.0, 150.0), Size2D::new(100.0, 100.0)).cast_unit::<Inner>(),
    );

    // 下一帧：只有子节点新鲜重测（节点 1 干净且不带 InnerLayout）。
    mocked_tree.set_node(
        2,
        Node::from_size_and_direction(
            Size::Pixels(Length::new(60.0)),
            Size::Pixels(Length::new(70.0)),
            Direction::Vertical,
        ),
    );
    layout.invalidate_with_reason(2, DirtyReason::None);
    layout.find_best_root(&mut mocked_tree);
    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    // 缝后果断言：重测的子节点必须落在新偏移坐标系（修前以旧坐标系
    // (0,100) 定位，与已被平移到 (0,150) 的缓存形状错位 50px）。
    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(0.0, 150.0), Size2D::new(60.0, 70.0)),
    );
}

#[test]
pub fn offset() {
    let (mut layout, mut measurer) = test_utils();

    let mut mocked_tree = TestingTree::default();
    mocked_tree.add(
        0,
        None,
        vec![1, 2],
        Node::from_size_and_offset(
            Size::Pixels(Length::new(200.0)),
            Size::Pixels(Length::new(200.0)),
            Length::new(50.0),
            Length::new(0.0),
        ),
    );
    mocked_tree.add(
        1,
        Some(0),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Direction::Vertical,
        ),
    );
    mocked_tree.add(
        2,
        Some(0),
        vec![],
        Node::from_size_and_direction(
            Size::Pixels(Length::new(100.0)),
            Size::Pixels(Length::new(100.0)),
            Direction::Vertical,
        ),
    );

    layout.find_best_root(&mut mocked_tree);
    layout.measure(
        0,
        Rect::new(Point2D::new(0.0, 0.0), Size2D::new(1000.0, 1000.0)),
        &mut measurer,
        &mut mocked_tree,
    );

    assert_eq!(
        layout.get(&1).unwrap().area,
        Rect::new(Point2D::new(50.0, 0.0), Size2D::new(100.0, 100.0)),
    );

    assert_eq!(
        layout.get(&2).unwrap().area,
        Rect::new(Point2D::new(50.0, 100.0), Size2D::new(100.0, 100.0)),
    );
}
